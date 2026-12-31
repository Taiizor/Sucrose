---
status: diagnosed
trigger: "monitor-plug-restarts-playback-and-frame-offset: Plugging a monitor adds a renderer without restarting playback elsewhere, and every monitor shows the same frame (no visible offset)"
created: 2026-11-22T20:27:46.539Z
updated: 2026-11-22T20:35:31.259Z
goal: find_root_cause_only
gap_id: G-02-2c
---

## Current Focus

hypothesis: |
  CONFIRMED (restart): the service re-elects the master on every applied monitor change with a stateless
  "primary monitor wins" rule (elect_master + Fleet::elect after apply_snapshot). When the re-enabled virtual
  display came back as primary, its brand-new renderer (spawned, not connected, not playing) became master; the
  renderer that had been playing for ~8.5 min was demoted and seeked to the new master's position 0. A master
  that has loaded the file but not started yet also publishes a "running" clock (publish_clock sends as soon as
  time-pos exists), and a second layout change 8.8 s later swapped the roles back.
  CONTRIBUTING (visible offset): after such a disturbance the follower controller cannot bring the monitors to
  the same frame: it stops correcting at a fixed 1/30 s dead band (2 frames of this 60 fps video), steps only
  20 ms per 1 s tick (2 % speed), never re-centres, and converges far slower (or not at all) when the master runs
  below real time on the overloaded Intel GPU (G-02-2b).
bug_class: Bohrbug (deterministic policy for the restart); Mandelbug component for the residual offset (depends on GPU load)
candidate_causes:
  - "code: Fleet::elect/elect_master re-elect by primary flag on every topology change (not sticky)"
  - "code: publish_clock publishes time-pos before the first PLAYBACK_RESTART as an unpaused clock"
  - "code/config: sync::DEFAULT_FRAME_S fixed at 1/30 s, SPEED_STEP 2 %, 1 s tick, stop-at-band-edge controller"
  - "environment: Windows applied two layouts 8.8 s apart (virtual display restored as primary, then DISPLAY1 primary again)"
  - "environment: master on the Intel UHD panel below real time (A/V desync 19:02:24Z, G-02-2b)"
and_gate: "yes for the visible offset: a disturbance above the dead band (created by the plug handling) AND a weak controller (2 %/s, 33 ms band) whose convergence collapses when master and follower rates differ; no for the restart (election policy alone is sufficient)"
next_action: return ROOT CAUSE FOUND to the orchestrator (find_root_cause_only)

## Symptoms

expected: taskkill /IM explorer.exe /F then start explorer.exe; plug/unplug or enable/disable a (virtual) display; change the display scale while running. Expected: the wallpaper comes back on every monitor within seconds and the tray icon returns; plugging adds a renderer, unplugging closes only that monitor's renderer; a scale change moves the surfaces without restarting playback.
actual: Gap G-02-2c - user reported "videoda kayma var" (video offset between monitors), screenshot ~40 s after re-enabling the virtual display shows a different pose on each monitor (several frames apart, under the 0.5 s seek threshold). Service.log 19:02:26Z on plug the new renderer (DISPLAY18, primary at that moment) was elected master and the existing renderer demoted; Renderer-0 then logged 'drift beyond half a second, seeking local=5.783333 position=0.0002494' (the already-playing monitor jumped back to the start). 19:02:34Z layout changed again, master moved back to slot 0.
errors: Service 19:02:26Z 'master clock elected old=Some(0) new=Some(1)' for the newly spawned renderer; Renderer-0 19:02:26Z 'drift beyond half a second, seeking local=5.783333 position=0.0002494'; 19:02:34Z master moved back to slot 0
reproduction: Test 2 in UAT (.planning/phases/02-m1-video-wallpaper-on-the-desktop-windows/02-UAT.md), gap G-02-2c
started: Discovered during UAT on 2026-11-22 (release build of develop-rust at 46f92060)

## Eliminated

- hypothesis: The cross-process clock is not comparable (per-process time base), so the follower's extrapolation is wrong
  evidence: crates/sucrose-platform/src/os_windows.rs monotonic_ns uses QueryPerformanceCounter (system-wide). Renderer-0 (started 18:53:53Z) and Renderer-1 (started 19:02:26Z) are 8.5 min apart, yet the logged seek target 0.0002494 equals the tick position, i.e. elapsed ~0 between stamp and use.
  timestamp: 2026-11-22T20:35:31.259Z

- hypothesis: Different refresh rates on the two monitors cause the visible offset
  evidence: read-only WMI query (Win32_VideoController) - Intel UHD Graphics 144 Hz 1920x1080 and Virtual Display Driver 144 Hz 1920x1080. Same refresh rate, so refresh quantisation is not the cause.
  timestamp: 2026-11-22T20:35:31.259Z

- hypothesis: The follower stopped receiving the master's clock after the swap at 19:02:34Z
  evidence: relay_clock (service.rs:775) sends every master tick to every other connected slot; Renderer-1 was connected (Hello 19:02:26.155Z) and the service logged no 'cannot send the clock' between 19:02:34Z and 19:05:34Z (it did log them at 18:59:04Z for a closed slot, so the warning path works).
  timestamp: 2026-11-22T20:35:31.259Z

- hypothesis: The offset was caused by the explorer restart
  evidence: the screenshot was taken ~19:03Z; the explorer restart happened at 19:05:34Z (that is G-02-2a).
  timestamp: 2026-11-22T20:35:31.259Z

## Evidence

- timestamp: 2026-11-22T20:27:46.539Z
  checked: .planning/debug/knowledge-base.md
  found: does not exist; no prior resolved sessions (MemPalace not used)
  implication: no known-pattern candidate

- timestamp: 2026-11-22T20:35:31.259Z
  checked: Service.2026-11-22.log 19:02:26Z
  found: 'applying a monitor change actions=2' -> SetRect slot 0 DISPLAY1 to [-1920,0,0,1080] (so DISPLAY18 at the origin = primary) -> 'renderer spawned pid=47956 slot=1' at .126124 -> 'master clock elected old=Some(0) new=Some(1)' at .126772, BEFORE that renderer said Hello (.155618) or played anything
  implication: the election ran on the monitor list alone; a renderer with no playback was made the clock

- timestamp: 2026-11-22T20:35:31.259Z
  checked: apps/sucrose/src/service.rs elect_master (795-801), Fleet::master_slot (1132-1140), Fleet::elect (1145-1162), apply_snapshot (1166-1181)
  found: elect_master returns the primary monitor, else the lowest device name; master_slot considers every monitor that has a slot (a slot is assigned at spawn, before Hello); apply_snapshot calls elect() after every applied change; elect() switches whenever the result differs from the current master. There is no notion of "keep the current master while its monitor exists" and no check that the candidate is connected or playing.
  implication: any change of the primary flag (including a monitor plugged in as primary) moves the master role. 02-CONTEXT/02-RESEARCH describe the policy as "the primary monitor, with another renderer promoted when the master's monitor goes away", which reads as sticky; the code is not. Unit tests (elect_master_takes_the_primary_monitor, ..._promotes_the_lowest_device_name_when_the_primary_is_gone, a_demoted_master_...) cover only the stateless rule; nothing tests "plugging a monitor keeps the playing master".

- timestamp: 2026-11-22T20:35:31.259Z
  checked: Renderer-0 and Renderer-1 logs 19:02:26Z
  found: Renderer-0 'role role=Follower' at .129546, then 'drift beyond half a second, seeking local=5.783333 position=0.0002494' at .486390. Renderer-1 'role role=Master' at .201070 but 'playback started' (first MPV_EVENT_PLAYBACK_RESTART) only at .660076.
  implication: the demoted renderer jumped from 5.78 s back to the start (the restart the user saw). The new master's tick (position 0.0002494, paused=false) was published ~174 ms before it actually started playing.

- timestamp: 2026-11-22T20:35:31.259Z
  checked: apps/sucrose/src/render.rs publish_clock (455-489), read_tick (441-451), apply_role (394-413)
  found: publish_clock sends whenever sync.master is set and time_pos() returns Some; with !sent_once it retries every 100 ms until it does. time-pos exists once the file is loaded, before the first PLAYBACK_RESTART. The tick carries paused=false, so a follower extrapolates it as a running clock.
  implication: a just-spawned master hands followers a clock frozen at ~0 that claims to be running; followers align to a position the master has not reached yet (built-in initial error of the start-up time).

- timestamp: 2026-11-22T20:35:31.259Z
  checked: Service log 19:02:34Z and both renderer logs
  found: second layout change 8.8 s later (DISPLAY1 back to [0,0,...] = primary, DISPLAY18 to [1920,0,...]) -> 'master clock elected old=Some(1) new=Some(0)'; Renderer-0 'role role=Master' (aid=auto, speed 1.0, kick), Renderer-1 'role role=Follower' (aid=no, Follower::new()).
  implication: two role swaps within 8.8 s; each moves audio, resets the follower's controller state and re-anchors it to a different clock.

- timestamp: 2026-11-22T20:35:31.259Z
  checked: Renderer-0/Renderer-1 logs 19:02:34Z-19:05:34Z (window of the 19:03Z screenshot)
  found: no 'drift beyond half a second' on either renderer, no 'cannot correct the drift'; speed nudges and drift values are not logged at all (follow_clock logs only seeks).
  implication: the follower stayed under 0.5 s but its actual residual offset is unobservable from the logs (observability gap).

- timestamp: 2026-11-22T20:35:31.259Z
  checked: ffprobe (read-only) of H:\Sucrose\iQE7W012hm4KCD2sKR6qKPjTp\s_power-dancing-live-wallpaper.mp4 and the test-1 video
  found: Power Dancing = HEVC 3840x2160, r_frame_rate 60/1, keyframe every 1.0 s, duration 29.68 s. Cyber Samurai Princess = HEVC 3840x2160, 30 fps. Logged follower positions are multiples of 1/60 (5.783333, 0.766667).
  implication: sync::DEFAULT_FRAME_S = 1/30 s is a 2-frame dead band for this video; an exact seek decodes up to 59 4K HEVC frames from the previous keyframe.

- timestamp: 2026-11-22T20:35:31.259Z
  checked: crates/sucrose-engine-mpv/src/sync.rs correct/Follower::step, transcribed into a simulation (master speed 1.0, one tick per second, follower applies step() at each tick)
  found: after any initial offset above the band the follower settles at 20-33 ms (1.2-2 frames at 60 fps) and stays there for good (0.1 s -> 20 ms after 5 s; 0.3 s -> 20 ms after 15 s; 0.45 s -> 30 ms after 22 s); it only reaches ~0 if it was never disturbed. With the master 0.5-1.5 % below real time the offset holds at 30-45 ms (up to 2.7 frames) with no seek; at 2.5 % it saws up to 0.5 s and seeks. With master at 0.985x a 0.3 s offset drains at only 0.5 %/s (~60 s), so ~0.15 s (~9 frames) would remain 31 s after the swap - consistent with a several-frame offset at 19:03Z and no seek logged.
  implication: the controller guarantees "no growing offset" (test 1 criterion) but not "the same frame" after a disturbance; GPU starvation of the master stretches convergence from seconds to a minute or more.

- timestamp: 2026-11-22T20:35:31.259Z
  checked: differential against UAT test 1 (pass) - Service log 18:53:53Z-18:59:04Z
  found: same 60 fps video, same Intel GPU, but both renderers started together (no disturbance), master on the virtual display; zero seeks, user saw the same frame. G-02-2b notes the master on the real panel started logging A/V desync at 19:02:24Z.
  implication: the offset appears only after the plug-induced disturbance and with the master on the overloaded panel - supports the AND-gate (disturbance + weak controller/slow master).

- timestamp: 2026-11-22T20:35:31.259Z
  checked: Renderer-1 logs 19:05:46Z-19:10:03Z (later sessions, master on DISPLAY1)
  found: 97 follower seeks in the day, all behind (e.g. 19:08:01.418 seek to 4.958, 19:08:05.349 local=5.367 position=5.956: follower advanced 0.41 s in 3.9 s wall while the master advanced 1.0 s); master ~0.28x real time overall
  implication: when master and follower rates differ by more than 2 % the follower saws between 0 and >0.5 s of offset with a seek every 2-5 s; this is the G-02-2b (Intel GPU, no GPU preference) condition, which also aggravates G-02-2c.

## Resolution

root_cause: |
  Master election is stateless and re-run on every applied monitor change: Fleet::elect -> master_slot ->
  elect_master (apps/sucrose/src/service.rs) always picks the renderer of the PRIMARY monitor among all monitors
  that have a slot, even one just spawned that has not connected or started playing. When Windows restored the
  re-enabled virtual display as primary (19:02:26Z), its new renderer became master and the renderer that had been
  playing was demoted; that new master already published a clock (render.rs publish_clock sends as soon as
  time-pos exists, before the first PLAYBACK_RESTART, with paused=false) at position 0.0002494, so the demoted
  renderer seeked from 5.78 s to 0 - the restart. A second layout change 8.8 s later swapped the roles back,
  resetting the follower again;
  and the visible offset that remained is the follower controller's bound after such a disturbance: sync.rs uses a
  fixed 1/30 s dead band (2 frames of this 60 fps video), a 2 % speed step evaluated once per second and returns to
  normal speed at the band edge, so a disturbed follower settles 1-2 frames off and never re-centres, and with the
  master below real time on the overloaded Intel GPU (G-02-2b) a sub-0.5 s offset takes a minute or more to drain;
  drift and speed nudges are not logged, so the residual is invisible in the logs.
fix:
verification:
files_changed: []

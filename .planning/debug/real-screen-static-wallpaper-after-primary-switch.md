---
status: diagnosed
trigger: "real-screen-static-wallpaper-after-primary-switch: After a re-enabled display becomes the primary, every monitor keeps showing the video: the monitor that kept playing does not seek back, the master does not move, no visible offset between monitors."
created: 2026-11-23T14:55:20.893Z
updated: 2026-11-23T15:06:47.565Z
goal: find_root_cause_only
---

## Current Focus

bug_class: Bohrbug (deterministic given the layout sequence A -> B (primary switch) -> C (secondary moved to the other side, same primary) and explorer leaving Progman at B geometry)
hypothesis: CONFIRMED (one link inferred) - during layout C (14:44:38-14:46:09) DISPLAY1 = [1920..3840] lay outside Progman ([-1920..1920], not resized by explorer for the secondary-only move); set_rect placed the slot 0 surface at Progman-client x=3840, wholly outside its parent, so it was clipped away and the real screen showed the desktop window wallpaper; Sucrose neither verified the move nor re-placed surfaces on later Progman changes.
test: geometry replay + IGS event-log timeline + 14:46:38 snapshot (done)
expecting: n/a (diagnose-only)
next_action: return ROOT CAUSE FOUND to the orchestrator

reasoning_checkpoint:
  hypothesis: "The real screen showed the static wallpaper because, in the OS layout C that Windows applied at 14:44:38 (DISPLAY9 [0..1920] primary, DISPLAY1 [1920..3840]), Progman stayed at the B rect [-1920..1920]; DesktopSurface::set_rect converted DISPLAY1 [1920..3840] to Progman client x=3840, wholly outside Progman, so the slot 0 surface (a Progman child) was clipped to nothing; set_rect does not verify and nothing re-places surfaces when Progman geometry changes, so it stayed invisible until the 14:46:09 change back to B."
  confirming_evidence:
    - "Intel-IGS-Logs: display changes only at 14:44:28.9, 14:44:38.2, 14:46:09.0 (then 14:46:52+), each applied by the service 2.4-2.7 s later; layout C was real for 91 s"
    - "Service: 14:44:40.877 slot 0 -> [1920,0,3840,1080]; 14:46:11.709 slot 0 -> [-1920,0,0,1080]; Renderer-0 logged both moves as successful"
    - "14:46:38 snapshot: Progman [-1920..1920]; slot 1 at [0..1920] => its client offset was 1920 since 14:44:31 => Progman had moved to origin -1920 before 14:44:31 and, if it had moved to C origin 0, slot 1 would have covered DISPLAY1 with video, contradicting the user"
    - "User report 14:45:47 (in layout C): no video on the real screen; answer 14:54: normal static wallpaper, not black/frozen/shifted"
    - "place(): local = target - ClientToScreen(Progman origin); geometry.rs to_parent subtracts the origin; set_rect has no verify(); order-guard hook covers 0x8000-0x8004 only (no LOCATIONCHANGE)"
  falsification_test: "With the VDD at [1920,0] and DISPLAY1 primary (state A), have the user drag the virtual display to the left of DISPLAY1 in Settings (origin-only change, same primary) and/or repeat 'Make this my main display' until Windows applies the second layout; a PMv2-aware read-only probe compares Progman's rect with the virtual screen for 30 s. If Progman always follows the virtual screen promptly, the 'Progman stayed at B geometry' link is wrong and the symptom needs another explanation."
  fix_rationale: "Diagnose-only. The defect on Sucrose's side is that a surface's visibility depends on Progman's current geometry but Sucrose (a) places only against the origin at one instant, (b) never checks that the target is inside Progman or that the move took effect, (c) never re-places when Progman moves/resizes later, and (d) re-places only monitors whose rect changed. Fixing (a)-(d) addresses both the observed clipping and the latent drag-by-origin case; the explorer behaviour is an environmental trigger Sucrose has to tolerate."
  blind_spots: "Progman's rect during 14:44:38-14:46:09 was not observed (inferred from slot 1's fixed offset and the user's report). Why Windows/VDD applied layout C 9.3 s after the primary switch and reverted at 14:46:09 is unknown (same two-step pattern on 2026-11-22 19:02:26/34). Whether the bare desktop window paints the wallpaper on 24H2 (it would explain 'normal wallpaper' rather than black) is assumed, not tested. Whether explorer ever resizes Progman later without another display change is unknown."
  candidate_causes:
    - "code: set_rect/place positions in Progman client coordinates at one instant, no verify, no re-place on Progman LOCATIONCHANGE, SetRect only for changed monitors (crates/sucrose-platform/src/os_windows/surface.rs, apps/sucrose/src/service.rs move_to + topology.rs diff)"
    - "environment: explorer (Windows 11 24H2 raised desktop) does not resize Progman for a secondary-monitor move that shifts the virtual-screen origin; Windows/VDD by MTT applies a second layout ~9 s after 'Make this my main display'"
    - "eliminated: message delivery / debounce (IGS timeline), transient snapshot (two equal looks + 91 s steady), z-order/composition (snapshot order correct, no guard activity)"
  and_gate: "yes - the failure needed (1) a layout change that moved DISPLAY1 to a region outside Progman while leaving the primary in place, (2) explorer not resizing Progman for it, and (3) Sucrose having no verification or Progman-change re-placement; removing any one (e.g. explorer resizing Progman, or Sucrose re-placing on Progman LOCATIONCHANGE) would have avoided or bounded the blank screen."

## Symptoms

expected: UAT test 7 (c): re-enable a (virtual) display that becomes the primary; every monitor keeps showing the video, the master stays, no seek-back, no offset.
actual: After making the virtual display (\\.\DISPLAY9) the main display, the real screen (\\.\DISPLAY1, laptop panel) showed the normal static Windows wallpaper (not black, not a frozen frame, not a shifted video). The virtual display kept playing.
errors: None reported. Logs: C:\Users\Taiizor\AppData\Roaming\Sucrose\Log\Service.2026-11-23.log, Renderer-0.2026-11-23.log (slot 0 = DISPLAY1, master, pid 14808), Renderer-1.2026-11-23.log (slot 1 = DISPLAY9, follower, pid 12364). Relevant window 14:44:31Z-14:48:33Z.
reproduction: UAT test 7 (02-UAT.md, gap G-02-7). SUCROSE_LOG=debug; start with DISPLAY1 only; enable virtual DISPLAY9 (placed at [1920,0], follower spawned); disable and re-enable it; Settings > Display > "Make this my main display" on DISPLAY9.
started: Discovered during UAT on 2026-11-23 (release build of HEAD after WR-05..WR-18 fixes).

## Eliminated

- hypothesis: (5) a layered child no longer composited, or below a re-created WorkerW, after the primary changes
  evidence: 14:46:38 snapshot shows SHELLDLL_DefView > slot 1 > slot 0 > WorkerW (correct order) with both surfaces and their mpv children visible; neither Renderer log has an order-guard "order restored"/"holds back" line in the session; slot 1 kept playing on DISPLAY9 through the whole period. Not needed to explain the symptom; the geometry alone does.
  timestamp: 2026-11-23T15:06:47.565Z

- hypothesis: (2 as stated) the surface was positioned against a stale Progman origin while explorer moved Progman after the primary change
  evidence: For A->B the slot 1 offset (1920) proves explorer had already moved Progman before the 14:44:31 set_rect, so no race there. For B->C the origin used (-1920) was Progman's actual origin, which then did not change; the problem is that the target lay outside Progman, not that the origin was stale. (A stale-origin race remains a latent risk of the same design, see Evidence.)
  timestamp: 2026-11-23T15:06:47.565Z

- hypothesis: (1) a display change after 14:44:40Z was not delivered or was debounced away (two quick changes, the second suppressed)
  evidence: Intel-IGS-Logs shows display-change activity only at 14:44:28.9, 14:44:38.2 and next 14:46:09.0; the service applied each of them 2.4-2.7 s later (14:44:31, 14:44:40, 14:46:11). Nothing happened in between to miss.
  timestamp: 2026-11-23T15:03:31.091Z

- hypothesis: (4) the 14:44:40 snapshot was a transient state Windows reported mid-reconfiguration
  evidence: two looks 500 ms apart agreed (that is what makes Debounce apply), and no display change followed for 91 s (IGS log). Layout C was the settled OS layout from 14:44:38 to 14:46:09.
  timestamp: 2026-11-23T15:03:31.091Z

## Evidence

- timestamp: 2026-11-23T14:55:20.893Z
  checked: .planning/debug/knowledge-base.md
  found: Does not exist; no MemPalace recall available in this session. Related prior sessions (not KB entries) exist: explorer-restart-wallpaper-not-restored (WorkerW above surfaces), non-primary-monitor-unplug-not-detected (WM_DISPLAYCHANGE delivered late via PENDING queue).
  implication: No known-pattern match; the two related sessions are candidate patterns (z-order / message delivery).

- timestamp: 2026-11-23T15:01:23.528Z
  checked: Service.2026-11-23.log full (not only to 14:46Z as the gap evidence says)
  found: Monitor changes applied after 14:44:40Z exist: 14:46:11.709 slot 0 DISPLAY1 -> [-1920,0,0,1080] (actions=1); 14:46:54.720 slot 0 -> [0,0,1920,1080] and slot 1 DISPLAY9 -> [1920,0,3840,1080] (user made DISPLAY1 primary again); 14:47:02 slot 1 -> [1920,0,5760,2160]; 14:47:22 slot 1 -> [1920,0,3840,1080]; 14:47:27 no change; Quit 14:48:33. Renderer-0 logged "surface moved" for each of its moves; Renderer-1 at 14:44:31 [0..1920], 14:46:54, 14:47:02, 14:47:22.
  implication: The service believed DISPLAY1 at [1920..3840] only from 14:44:40.9 to 14:46:11.7; the 14:46:38 window snapshot was taken after the 14:46:11 re-sync, so it agrees with the service, not against it. The gap entry statement "no later monitor change was logged up to 14:46Z" is wrong.

- timestamp: 2026-11-23T15:01:23.528Z
  checked: Session transcript timestamps (orchestrator session 50774283...): user messages and tool calls
  found: User asked at 14:43:38 only to tick "Make this my main display" on the 2nd display. User report "iki dakika oldu ... gercek ekranimda video oynatilmiyor suan. ana ekranim virtual" was sent 14:45:47.9Z. The orchestrator ran no PowerShell before 14:46:26 (first probe 14:46:26-28 failed to find Progman, second 14:46:36-38 gave the snapshot). The "normal static wallpaper" answer was given at 14:54:18 as a recollection of that period.
  implication: The failing observation was made while the service had last applied DISPLAY1=[1920..3840] (14:44:40.9-14:46:11.7). The 14:46:11 re-sync was not caused by the orchestrator; the user did nothing the orchestrator asked for at that time.

- timestamp: 2026-11-23T15:01:23.528Z
  checked: apps/sucrose/src/service.rs 593-662, topology.rs Debounce/diff, event_loop.rs loop_proc/WM_DRAIN
  found: WM_DISPLAYCHANGE/WM_DPICHANGED/WM_SETTINGCHANGE(SPI_SETWORKAREA) -> PENDING + WM_DRAIN -> handler arms 2000 ms debounce; first look; 500 ms settle; second look; equal -> apply_snapshot -> diff(old,new) gives SetRect only for monitors whose rect/work/dpi changed. An apply at 14:44:40.877 proves the OS reported DISPLAY1=[1920,0,3840,1080] at ~14:44:40.38 and ~14:44:40.88 and that no display event was handled between those looks; any later event would have produced another apply ~2.5 s later, and none came before 14:46:11.
  implication: Either the OS really was in layout C (DISPLAY9 [0..1920] primary, DISPLAY1 [1920..3840]) until ~14:46:09, or it went back to B without any display message reaching the service.

- timestamp: 2026-11-23T15:01:23.528Z
  checked: crates/sucrose-platform/src/os_windows/surface.rs place()/set_rect(); render.rs SetRect handling
  found: set_rect() -> place(): ClientToScreen(parent=Progman) origin read at that instant, SetWindowPos with target - origin (Progman client coordinates). Nothing records or follows Progman later: when explorer moves/resizes Progman (its origin = virtual-screen origin), every child keeps its client offset and shifts on screen by the origin delta. A surface is re-placed only when the service sends SetRect, i.e. only when ITS monitor rect changed.
  implication: Surface screen position = client offset fixed at the last set_rect + current Progman origin. A virtual-screen origin change that leaves one monitor rect unchanged displaces that monitor surface; a set_rect that runs before explorer moved Progman computes the offset against the old origin.

- timestamp: 2026-11-23T15:03:31.090Z
  checked: Windows event logs 14:43:30Z-14:47:40Z (read-only Get-WinEvent over every enabled log) and PnP display devices
  found: Intel-IGS-Logs/App (Intel Graphics Software, WindowsDisplayManagerWrapper) logs a "GetMonitorName 256: VDD by MTT" + "GetMonitorName 8388688" pair on every display-configuration change, at exactly: 14:44:28.904, 14:44:38.234, 14:46:09.044, 14:46:52.324, 14:46:59.341, 14:47:19.380, 14:47:24.918. Each is followed 2.4-2.7 s later by the service debounce result (14:44:31.30, 14:44:40.88, 14:46:11.71, 14:46:54.72, 14:47:02.08, 14:47:22.04, 14:47:27.34 no change). No other change between 14:44:38.2 and 14:46:09.0. Virtual display = "Virtual Display Driver" (ROOT\DISPLAY\0000), monitor "Generic Monitor (VDD by MTT)"; real panel = BOE0823 integrated monitor.
  implication: An independent observer saw exactly the same display changes as the service: no event was missed or debounced away, and the 14:44:38 layout (C: DISPLAY9 [0..1920] primary, DISPLAY1 [1920..3840]) was the real OS layout for ~91 s until a real change back to B at 14:46:09. The two layout changes 9.3 s apart after "Make this my main display" (B, then C) come from Windows/VDD, as on 2026-11-22 19:02:26/19:02:34.

- timestamp: 2026-11-23T15:06:47.565Z
  checked: Geometry replay of every surface (client offset fixed at its last set_rect; screen = Progman origin + offset) against the 14:46:38 snapshot
  found: Slot 1 (DISPLAY9) was told only at 14:44:31 ([0..1920]) and 14:46:54; the snapshot shows it at screen [0..1920] with Progman at [-1920..1920], so its client offset was 1920 for the whole 14:44:31-14:46:38 span (the order guard only changes z-order, SWP_NOMOVE). If Progman had moved to layout C origin 0 ([0..3840]), slot 1 would have sat at [1920..3840] = DISPLAY1 and the real screen would have shown the follower video. The user saw no video on DISPLAY1 at 14:45:47 (layout C), so Progman stayed at B geometry [-1920..1920] during C. With origin -1920, slot 0 set_rect([1920,0,3840,1080]) at 14:44:40.877 gave Progman-client x=3840 (to_parent subtracts the origin), i.e. a rectangle wholly outside Progman client area 0..3840 -> clipped to nothing. DISPLAY1 [1920..3840] lay outside Progman altogether, so neither the video nor explorer WorkerW covered it; the static image is the desktop window own wallpaper painting. Slot 1 stayed correct on DISPLAY9 by accident. At 14:46:11 (back to B) slot 0 was told [-1920..0] -> client 0 -> on DISPLAY1 again, matching the 14:46:38 snapshot.
  implication: Explains the user observation exactly (real screen = static wallpaper, not black, not frozen, not shifted; virtual display and master clock unaffected). Requires A->B to have moved Progman (consistent: slot 1 client offset 1920 after the 14:44:31 set_rect means the origin was already -1920 then) and B->C not to have moved it (inferred, not observed).

- timestamp: 2026-11-23T15:06:47.565Z
  checked: surface.rs set_rect()/place() vs attach verify(); order guard hook range; service move_to; legacy Handler.DisplaySettingsChanged
  found: set_rect() calls place() and returns Ok without verify(): no check that the surface ended at the target or that the target lies inside Progman (RectPx::covers exists but is unused here); the renderer logs "surface moved" either way. The order guard hooks EVENT_OBJECT_CREATE..EVENT_OBJECT_REORDER only, so a later Progman move/resize (EVENT_OBJECT_LOCATIONCHANGE) re-places nothing. service.rs move_to sends SetRect only for monitors whose rect/work/dpi changed (topology::diff). Legacy C# (src/Shared/Engine/Sucrose.Shared.Engine/Event/Handler.cs DisplaySettingsChanged): hides the window, waits 2000 ms, re-initializes screens, waits 500 ms, then ContentRendered re-runs WallpaperWindow placement for every engine window, changed or not.
  implication: Sucrose cannot notice or recover from a surface that is placed outside its parent, and never re-places surfaces when Progman geometry changes after the debounce. Second, latent failure mode of the same design: when explorer DOES move Progman for an origin-only change, the surface of a monitor whose rect did not change is dragged off its monitor by the origin delta and is not told to move (diff gives it no SetRect).

- timestamp: 2026-11-23T17:31:45.328Z
  checked: Spike (02-26): release build with the placement check (02-23), the location watch (02-24) and re-place-all (02-25), SUCROSE_LOG=debug, UAT test 7(c) and an origin-only drag. Run 17:20:50Z to 17:30:36Z (maintainer clock is UTC+3, confirmed by log file mtimes 20:27:58 local = 17:27:58Z), monitors DISPLAY1 (slot 0, laptop panel) and DISPLAY9 (slot 1, virtual display), Service and both Renderer logs read in full. The maintainer gave no clock times; the observations below are qualitative.
  found: Four display changes, each with the same shape. Explorer moved Progman first (renderer location watch fires), the service applied the new layout 1.7 to 2.1 s later (monitor-change debounce) and re-placed both surfaces. Timeline (UTC, Progman rect is the parent, verdict as logged):
  (start) 17:20:50 both slots attached Shown, Progman [0,0,3840,1080], slot 0 target [0..1920], slot 1 target [1920..3840]; slot 1 elected master at 17:20:53 (role Master), slot 0 follower.
  (1) 17:23:15.76 scenario A, DISPLAY9 made main: Progman -> [-1920,0,1920,1080] (the virtual screen). Watch re-place: slot 1 at its old target [1920..3840] is outside Progman, verdict Hidden (WARN "lies outside the desktop window"); slot 0 at its old target [0..1920], Shown but on the stale rectangle. 17:23:17.58 service "applying a monitor change" (DISPLAY1 [-1920..0], DISPLAY9 [0..1920] primary), re-placed both, slot 1 "inside the desktop window again", both Shown. Outside episode: slot 1, 1.82 s. Only ONE layout was applied this time (no second layout about 9 s later as in the UAT), and no further placement or parent move followed for the 2 minutes until (2).
  (2) 17:25:32.00 DISPLAY1 made main again: Progman -> [0,0,3840,1080]. Slot 0 old target [-1920..0] outside, Hidden; slot 1 stale but Shown. 17:25:33.73 service re-placed both (DISPLAY1 [0..1920], DISPLAY9 [1920..3840]), both Shown. Outside episode: slot 0, 1.73 s.
  (3) 17:26:49.54 scenario B, virtual display dragged to the left of DISPLAY1: Progman -> [-1920,0,1920,1080]. Slot 1 old target [1920..3840] outside, Hidden; slot 0 unchanged target [0..1920], local x shifted by the origin delta, Shown. 17:26:51.64 service re-placed (slot 0 changed=false, slot 1 -> [-1920..0]), Shown. Outside episode: slot 1, 2.11 s.
  (4) 17:27:56.26 virtual display dragged back to the right: Progman -> [0,0,3840,1080]. Slot 1 old target [-1920..0] outside, Hidden; slot 0 Shown. 17:27:58.30 service re-placed (slot 1 -> [1920..3840]), Shown. Outside episode: slot 1, 2.05 s.
  After (4) no further event until the app was stopped at 17:30:36Z. Longest outside episode 2.11 s; no episode was open at the end of the run. Every Progman rectangle change of every slot has its own "the desktop window moved" line (8 of 8), and the parent of each later "surface moved" equals the parent of the watch line before it.
  Maintainer: video on both monitors, in sync; on the primary switch (3) and at every origin change (4) the video on the virtual display (or perhaps one screen) went away and came back, judged normal; layout restored as at the start; overall pass. This matches the log: DISPLAY9 (slot 1) is the one Hidden in (1), (3), (4), about 2 s each; DISPLAY1 (slot 0) in (2).
  Classification: (a) yes, every outside episode ended within 2.11 s through the service's SetRect after the watch had re-placed at the old target (the expected order, debounce 1.7 to 2.1 s). (b) no, no episode lasted longer than about 3 s and no parent rectangle stayed stale. (c) no, the watch missed no parent move. (d) no, no monitor lacked video while its surface was Shown, the master was elected once (17:20:53) and never again, no seek on the follower (all 19 drift summaries seeks=0, no "drift beyond half a second" line).
  Test 7(c) details: master clock elected only at start (slot 1 = DISPLAY9, which became primary); no second election after the primary switch; slot 1 kept playing as master through its Hidden episode; no seek on either renderer; follower (slot 0) max drift per 30 s summary 1.99 to 4.33 frames (4.33 frames is about 72 ms at 16.66 ms per frame) in the 17:23:15 to 17:25:32 window; largest of the run 15.02 frames (about 250 ms) at 17:21:46.99, before any display change, with no seek.
  implication: Blind spot (Progman's rectangle during the failure) answered for this run: Progman always took the full virtual screen rectangle together with the layout (the virtual screen equals Progman in all four changes), so explorer kept up, and it moves Progman on an origin-only change (3, 4), which confirms the latent sibling of the root cause; the fix of 02-23 to 02-25 re-places the surfaces within about 2 s each time, which the maintainer judged normal. Caveat: Windows applied one layout per change here, not the UAT's two-step B then C (C moved only DISPLAY1 and left Progman at B), so the inferred "explorer keeps Progman at B during C" was neither confirmed nor refuted: this run cannot show a class (b) episode because the sequence that produced it did not occur. By the plan's rule this evidence (class (a) without (b), (c) or (d)) supports option "wait"; "fallback" would be supported only if a B-then-C sequence recurs with a long outside episode.

## Resolution

root_cause: "AND-gate of three conditions: (1) After 'Make this my main display' on DISPLAY9 Windows/the VDD applied two layouts: 14:44:28.9 B (DISPLAY9 [0..1920] primary, DISPLAY1 [-1920..0]) and 14:44:38.2 C (DISPLAY1 moved to [1920..3840], primary unchanged), C lasting until a real change back to B at 14:46:09.0; the service saw and applied each correctly. (2) Explorer kept Progman at B geometry [-1920..1920] during C (it moved Progman for the primary switch, not for the secondary-only move) - inferred from slot 1's fixed client offset and the user's observation. (3) Sucrose's surface is a child of Progman, and DesktopSurface::set_rect (surface.rs place) converted DISPLAY1 [1920..3840] to Progman client x=3840, wholly outside Progman, so the slot 0 surface was clipped to nothing while the renderer logged 'surface moved' and kept playing as master; set_rect does not verify the result or check the target against Progman, the order guard does not watch Progman's location, and the service re-places only monitors whose rect changed, so nothing recovered until the next display change (14:46:11). The real screen therefore showed the desktop window's own static wallpaper. Latent sibling of (3): if explorer does move Progman on an origin-only change, the surface of a monitor whose rect did not change is dragged off its monitor by the origin delta and never told to move."
fix:
verification:
files_changed: []

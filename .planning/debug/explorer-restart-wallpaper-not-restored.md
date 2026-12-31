---
status: diagnosed
trigger: "explorer-restart-wallpaper-not-restored: After explorer.exe is killed and restarted, the wallpaper comes back on every monitor within seconds and the tray icon returns (UAT 02 test 2, gap G-02-2a)"
created: 2026-11-22T20:27:42.329Z
updated: 2026-11-22T20:36:28.274Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: Bohrbug (deterministic once the order is "surface attached before Progman processes 0x052C")
hypothesis: CONFIRMED (code defect confirmed, z-order step inferred) - see Resolution.root_cause
test: done - logs of all six attach runs, surface.rs code path, Shell-Core event log, read-only live tree dump
expecting: n/a (diagnose-only)
next_action: return ROOT CAUSE FOUND to the orchestrator (goal: find_root_cause_only); fix belongs to plan-phase --gaps
reasoning_checkpoint:
  hypothesis: "After TaskbarCreated the renderers are respawned 500 ms later into a shell whose desktop thread is still initializing; Progman does not process 0x052C within 1 s, the code attaches the LayeredChild under DefView anyway while no wallpaper WorkerW exists, and when explorer later processes the queued 0x052C it creates the opaque full-screen WorkerW directly under DefView, i.e. above both Sucrose surfaces, which hides the video; nothing in Sucrose verifies or re-asserts the z-order after attach"
  confirming_evidence:
    - "both renderers sent 0x052C (code: only when no wallpaper WorkerW exists) and both timed out at the same instant 19:05:35.9019, so the WorkerW did not exist at attach time"
    - "every visible run attached while a WorkerW already existed (19:05:45, 19:06:36 no warning; 19:07:41 R1 saw the WorkerW ~7-20 ms after R0's send and R0 attached a second later)"
    - "verify() passed (root Progman, visible, rect) - it has no z-order check, so a later WorkerW above the surface is invisible to the code"
    - "live tree: the WorkerW is opaque, visible, covers the whole virtual desktop and sits directly under DefView"
  falsification_test: "repro with SUCROSE_LOG=debug + a read-only GW_HWNDNEXT dump of Progman's children a few seconds after the renderers attach post-restart: H1 is false if the order is DefView, Sucrose surfaces, WorkerW (surfaces above the WorkerW) or if the WorkerW existed in the debug snapshot logged at attach"
  fix_rationale: "(not applied - diagnose-only) make the attach wait for the WorkerW the 0x052C creates (treat a timeout as a failed attempt and retry within ATTACH_TIMEOUT) and/or place the WorkerW under the surface and verify the order, with an event-driven re-check after a shell restart"
  blind_spots: "explorer's exact z-order placement of a newly created WorkerW is inferred (classic-layout analogue + live tree), not observed; no debug snapshot of the 19:05:35 tree; why the shell took ~41 s to broadcast TaskbarCreated was not investigated (GPU saturation by the still-running old renderers, G-02-2b, is a plausible contributor)"
  candidate_causes:
    - "code: surface.rs attaches although Progman did not answer 0x052C and no WorkerW exists; verify() lacks a z-order check; no post-attach re-check"
    - "environment: explorer desktop thread busy ~42 s after shell start (Intel GPU saturated by the orphaned old renderers, G-02-2b) so the queued 0x052C is processed only after the attach"
    - "code (timing): service respawns 500 ms after TaskbarCreated, before the desktop is ready"
  and_gate: "yes - needs (1) Progman not processing 0x052C before the attach (environment/timing) AND (2) code that attaches anyway and never checks z-order against a later WorkerW. Removing (2) is sufficient; (1) explains why the normal starts work"

## Symptoms
<!-- Written during gathering, then IMMUTABLE -->

expected: taskkill /IM explorer.exe /F then start explorer.exe; plug/unplug or enable/disable a (virtual) display; change the display scale while running. Expected: the wallpaper comes back on every monitor within seconds and the tray icon returns; plugging adds a renderer, unplugging closes only that monitor's renderer; a scale change moves the surfaces without restarting playback.
actual: gap G-02-2a - "tekrar geri gelmedi videolar" (the videos did not come back after the explorer restart). Service.log 19:05:34Z: 'the shell restarted, replacing the renderers closing=[0, 1]'; both renderers restarted after 500ms. Renderer-0/1 19:05:35Z: 'Progman did not answer the WorkerW message within a second', then 'surface attached' anyway, but nothing was visible.
errors: Renderer-0/1 2026-11-22T19:05:35Z WARN 'Progman did not answer the WorkerW message within a second' then 'surface attached layout=Raised strategy=LayeredChild' anyway; Service 19:05:34Z 'the shell restarted, replacing the renderers' and both renderers restarted after 500ms
reproduction: Test 2 in UAT (.planning/phases/02-m1-video-wallpaper-on-the-desktop-windows/02-UAT.md), gap G-02-2a
started: Discovered during UAT on 2026-11-22 (release build of develop-rust at 46f92060)

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: H4 - mpv did not present into the new surface
  evidence: the identical attach+engine path (LayeredChild, d3d11va, same video) was visible at 19:05:45, 19:06:36 and 19:07:42; at 19:05:36 mpv logged 'playback started' and the same A/V desync warnings as the visible runs; the only difference of the failing run is the shell state at attach time
  timestamp: 2026-11-22T20:36:28.273Z

- hypothesis: H3 - Progman not yet at its final rect, surfaces clipped
  evidence: Progman was ~42 s old at 19:05:35 (shell logon tasks at 19:04:53Z) and already held SHELLDLL_DefView; a 0,0-origin clip would at most hide monitor 2, but both monitors lost the video; nothing moved the surfaces later
  timestamp: 2026-11-22T20:36:28.273Z

- hypothesis: H2 - explorer destroyed/recreated Progman after the attach (not fully eliminated, unsupported)
  evidence: no 'the desktop surface was destroyed by the shell' / exit 3 in the 6.5 s between attach and Quit; the renderers kept running and logging normally. Caveat: the explorer kill itself did not deliver WM_DESTROY to cross-process children either, so a silent orphaning cannot be excluded without a tree dump
  timestamp: 2026-11-22T20:36:28.273Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-11-22T20:27:42.329Z
  checked: .planning/debug/knowledge-base.md
  found: does not exist (no prior resolved sessions)
  implication: no known-pattern candidate; MemPalace not consulted (not configured for this session)

- timestamp: 2026-11-22T20:34:40.699Z
  checked: Service.2026-11-22.log 19:05:34-19:05:42Z
  found: TaskbarCreated handled at 19:05:34.099 (closing=[0,1]); old renderers exited 0 (class=Clean, not SurfaceLost); new renderers pid 52236/37224 spawned 19:05:34.86, Assign at .882/.883; 'wallpaper status playing' at 19:05:35.945; user chose Quit at 19:05:42.2 (8 s later)
  implication: service-side respawn path worked as designed; failure is inside the new renderers' attach/visibility

- timestamp: 2026-11-22T20:34:40.699Z
  checked: Renderer-0/1 logs 19:05:34.88-19:05:36
  found: both renderers logged 'Progman did not answer the WorkerW message within a second' at the SAME instant 19:05:35.9019 (1.02 s after assignment), then 'surface attached layout=Raised strategy=LayeredChild' at 19:05:35.919 with actual==target, style 0x56000000 (WS_CHILD|WS_VISIBLE|CLIPSIBLINGS|CLIPCHILDREN), ex_style 0x8080080 (NOACTIVATE|LAYERED|TOOLWINDOW); mpv 'playback started hwdec=d3d11va' ~0.8 s later; no error
  implication: attach and verify() succeeded; the invisibility happened after/outside what verify() checks

- timestamp: 2026-11-22T20:34:40.699Z
  checked: crates/sucrose-platform/src/os_windows/surface.rs try_attach()/send_spawn_message()
  found: 0x052C is only sent when Shell::capture() finds NO wallpaper WorkerW (neither a WorkerW child of Progman nor a classic top-level one). A SendMessageTimeoutW timeout only logs a warning; the code re-captures and attaches anyway. LayeredChild does SetParent(Progman) + SetWindowPos(surface, insert_after=DefView). verify() checks only GA_ROOT==Progman, IsWindowVisible and GetWindowRect==target; it never checks the z-order relative to the WorkerW, and nothing re-checks the surface after attach
  implication: at 19:05:34.88 neither renderer saw a wallpaper WorkerW in the new Progman, both 0x052C messages were left queued in a Progman thread that was not pumping, and the surfaces were attached under DefView with no WorkerW sibling yet

- timestamp: 2026-11-22T20:34:40.699Z
  checked: Renderer-0/1 logs of the later runs (19:05:45, 19:06:36, 19:07:41)
  found: 19:05:45 and 19:06:36 (no explorer restart in between): no Progman warning in either renderer, so a WorkerW already existed and the surfaces were placed above it; video visible (user saw it stutter). 19:07:41 (explorer had restarted at 19:07:37, Sucrose started 4 s later): Renderer-0 sent 0x052C at ~19:07:41.513 and timed out at 19:07:42.520, but Renderer-1 attached at 19:07:41.535 WITHOUT the warning, i.e. it already saw the WorkerW ~7-20 ms after Renderer-0's send; Renderer-0 then attached at 19:07:42.546 under DefView, above that WorkerW, and the real monitor played (user continued the monitor tests)
  implication: explorer creates the WorkerW as soon as Progman processes 0x052C even when the handler does not return within 1 s; a timeout alone is harmless when the WorkerW appears BEFORE the attach. The 19:05:34 run is the only run where both renderers timed out together, i.e. Progman processed neither message within 1 s, so the WorkerW was created AFTER the surfaces were attached

- timestamp: 2026-11-22T20:34:40.699Z
  checked: Microsoft-Windows-Shell-Core/Operational (wevtutil, read-only), 19:00-19:12Z
  found: shell logon tasks (AllLogonTasks ... NotifyTrayStartIsReady ... RunOnce) at 19:04:53-19:05:05Z and again at 19:07:37-19:07:49Z (displayed as 22:04/22:07 local); nothing at 19:05:34
  implication: explorer restart #1 began ~41 s before the service handled TaskbarCreated (19:05:34.099); the shell was still busy at 19:05:35 (Progman not answering). Explorer restart #2 at 19:07:37Z happened while Sucrose was stopped (service stopped 19:07:22, started 19:07:41)

- timestamp: 2026-11-22T20:34:40.699Z
  checked: Renderer-0/1 logs between the explorer kill (~19:04:5x) and 19:05:34
  found: no 'the desktop surface was destroyed by the shell' line anywhere in the day's logs; the old renderers (pid 64352, 47956) logged nothing until 'the service asked this renderer to close' at 19:05:34.099 and exited 0
  implication: killing explorer.exe did NOT deliver WM_DESTROY to the cross-process child surfaces (the SURFACE_LOST/exit 3 path assumed in plan 12 never fired); recovery depended only on TaskbarCreated, which came ~41 s after the shell started. Secondary finding, not the cause of the invisible new surfaces

- timestamp: 2026-11-22T20:36:28.273Z
  checked: read-only dump of the live shell tree (PowerShell Add-Type: FindWindow/GetWindow(GW_CHILD, GW_HWNDNEXT)/GetWindowLongPtr/GetWindowRect; no window created, no message sent), explorer pid 43712 started 19:30:37Z, Sucrose not running
  found: Progman ex=0x200080 (NOREDIRECTIONBITMAP|TOOLWINDOW) rect [0,0,3840,1080] tid 60304 -> child[0] SHELLDLL_DefView ex=0x80000 (LAYERED) tid 60304; child[1] WorkerW style=0x58000000 (WS_CHILD|WS_VISIBLE|WS_CLIPSIBLINGS) ex=0x0 rect [0,0,3840,1080] tid 60304, i.e. directly under DefView. Shell_TrayWnd is on another thread (tid 63804)
  implication: the wallpaper WorkerW is an opaque, visible, full-virtual-desktop sibling that explorer keeps directly under DefView (the raised-layout analogue of the classic 'WorkerW right after the DefView holder'). Whatever sits below it is fully covered. The desktop (Progman) thread is not the tray thread, so TaskbarCreated says nothing about Progman being ready

- timestamp: 2026-11-22T20:36:28.273Z
  checked: all Renderer logs of the day for DEBUG lines
  found: 0 DEBUG lines (UAT ran at INFO); the 'shell window tree' snapshot that try_attach logs at debug level was not captured
  implication: the exact Progman child order right after the 19:05:35 attach was not recorded; the z-order step is inferred, not observed (blind spot)

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: |
  crates/sucrose-platform/src/os_windows/surface.rs attaches the Raised/LayeredChild surface even when the shell is not ready.
  After TaskbarCreated (handled at 19:05:34.099, ~41 s after the shell logon tasks at 19:04:53Z) the service respawned both
  renderers after 500 ms. Each renderer found the new Progman with SHELLDLL_DefView but no wallpaper WorkerW, sent 0x052C
  (send_spawn_message), and Progman's thread processed neither message within the 1 s SendMessageTimeoutW (both timed out at
  19:05:35.9019). The timeout is only logged; try_attach re-captured and placed each surface under DefView with no WorkerW
  sibling, verify() (root/visible/rect only) passed, and playback started. The queued 0x052C messages were processed later and
  explorer created its opaque, visible, full-virtual-desktop WorkerW child of Progman directly under DefView, i.e. above both
  Sucrose surfaces, so the static wallpaper covered the videos. Nothing re-checks the z-order after attach (no WorkerW-below-
  surface check in verify(), no event-driven re-assert), so the renderers kept playing invisibly. AND-gate: this needs the shell
  to still be initializing at attach time (environment; normal starts find the WorkerW already present and work), plus the code
  that attaches anyway without enforcing/verifying the order relative to the WorkerW (the defect).
secondary_findings:
  - "Killing explorer.exe did not deliver WM_DESTROY to the cross-process child surfaces: the SURFACE_LOST (exit 3) path never fired; the old renderers kept running (and loading the Intel GPU) until TaskbarCreated arrived ~41 s later. Recovery relies only on TaskbarCreated."
  - "TaskbarCreated came from the tray thread (Shell_TrayWnd tid differs from Progman tid), so it does not mean the desktop thread is ready."
fix:
verification:
files_changed: []

---
status: diagnosed
trigger: "renderer-runs-on-power-saving-gpu: The video wallpaper plays smoothly with audio on the maintainer's hybrid-GPU laptop, as the C# MpvPlayer does (UAT gap G-02-2b)"
created: 2026-11-22T20:27:42.290Z
updated: 2026-11-22T20:33:33.216Z
goal: find_root_cause_only
---

## Current Focus

bug_class: Bohrbug (deterministic per renderer process: the D3D11 adapter is fixed when libmpv creates its device)
hypothesis: CONFIRMED - no GPU preference for sucrose.exe -> libmpv d3d11 device on DXGI adapter 0 = adapter of the primary display = Intel UHD when the internal panel is primary -> iGPU saturated by 4K60 HEVC -> A/V desync, underruns, ~0.28x playback
test: done (log differential by spawn-time primary display; read-only DXGI adapter/output enumeration; theme header check; legacy code read; user's 19:38Z GpuPreference experiment)
expecting: n/a
next_action: return ROOT CAUSE FOUND to the orchestrator (goal find_root_cause_only); fix belongs to a gap-closure plan that ports DESK-12 into Phase 2

reasoning_checkpoint:
  hypothesis: "Renderers stutter because sucrose.exe has no UserGpuPreferences entry, so libmpv's D3D11 device lands on the Intel UHD (DXGI adapter 0 while the Intel-driven panel is primary), which cannot render the 4K60 HEVC theme in real time"
  confirming_evidence:
    - "User experiment 19:38Z: adding only GpuPreference=2 for target\\release\\sucrose.exe made the same build + same theme smooth on the RTX 3050 (0 desync, 0 drift seeks)"
    - "Log differential: renderers spawned while the virtual display (RTX 3050-rendered) was primary were smooth even as master on the real 144 Hz panel; every renderer spawned with DISPLAY1 primary desynced within ~1 s"
    - "DXGI probe: adapter 0 = Intel UHD owning DISPLAY1 (primary); the virtual display's output belongs to the RTX 3050 adapter"
    - "02-15 measurement: Rust renderer 0 MB dedicated GPU memory (iGPU) vs C# 733 MB dedicated (dGPU)"
    - "No GPU selection code anywhere in crates/ apps/; DESK-12 scheduled for Phase 5"
  falsification_test: "With the user's sucrose.exe GpuPreference value removed and the internal panel primary, a renderer whose D3D11 device is verified to be on the RTX 3050 (GPU Engine counter LUID 0xFAEB-family) still logs A/V desync with the same theme; or a renderer on the Intel UHD plays the 4K60 theme in real time"
  fix_rationale: "Porting the GPU preference (write GpuPreference=<Engine.json GraphicPreference, default 2> for the renderer exe before renderers spawn) puts libmpv on the high-performance adapter independent of which display is primary, exactly as the C# MpvPlayer does; it removes the cause rather than lowering render quality"
  blind_spots: "Did not switch the primary display to the virtual one to observe adapter 0 = RTX 3050 directly (would change the maintainer's display settings); relies on DXGI's documented ordering plus the output-ownership probe. No per-process GPU counters exist for the 18:48-19:02Z smooth window. Did not measure whether the C# option set (also deband=yes) would equally overload the iGPU; that is G-02-6. Users with only an iGPU, or GraphicPreference=PowerSaving, still depend on the render cost being low enough."
  candidate_causes:
    - "code: GPU preference (DESK-12) not ported; libmpv uses default adapter (CONFIRMED primary cause)"
    - "environment: internal Intel-driven panel primary on a hybrid laptop decides DXGI adapter 0 (contributing)"
    - "data: selected theme is 3840x2160 60 fps HEVC (~22.7 Mbps) (contributing)"
    - "config: deband=yes at source resolution and profile=low-latency raise per-frame iGPU cost (contributing, G-02-6 / REVIEW IN-10; not needed to explain the gap since the same options are smooth on the RTX 3050)"
  and_gate: "yes - the stutter needs (a) no GPU preference AND (b) the Intel iGPU being adapter 0 (internal panel primary) AND (c) a frame cost above the iGPU budget (4K60 HEVC + current options). (a) is the defect in our code and the parity gap; (b) is normal laptop state; (c) is the user's content plus legacy-parity options. Removing (a) is sufficient on this machine (19:38Z experiment)."

## Symptoms

expected: The video wallpaper plays smoothly with audio on the maintainer's hybrid-GPU laptop, as the C# MpvPlayer does (UAT test 2 / gap G-02-2b)
actual: Video freezes and stutters, audio drops after a while; persists after sign-out/in, on a single monitor with OBS closed. The C# app plays the same video smoothly.
errors: libmpv 'Audio/Video desynchronisation detected', repeated 'Audio device underrun detected', follower 'drift beyond half a second, seeking' every ~3 s; master renderer at 98 % Intel UHD 3D; playback ~0.28x real time; renderer memory ~630-750 MB
reproduction: UAT test 2 (.planning/phases/02-m1-video-wallpaper-on-the-desktop-windows/02-UAT.md), gap G-02-2b. Release build of develop-rust at 46f92060.
started: Discovered during UAT on 2026-11-22. User confirmed at 19:38Z that setting Windows Graphics preference High performance for target\release\sucrose.exe makes playback stable (RTX 3050, ~24 % 3D + ~14 % decode per renderer). Open question: smooth before 19:02Z while the master was on the virtual display.

## Eliminated

- hypothesis: "The slowdown starts when the audio-playing master renderer moves to the real 144 Hz panel (UAT open question)"
  evidence: "Renderer-0 pid 64352 (spawned 18:53:53 while DISPLAY18 was primary) became Master on DISPLAY1, the real 144 Hz panel, at 18:59:04 and again at 19:02:34 and logged no underrun and only one desync (19:02:24, the instant the virtual display was re-plugged) until 19:05:34. Every renderer spawned after 19:05:34 with DISPLAY1 primary desynced within ~1 s, master or follower. The variable is the primary display at process start (DXGI adapter order), not the master's monitor or the refresh rate."
  timestamp: 2026-11-22T20:33:33.216Z
- hypothesis: "Hardware decoding fell back to software on the slow runs"
  evidence: "'playback started hwdec=d3d11va' in every run, slow and smooth (Renderer-0/1 logs)"
  timestamp: 2026-11-22T20:33:33.216Z
- hypothesis: "A different (heavier) video was playing in the slow runs"
  evidence: "Service.log 'selected theme' is power-dancing (4K60 HEVC) for both the slow runs 19:05-19:37Z and the smooth runs 18:53Z and 19:38Z+"
  timestamp: 2026-11-22T20:33:33.216Z
- hypothesis: "explorer.exe restart / OBS / multi-monitor load causes it"
  evidence: "UAT: persists after sign-out/in and on a single monitor with OBS closed (19:35Z); disappears with only the GpuPreference change (19:38Z)"
  timestamp: 2026-11-22T20:33:33.216Z

## Evidence

- timestamp: 2026-11-22T20:30:22.209Z
  checked: Knowledge base (.planning/debug/knowledge-base.md) and MemPalace
  found: No knowledge base file exists; no prior sessions in .planning/debug/
  implication: No known-pattern candidate; investigate from scratch

- timestamp: 2026-11-22T20:30:22.209Z
  checked: git grep over crates/ apps/ xtask/ for GpuPreference|UserGpuPreferences|NvOptimusEnablement|AmdPowerXpressRequestHighPerformance|DXGI_GPU_PREFERENCE|EnumAdapterByGpuPreference|d3d11-adapter
  found: No match in any Rust crate or app. docs/FEATURES.md:35 'GPU preference (high performance) | ✅ | ❌ | ❌ | Registry UserGpuPreferences' (C# yes, Rust no). crates/sucrose-engine-mpv/src/config.rs embedding_options sets vo=gpu, gpu-context=d3d11 and no d3d11-adapter; ALLOWED_OPTIONS has no adapter option.
  implication: Nothing in the Rust renderer chooses a GPU; libmpv's d3d11 context creates its device on the default DXGI adapter (adapter 0) of the renderer process

- timestamp: 2026-11-22T20:30:22.209Z
  checked: reg.exe query HKCU\Software\Microsoft\DirectX\UserGpuPreferences (read-only)
  found: GpuPreference=2 for every C# Sucrose exe (installed AppData\Local\Sucrose\* and dev src\Sucrose\Package\net10/net11 builds, incl. Sucrose.Live.MpvPlayer.exe) and, now, E:\MyProject\Sucrose\Pro\Sucrose\target\release\sucrose.exe (the entry the user added at ~19:38Z through Windows Settings)
  implication: The C# MpvPlayer always ran on the RTX 3050; sucrose.exe ran on the default adapter until 19:38Z

- timestamp: 2026-11-22T20:30:22.209Z
  checked: Win32_VideoController (read-only)
  found: Intel(R) UHD Graphics PCI VEN_8086 DEV_9A60 (Tiger Lake-H GT1, drives the 144 Hz 1920-wide panel); NVIDIA GeForce RTX 3050 Laptop GPU (no display of its own: CurrentRefreshRate empty); Virtual Display Driver ROOT\DISPLAY\0000 (MttVDD 8.35.11.365, currently active at 1920 x 144 Hz)
  implication: Hybrid MSHybrid laptop: the panel is on the iGPU, the dGPU has no outputs

- timestamp: 2026-11-22T20:30:22.209Z
  checked: Service.2026-11-22.log + Renderer-0/1 logs, renderer spawn time vs primary display
  found: Renderers spawned while the virtual display DISPLAY18 was primary (18:48:55, 18:53:53, 19:02:26) played with no A/V desync or underrun warnings (Renderer-0 pid 64352 ran 18:53:53-19:05:34, became MASTER on the real 144 Hz panel DISPLAY1 at 18:59:04 and again at 19:02:34, and logged only ONE desync at 19:02:24, the moment the virtual display was re-plugged, and no underruns). Every renderer spawned while DISPLAY1 (real panel) was primary (19:05:34, 19:05:45, 19:06:36, 19:07:41, 19:29:22, 19:33:03, 19:35:17, 19:35:42) logged 'Audio/Video desynchronisation detected' 0.7-1.1 s after 'playback started' plus repeated 'Audio device underrun detected'; followers logged 'drift beyond half a second' every 2-5 s. From 19:38:49 (after the user's GpuPreference=2 entry) no desync warning.
  implication: The variable is NOT which monitor the master sits on (the 18:53 renderer was master on the real 144 Hz panel for minutes without trouble) but which display was primary when the renderer PROCESS started, i.e. which DXGI adapter its D3D11 device was created on

- timestamp: 2026-11-22T20:30:22.209Z
  checked: C:\VirtualDisplayDriver\vdd_settings.xml (read-only)
  found: <gpu><friendlyname>default</friendlyname></gpu>
  implication: MttVDD's 'default' render adapter selection is expected to pick the GPU with the most dedicated VRAM (RTX 3050), so DISPLAY18 is rendered by the NVIDIA GPU; to be confirmed by DXGI output enumeration

- timestamp: 2026-11-22T20:33:33.216Z
  checked: Read-only DXGI probe: powershell.exe (no UserGpuPreferences entry, like sucrose.exe before 19:38Z) -> CreateDXGIFactory1 + EnumAdapters1 + EnumOutputs, plus Screen.AllScreens
  found: adapter 0: Intel(R) UHD Graphics (0x8086:0x9A60, 128 MB dedicated) with output \\.\DISPLAY1 [0,0,1920,1080] (primary); adapter 1: NVIDIA GeForce RTX 3050 Laptop GPU (3962 MB) with output \\.\DISPLAY9 [1920,0,3840,1080] = the MttVDD virtual display; adapter 2: RTX 3050 without outputs; adapter 3: Microsoft Basic Render Driver. primary=\\.\DISPLAY1.
  implication: With the real panel primary, a process without a GPU preference gets the Intel UHD as adapter 0, which is what D3D11CreateDevice(NULL adapter) and therefore libmpv's d3d11 context use. The virtual display is rendered by the RTX 3050 (MttVDD friendlyname=default picks it), so while it was primary DXGI's documented order ('first the adapter with the output on which the desktop primary is displayed') put the RTX 3050 first.

- timestamp: 2026-11-22T20:33:33.216Z
  checked: target/release/libmpv-2.dll strings
  found: Contains the 'd3d11-adapter' option and the 'Using Direct3D 11 feature level' message; sucrose never sets d3d11-adapter (config.rs ALLOWED_OPTIONS)
  implication: libmpv uses the default adapter; an explicit adapter choice is available in the pinned build if ever wanted

- timestamp: 2026-11-22T20:33:33.216Z
  checked: Theme files read-only (H:\Sucrose library, mp4 headers parsed with a scratch script)
  found: Selected theme power-dancing (iQE7W012hm4KCD2sKR6qKPjTp) = HEVC hvc1 3840x2160, 1782 frames / 29.68 s = 60.0 fps, 84 MB (~22.7 Mbps), AAC 48 kHz. Earlier theme cyber-samurai-princess = HEVC 3840x2160 30.04 fps. Service.log: power-dancing was the theme for BOTH the slow runs (19:05-19:37Z) and the smooth runs (18:53Z and 19:38Z onward).
  implication: Same video, same build, same options in smooth and slow runs: the differential is only the GPU. The UAT note 'a 1080p-class wallpaper' for 19:38-19:51Z is inaccurate: it is 4K60 HEVC, which explains why a Tiger Lake-H GT1 UHD (16 EU) saturates at 98 % 3D with deband=yes at source resolution.

- timestamp: 2026-11-22T20:33:33.216Z
  checked: docs/MEASUREMENTS.md row 2026-11-22 (02-15 measurement)
  found: C# MpvPlayer: GPU memory 733 MB dedicated / 81 MB shared; Rust renderer: 0 MB dedicated / 564 MB shared (02-15-SUMMARY: 'Dedicated Usage is always 0 on this integrated GPU')
  implication: The 93.7 % vs 16.5 % GPU 3D comparison (G-02-6) was the Rust renderer on the Intel iGPU against the C# MpvPlayer on the RTX 3050; the same root cause

- timestamp: 2026-11-22T20:33:33.216Z
  checked: src/Shared/Sucrose.Shared.Space/Extension/GraphicPreference.cs, src/Shared/Sucrose.Shared.Dependency/Helper/Graphic.cs, Manage/Manager/Engine.cs, every App.xaml.cs
  found: Every C# exe (incl. Sucrose.Live.MpvPlayer App.xaml.cs:127) calls SSDHG.Configure() at startup, which writes HKCU\Software\Microsoft\DirectX\UserGpuPreferences value <own exe path> = 'GpuPreference=<n>;' from Engine.json GraphicPreference (Default=0, PowerSaving=1, HighPerformance=2; default HighPerformance), preserving other key=value pairs and skipping when already equal. Engine.json here has no GraphicPreference key, so the legacy default HighPerformance applies.
  implication: The C# engine always self-registers for the dGPU; the Rust rewrite has no equivalent

- timestamp: 2026-11-22T20:33:33.216Z
  checked: .planning/REQUIREMENTS.md and ROADMAP.md
  found: DESK-12 'Sucrose can request the high-performance GPU (registry UserGpuPreferences)' is mapped to Phase 5 (M4 Product features), Pending; Phase 2 shipped the libmpv renderer without it. apps/sucrose/src/supervisor.rs:292 spawns renderers from std::env::current_exe(), so service and renderers share one exe path (one registry value covers all renderers).
  implication: Planning-order gap: a parity behavior the video engine depends on on hybrid laptops was scheduled three phases after the engine

- timestamp: 2026-11-22T20:33:33.216Z
  checked: .planning/phases/02-.../02-11-SUMMARY.md:177
  found: 'libmpv logged Audio/Video desynchronisation detected warnings for the 4K HEVC theme in the debug build ... Not investigated here'
  implication: The symptom was visible in plan 11 but attributed to the debug build

## Resolution

root_cause: "The GPU preference feature (legacy SSDHG.Configure / GraphicPreference.EnsureHighPerformance, DESK-12, docs/FEATURES.md row 'GPU preference (high performance)') is not ported, and nothing else in the Rust renderer selects a GPU. libmpv's d3d11 context (crates/sucrose-engine-mpv/src/config.rs: vo=gpu, gpu-context=d3d11, no d3d11-adapter) therefore creates its device on DXGI adapter 0 of the renderer process, which on this hybrid laptop is the adapter owning the primary display: the Intel UHD (Tiger Lake-H GT1) whenever the internal panel is primary. That iGPU cannot render the selected 3840x2160 60 fps HEVC theme with the current option set (98 % 3D), so libmpv drops behind audio (A/V desync within 1 s), the audio device underruns, playback crawls at ~0.28x and followers seek every 2-5 s. The C# MpvPlayer never hits this because it writes UserGpuPreferences GpuPreference=2 for its own exe at every start (Engine.json GraphicPreference default HighPerformance). Contributing (AND-gate) conditions: the internal panel being primary (environment) and a 4K60 HEVC theme plus deband=yes at source resolution (data/config, tracked separately as G-02-6). The smooth period before 19:05Z is explained by the same mechanism: those renderers were started while the MttVDD virtual display (rendered by the RTX 3050) was primary, so DXGI listed the RTX 3050 first."
fix: "(diagnose only, not applied)"
verification: "(diagnose only)"
files_changed: []

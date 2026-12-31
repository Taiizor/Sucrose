---
status: diagnosed
trigger: "Investigate issue: renderer-gpu-load-vs-csharp. The Rust renderer's GPU load is measured against the C# MpvPlayer on the same GPU and is not notably higher (gap G-02-6, UAT test 6)"
created: 2026-11-22T20:27:43.729Z
updated: 2026-11-22T20:35:05.454Z
goal: find_root_cause_only
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: Bohrbug (deterministic measurement-method defect: which adapter each process uses is fixed at device creation, and the harness never records it)
known_pattern_candidate: none (.planning/debug/knowledge-base.md does not exist; MemPalace not used)
hypothesis: CONFIRMED - the recorded 93.7 % vs 16.5 % compares two different GPUs (Rust renderer on the Intel UHD, C# MpvPlayer on the RTX 3050), and nothing in the measurement harness detects an adapter mismatch. The mpv option set and mpv version are effectively identical in both apps, so REVIEW IN-10's suspects cannot produce a Rust-vs-C# difference.
test: done (measurement JSON differential on dedicated vs shared GPU memory; UserGpuPreferences read; on-disk C# MpvPlayer.config read; libmpv version strings of all three DLLs; ffprobe of both themes; release-build log timeline across the 19:38Z GPU switch; measure.rs read)
expecting: n/a
next_action: return ROOT CAUSE FOUND to the orchestrator (goal find_root_cause_only); the fix belongs to the same gap-closure plan as G-02-2b (renderer-runs-on-power-saving-gpu) plus a measure.rs change and a controlled re-measure

reasoning_checkpoint:
  hypothesis: "The GPU gap in docs/MEASUREMENTS.md is a cross-adapter artifact: sucrose.exe had no UserGpuPreferences entry (GPU preference DESK-12 not ported), so its libmpv D3D11 device ran on the Intel UHD and saturated it, while Sucrose.Live.MpvPlayer.exe has GpuPreference=2 (set by the legacy app itself) and ran on the RTX 3050; xtask measure folds away the adapter LUID, so the two percentages, which come from different adapters' 3D engines, were printed side by side as if comparable."
  confirming_evidence:
    - "target/measure/csharp.json: Sucrose.Live.MpvPlayer.exe gpu_mem_avg_mb (dedicated) 733 MB, shared 81 MB; target/measure/rust.json: renderer dedicated 0 MB, shared 564 MB. An integrated GPU has no dedicated memory (02-15 SUMMARY says so itself), so the two processes were on different adapters."
    - "HKCU\\Software\\Microsoft\\DirectX\\UserGpuPreferences: GpuPreference=2 for both C# MpvPlayer exes (installed and dev package); the target\\release\\sucrose.exe entry exists only since the user's 19:38Z change."
    - "C# on-disk Cache/MpvPlayer/MpvPlayer.config (no uMpvPlayer.config) has deband=yes, profile=low-latency, vo=gpu, gpu-context=d3d11, hwdec=auto-safe, video-sync=audio, framedrop=decoder, scale-antiring=0, temporal-dither=no, interpolation=no: the same values crates/sucrose-engine-mpv/src/config.rs generates."
    - "The measured C# MpvPlayer loads libmpv v0.42.0-5-g55d3feb45; the Rust renderer loads v0.42.0-38-gbcde6b93c; the builtin [fast]/[high-quality]/[low-latency] profiles are byte-identical text in both."
    - "Same release build, same 4K60 theme: before 19:38:49Z (Intel) desync on nearly every renderer start and follower drift seeks every ~3 s; after 19:38:49Z (RTX, only the GPU preference changed) 0 desync and 0 drift seeks over 7 starts per slot."
  falsification_test: "A controlled run with both apps on the RTX 3050 (verified by GPU Engine counter LUID), the same theme, one monitor, 60 s warm-up + 300 s, shows the Rust renderer's max-engine GPU notably above the C# MpvPlayer's (for example > 1.25x)."
  fix_rationale: "Porting the GPU preference (the G-02-2b fix) makes the Rust renderer use the same adapter as the C# engine; recording and comparing the adapter in xtask measure makes the comparison valid and prevents a repeat. Changing deband/profile in Rust only would not address any Rust-vs-C# cause (C# uses the same options) and would be a visible parity change."
  blind_spots: "No controlled same-GPU, same-video, same-monitor-count measurement exists yet: the only Rust-on-RTX numbers (~18-27 % 3D + ~14 % decode per renderer, 19:38-19:51Z) were taken with two renderers and a heavier video (4K 60 fps, 22.4 Mbps vs the 4K 30 fps, 12.25 Mbps C# run), and their raw samples are not on disk. Per-process counters exclude dwm.exe, so a composition cost difference between the Rust WS_EX_LAYERED child of Progman and the C# WPF window in WorkerW would not show. C# was never measured on the Intel UHD (would need a registry change)."
  candidate_causes:
    - "environment/config: GPU preference not ported; sucrose.exe on the Intel UHD vs C# MpvPlayer.exe on the RTX 3050 (CONFIRMED)"
    - "code: xtask/src/measure.rs discards the adapter LUID and cannot flag a cross-adapter comparison (CONFIRMED, contributing)"
    - "config: deband=yes + profile=low-latency (REVIEW IN-10) (ELIMINATED as a Rust-vs-C# cause: identical in the C# config)"
    - "code/dependency: libmpv version difference (ELIMINATED: C# runs v0.42.0-5, Rust v0.42.0-38, same builtin profiles)"
    - "code: surface composition path (layered child) adds DWM work (UNTESTED, cannot explain a 5.7x per-process gap; check in the controlled re-measure)"
    - "data: different videos between runs (CONFIRMED confounder of the same-GPU UAT numbers, not of the 02-15 row)"
  and_gate: "yes - the false gap needed (a) the two processes on different adapters (GPU preference not ported) AND (b) a harness that does not record or compare the adapter. (a) alone would still have shown up as a 0 vs 733 MB dedicated-memory oddity; (b) alone does no harm when both sides share a GPU."

## Symptoms
<!-- Written during gathering, then IMMUTABLE -->

expected: The Rust renderer's GPU load, measured against the C# MpvPlayer on the same GPU, is not notably higher. Decide whether to fix in Phase 2 (deband=no and the default profile instead of profile=low-latency, REVIEW IN-10) or defer to Phase 4/8. Also check the debug-build A/V desync warnings on a release build.
actual: 02-VERIFICATION.md recorded 93.7 % GPU 3D (Rust) vs 16.5 % (C# MpvPlayer) on the same 4K HEVC video; the C# MpvPlayer exe has UserGpuPreferences GpuPreference=2 (RTX 3050) while sucrose.exe had none (Intel UHD), so that comparison was most likely across different GPUs (G-02-2b). With sucrose.exe forced to the RTX 3050 (19:38Z-19:51Z): ~18-27 % 3D + ~14 % video decode per renderer on a 1080p-class wallpaper, 0 A/V desync warnings, 0 drift seeks on the release build. User decided (UAT test 6, option 1) to handle it in Phase 2.
errors: None reported (measurement/decision item; see 02-VERIFICATION.md and docs/MEASUREMENTS.md)
reproduction: UAT test 6 (.planning/phases/02-m1-video-wallpaper-on-the-desktop-windows/02-UAT.md), gap G-02-6
started: Discovered during UAT on 2026-11-22 (release build of develop-rust at 46f92060)

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: "deband=yes and profile=low-latency (REVIEW IN-10) make the Rust renderer heavier than the C# MpvPlayer"
  evidence: "The C# MpvPlayer applies the same options: src/Shared/Engine/Sucrose.Shared.Engine/Manage/Internal.cs MpvConfig lines 118 (deband=yes) and 125 (profile=low-latency), written by Sucrose.Shared.Engine.MpvPlayer/Helper/Config.cs to %APPDATA%\\Sucrose\\Cache\\MpvPlayer\\MpvPlayer.config and loaded with mpv_load_config_file before Load(); the maintainer's on-disk file (written 20:26Z, no uMpvPlayer.config) contains both. They raise the cost of both apps equally and cannot cause a Rust-vs-C# difference. IN-10 itself notes they were 'carried over from the legacy config'."
  timestamp: 2026-11-22T20:35:05.454Z
- hypothesis: "A newer libmpv in the Rust renderer has more expensive defaults than the C# engine's libmpv"
  evidence: "The git-tracked src/Live/Sucrose.Live.MpvPlayer/Requirements/libmpv-x64.dll is v0.37.0-135, but the C# MpvPlayer that was measured (installed C:\\Users\\...\\AppData\\Local\\Sucrose\\Sucrose.Live.MpvPlayer and the dev package under src/Sucrose/Package, byte-identical, 121,627,648 bytes) is v0.42.0-5-g55d3feb45. Rust bundles v0.42.0-38-gbcde6b93c. The builtin [fast], [high-quality] and [low-latency] profile text is identical in both."
  timestamp: 2026-11-22T20:35:05.454Z
- hypothesis: "The A/V desync warnings are a debug-build artifact"
  evidence: "Every renderer in the UAT logs loaded target\\release\\libmpv-2.dll (release build). The same release build logged 'Audio/Video desynchronisation detected' within ~1 s of nearly every start between 19:05Z and 19:37Z (Intel UHD) and 0 times after 19:38:49Z (RTX 3050), with only the GPU preference changed. libmpv's own hint ('too slow hardware ... Consider trying --profile=fast') matches a saturated GPU, not a build profile."
  timestamp: 2026-11-22T20:35:05.454Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-11-22T20:35:05.454Z
  checked: ".planning/debug/knowledge-base.md"
  found: "Does not exist; no prior resolved session to match."
  implication: "No known-pattern candidate."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "target/measure/csharp.json (started 16:48:54Z) and target/measure/rust.json (16:38:54Z), the raw data behind the docs/MEASUREMENTS.md row"
  found: "Sucrose.Live.MpvPlayer.exe: gpu_avg_pct 16.46, gpu_mem_avg_mb (Dedicated Usage) 733.07, gpu_shared_avg_mb 81.46. Rust renderer: gpu_avg_pct 93.67, dedicated 0.0, shared 563.6. The 02-15 SUMMARY states 'Dedicated Usage is always 0 on this integrated GPU'."
  implication: "The C# engine used a GPU with dedicated VRAM (RTX 3050), the Rust renderer the integrated Intel UHD. The 93.7 vs 16.5 ratio compares utilization percentages of two different adapters' 3D engines."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "reg query HKCU\\Software\\Microsoft\\DirectX\\UserGpuPreferences (read-only)"
  found: "GpuPreference=2 for C:\\Users\\...\\AppData\\Local\\Sucrose\\Sucrose.Live.MpvPlayer\\Sucrose.Live.MpvPlayer.exe and for both dev package paths (net10/net11 x64); E:\\...\\target\\release\\sucrose.exe has GpuPreference=2 only since the user set it at 19:38Z."
  implication: "During the 02-15 measurement only the C# engine had a high-performance preference."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "Legacy GPU preference: src/Shared/Sucrose.Shared.Dependency/Helper/Graphic.cs (Configure), src/Shared/Sucrose.Shared.Space/Extension/GraphicPreference.cs (EnsureHighPerformance), Sucrose.Shared.Dependency/Manage/Manager/Engine.cs:13 (GraphicPreference default HighPerformance); docs/FEATURES.md:35"
  found: "The C# app writes GpuPreference for its engine exes into UserGpuPreferences according to Engine.json GraphicPreference (default HighPerformance). FEATURES.md row 'GPU preference (high performance)' is not ported (Rust column ❌)."
  implication: "Same root as G-02-2b (.planning/debug/renderer-runs-on-power-saving-gpu.md, which also confirmed via DXGI that adapter 0 = Intel UHD while the internal panel is primary)."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "xtask/src/measure.rs (gpu_by_pid, parse_gpu_instance, result JSON and --row)"
  found: "parse_gpu_instance extracts the luid, but the per-pid value is the max over (luid, engtype) keys (lines ~422-439); the luid/adapter is never stored in the JSON, the table or the MEASUREMENTS row, and there is no check that both sides used the same adapter."
  implication: "The harness could not reveal the cross-GPU comparison; the only hint (0 vs 733 MB dedicated) was explained away as an iGPU quirk."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "C# option set actually applied: %APPDATA%\\Sucrose\\Cache\\MpvPlayer\\MpvPlayer.config (read-only; no uMpvPlayer.config exists) vs crates/sucrose-engine-mpv/src/config.rs generated_options/embedding_options"
  found: "Same values for vo=gpu, gpu-context=d3d11, hwdec=auto-safe, profile=low-latency, deband=yes, video-sync=audio, framedrop=decoder, interpolation=no, scale-antiring=0, temporal-dither=no, cache=yes, demuxer-max-bytes=64M, demuxer-seekable-cache=yes, audio-buffer=0.1, audio-channels=stereo, audio-samplerate=48000. C# only: hwdec-codecs=all (HEVC is in mpv's default list, no effect here), fullscreen=yes (no effect with wid), and four keys mpv rejects (v-sync, no-idle, audio-pass-through, unregister; mpv_load_config_file skips bad lines). The Mpv.NET wrapper calls mpv_initialize first, then LoadConfig, then Load, so the profile and VO options are in force when the VO is created."
  implication: "No option difference between the apps can explain a GPU gap."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "libmpv version strings (strings | grep 'mpv v0') and embedded builtin.conf profiles"
  found: "Rust target/release/libmpv-2.dll: mpv v0.42.0-38-gbcde6b93c. Installed and dev-package C# libmpv-x64.dll (identical by cmp): mpv v0.42.0-5-g55d3feb45. Git-tracked src/Live/.../libmpv-x64.dll: v0.37.0-135 (not what runs). [fast], [high-quality], [low-latency] identical between the two 0.42 builds."
  implication: "Same mpv defaults on both sides."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "ffprobe of both themes on H:\\Sucrose; Service.log theme selection"
  found: "PEDoEdUHdEKlmxJFYH2Q1zk7T cyber-samurai-princess: HEVC Main 3840x2160, 30.04 fps, 12.25 Mbps (matches the MEASUREMENTS row, i.e. the 02-15 video). iQE7W012hm4KCD2sKR6qKPjTp power-dancing (selected from 18:53Z, used in the 19:38-19:51Z RTX runs): HEVC Main 3840x2160, 60.03 fps, 22.4 Mbps. The 19:38Z run had two renderers (DISPLAY1 real panel + DISPLAY9 virtual, both 1920x1080)."
  implication: "G-02-6's 'on a 1080p-class wallpaper' is wrong: the same-GPU UAT numbers are for twice the frame rate and ~1.8x the bitrate of the C# measurement, with two renderers. Roughly normalized per rendered frame (18-27 % / 60 fps vs 16.5 % / 30 fps) the Rust renderer is at or below the C# engine, so there is no evidence of a real same-GPU gap; it is not a controlled comparison either."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "Renderer-0/1 logs: 'Audio/Video desynchronisation', 'Audio device underrun', 'drift beyond half a second', 'loaded libmpv path=' across the 19:38:49Z switch"
  found: "All starts load target\\release\\libmpv-2.dll. Intel period 19:05-19:37Z: desync on 10 of 11 Renderer-0 starts, bursts of underruns (x27 at 19:33-19:34), Renderer-1 drift seeks every 2-5 s. RTX period 19:38:49-19:51Z: 7 starts per slot, 0 desync, 0 drift seeks, 1 underrun (19:43:09)."
  implication: "The A/V desync warnings are GPU throughput (Intel UHD saturated by 4K HEVC + deband + default high-quality downscaling), not a debug-build artifact; on the release build with the high-performance GPU they are gone."

- timestamp: 2026-11-22T20:35:05.454Z
  checked: "Surface attach log line (Renderer-0 18:48:55Z)"
  found: "layout=Raised strategy=LayeredChild style=0x56000000 ex_style=0x8080080 (WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW); the C# engine is a WPF window with a WinForms Panel re-parented into WorkerW."
  implication: "The only remaining structural difference is the composition path; its DWM cost lands in dwm.exe, not in the per-process numbers, and cannot explain a 5.7x per-process difference. Worth one look in the controlled re-measure (include dwm.exe)."

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: "The recorded gap (Rust 93.7 % vs C# 16.5 % GPU 3D) compares two different GPUs: the GPU preference (legacy Engine.json GraphicPreference, default HighPerformance, written to UserGpuPreferences by SSDHG.Configure/SSSEGP.EnsureHighPerformance) is not ported, so sucrose.exe's libmpv D3D11 device ran on the Intel UHD while the C# Sucrose.Live.MpvPlayer.exe ran on the RTX 3050 (733 MB dedicated vs 0 MB dedicated in target/measure/*.json); AND xtask/src/measure.rs discards each GPU counter's adapter LUID, so the cross-adapter comparison was recorded in docs/MEASUREMENTS.md without any warning. The mpv option sets (including deband=yes and profile=low-latency) and the mpv version (0.42.0-5 vs 0.42.0-38) are effectively identical in both apps, so REVIEW IN-10's suspects cannot explain a Rust-vs-C# difference; no same-GPU, same-video measurement exists yet, and the rough same-GPU data shows no gap per rendered frame. The A/V desync warnings appear on the release build too and only on the saturated Intel GPU."
fix: ""
verification: ""
files_changed: []

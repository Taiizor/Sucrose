---
status: resolved
trigger: "The first CEF start on a fresh web profile shows 5-12 s of black before the page loads (UAT test 6: engine started +1.3 s, page loaded +8.9 s; later starts about 0.5 s; see deferred-items.md)"
created: 2026-12-02T01:41:16.935Z
updated: 2026-12-02T02:33:02.234Z
goal: find_root_cause_only
symptoms_prefilled: true
---

## Current Focus

hypothesis: "CONFIRMED (diagnose-only): the black lasts until Chromium's first paint, which waits for the CEF processes to get past the antivirus (Kaspersky avp.exe) work triggered by the CEF start; on a cold CEF file set that work takes ~7 s of one full core, on warm files ~1 s and only on the NVIDIA dGPU; with a fresh profile the page's own request chain is held by the same wait, so 'page loaded' is late too"
bug_class: "Bohrbug once the trigger is known (new copy of the CEF files + fresh profile reproduces it on demand: C2 7.5 s, C5 2.9 s page load / 7.5 s first paint, K3 8.3 s)"
reasoning_checkpoint:
  hypothesis: "Sucrose shows black until first paint; first paint needs the GPU process's ANGLE/D3D11 init and the page commit; both wait while the AV processes the CEF start (cold verdicts: ~7 s; warm dGPU: ~1 s); a fresh profile adds the page request chain (cookie/DOM-storage DB creation) to what waits"
  confirming_evidence:
    - "C5: avp.exe at ~1 core for 7.3 s while all sucrose.exe processes were idle; sucrose resumed the instant avp went idle, at the GPU-ready/first-paint moment"
    - "K3/C3 traces: GPU eglInitialize, renderer RenderThreadImpl::Init, browser UI and pool tasks, network cookie load and storage DB open all held without traced work and released in groups within ms; two-monitor logs show both renderers released together"
    - "G/W runs: iGPU first paint 0.22-0.31 s vs dGPU 1.47-1.55 s on warm files; W6 shows ~1 s of avp work during the dGPU wait, W7 none"
    - "Matrix: fresh profile alone +0.1 s; GPU caches, component folders, Local State, First Run, WPAD/proxy all eliminated"
  falsification_test: "A cold-copy + fresh-profile run with Kaspersky's protection paused (or the folder excluded) still shows a multi-second stall -> the AV is not the gate"
  fix_rationale: "n/a (diagnose-only); options listed in the report"
  blind_spots: "Which files the AV scans is inferred (7.3 s x ~40 MB/s ~ libcef.dll 294 MB; warm dGPU part probably the NVIDIA driver DLLs), not observed; why the verdicts age (v0 after 84 min, UAT) is not measured (AV database update or cache lifetime); no run with the AV paused; Windows Defender machines and the legacy C# app were not measured"
  candidate_causes:
    - "environment: active AV (Kaspersky) scanning during CEF process start (confirmed by CPU sampling)"
    - "config: GpuPreference=2 for sucrose.exe puts the CEF GPU process on the NVIDIA dGPU (adds ~1.2 s warm)"
    - "data/state: fresh CEF profile makes the page request chain create databases that wait too"
    - "code: the CEF start shows an opaque black window until first paint (no picture kept)"
  and_gate: "yes: black length = AV work on the CEF start (cold verdicts ~7 s) AND first paint needing the GPU init on the dGPU; 'page loaded' late only when additionally the profile is fresh (H1 cold+populated: page +0.36 s, first paint +6.4 s; K4/A warm+fresh: fast)"
next_action: "none: resolved by maintainer verdict F (accept and document, no code change, 2026-12-02); session archived to .planning/debug/resolved/"
decision: "maintainer verdict F, 2026-12-02 (asked by the orchestrator at about 02:30Z): accept and document; no code change; a note in deferred-items.md and docs/FEATURES.md and an antivirus exclusion hint for the user docs; not chosen: A keep the previous picture until first paint (recommended), B hide the CEF window until first paint, C, D, E, and the verification run with the AV paused"

## Symptoms

expected: A Web theme started on CEF shows its page within about a second of the Use, as later starts on the same profile do (0.2 to 0.7 s from the Use to `page loaded`), also on the first start with a fresh (empty) CEF profile folder.
actual: The first CEF start on a fresh web profile shows black for several seconds before the page appears. /gsd-verify-work 4 UAT test 6 (2026-12-02, scratch data dir target/uat-04, theme "Sucrose fixture: all controls", folder all-controls, DISPLAY1 1920x1080): Use at 00:15:12.34Z, `engine started engine="Cef"` at 00:15:13.62Z (+1.3 s), `page loaded url="https://sucrose.wallpaper.engine/index.html" status=200` at 00:15:21.27Z (+8.9 s, 7.65 s after engine started). The next two CEF starts in the same run loaded the page in about 0.5 s. The maintainer saw it: "siyah ekranda kaldı epey bir sanki ilk denememde" (translation: "it stayed on a black screen for quite a while, on my first try I think").
errors: None. Renderer-0 log has no WARN/ERROR between engine started and page loaded; CefRenderer-0.log holds only Chromium's "Desktop Identity Consistency cannot be enabled" WARNING.
timeline: Seen on first starts in earlier scratch runs too: 12.4 s in target/cef-heavy-probe/e2a-nohide-logs (2026-11-30), 8.1 s in target/round-b-logs (2026-11-27); 0.2 to 0.7 s on later starts. Not known to have ever been fast on a first start. Recorded as open in .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md (UAT test 6 entry, "status: open (for /gsd-debug)").
reproduction: Release Service on a scratch SUCROSE_DATA_DIR whose Web/Cef profile folder does not exist yet; Use a Web theme on CEF (Engine setting CefSharpLive); read Renderer-0 `engine started` and `page loaded` times. A second start on the same (now populated) profile is fast.

## Evidence

- timestamp: 2026-12-02T01:41:16.935Z
  checked: target/uat-04/Log/Renderer-0.2026-12-02.log lines 216-230 and Service.2026-12-02.log lines 195-211 (UAT test 6 run)
  found: "00:15:12.546 assignment received; 00:15:12.555 web profile kind=Persistent path=...target\\uat-04\\Web\\Cef; 00:15:12.676 chromium switches logged (user_data_dir=true); 00:15:13.622 engine started; 00:15:13.625 page muted; 00:15:21.273 page loaded url=https://sucrose.wallpaper.engine/index.html status=200. Service: properties opened folder=all-controls at 00:15:12.958; nothing else until 00:15:21.274."
  implication: "Almost all of the delay (7.65 s) lies between engine started and page loaded, inside CEF / the page load, not in the service, the renderer spawn or the surface attach."
- timestamp: 2026-12-02T01:41:16.935Z
  checked: target/uat-04/Web/Cef listing
  found: "Profile folder created at 03:15 local (00:15Z) with 'First Run', 'Local State', Default/, GrShaderCache/, ShaderCache/, GPUPersistentCache/ and many component folders (CertificateRevocation, Safe Browsing, Subresource Filter, OptimizationHints, PKIMetadata, WidevineCdm, ...) all stamped 03:15."
  implication: "Chromium ran its first-run path on this profile (component installs, empty GPU caches). Candidate, not yet proven: a fresh profile and the first CEF process of the session coincide in this run."

- timestamp: 2026-12-02T01:45:00.281Z
  checked: "Desktop run v0 (release sucrose.exe 04:26 build, --no-portal, SUCROSE_DATA_DIR=target/cef-first-start/v0, theme all-controls on CEF, DISPLAY1), first CEF process of this session, Web/Cef missing; then a second run on the same, now populated, folder"
  found: "Fresh profile: switches->engine started 962 ms, engine started->page loaded 7378 ms (assignment->page loaded 8487 ms). Same folder populated, 8 s later: switches->engine started 223 ms, engine started->page loaded 73 ms (assignment->page loaded 316 ms). Service logged wallpaper placed theme=all-controls both times; no sucrose.exe left after taskkill."
  implication: "Reproduced on demand by the harness. The delay follows the profile state, not the binary (same process image, warm after run 1)."

- timestamp: 2026-12-02T01:48:58.058Z
  checked: "Matrix, 14 desktop runs right after v0 (warm binaries), 2 rounds interleaved, timing from Renderer-0 log: A fresh (no Web/Cef), B populated copy, C populated minus GrShaderCache/ShaderCache/GPUPersistentCache, D minus Default/, E minus Local State, F minus First Run, G minus every component/first-run folder (keep Default, Local State, First Run, GPU caches)"
  found: "engine started->page loaded ms: A 151/148, B 56/52, C 80/53, D 153/158, E 60/57, F 86/56, G 58/57. switches->engine started 176-247 ms in all. Fresh-profile runs about 100 ms slower than populated, all explained by Default/ (D matches A)."
  implication: "A fresh (empty) profile folder costs about 0.1 s, not 7 s: candidates (a) fresh profile, (d) empty GPU shader caches and (e) Chromium first-run/component work are ruled out as the source of the seconds-long delay. The 7.4 s in v0 belonged to the first CEF start of the session (about 1 h 24 min after the last CEF process, UAT 03:20 local), so it is machine-wide/time-dependent: (b) cold file cache or Defender, (c) a system-wide network cache, or GPU/driver state."

- timestamp: 2026-12-02T01:56:48.724Z
  checked: "X1/X2: fresh copy of every CEF/Sucrose binary in target/cef-first-start/bin-c1 (new files for the AV and the image loader; cp took 25 s for ~390 MB, so the AV probably scanned on write), populated profile, instrumented with SUCROSE_LOG=debug, CEF log-severity=verbose, log-net-log, trace-startup"
  found: "engine started->page loaded 77 ms (X1) and 81 ms (X2). SUCROSE_LOG=debug adds a DXGI adapter query (render.rs 'video GPU adapter') of about 1.5 s before CEF starts, in both runs. The netlog shows the network service starts proxy auto-detection at once (PROXY_CONFIG_CHANGED auto_detect=true from_system=true): WPAD DHCP fails in 1-16 ms (-348), then a system-resolver lookup of 'wpad:80' fails in 3-5 ms (os_error 11001); a preconnect to https://sucrose.wallpaper.engine/index.html waits for it (PROXY_RESOLUTION_SERVICE_WAITING_FOR_INIT_PAC 40.411->40.429). CEF's cookie load for wallpaper.engine 40.411->40.428; the scheme handler served /index.html at 40.444."
  implication: "A new binary file (AV first scan on load, cold image section) does not reproduce the delay (confounded by a possible scan-on-write). The trace file is Perfetto proto (needs --trace-startup-format=json). Proxy auto-detection (WPAD) runs at every CEF start and is a system-dependent step whose duration may vary."
- timestamp: 2026-12-02T01:56:48.724Z
  checked: "From PowerShell (.NET Dns.GetHostAddresses -> getaddrinfo): an uncached single-label name and 'wpad'; registry Dnscache\\Parameters; adapter config"
  found: "unique single-label name 1291 ms then 842 ms again (no negative caching), 'wpad' 2696 ms (5 min after Chromium resolved it in 3-5 ms). No MaxNegativeCacheTtl override. Wi-Fi adapter DNS 192.168.1.1, NetBIOS option 0 (from DHCP)."
  implication: "On this machine a system lookup of a single-label name such as 'wpad' can take 1-3 s or more (LLMNR/NetBIOS fallbacks), so WPAD duration is a credible variable cost; whether the page load waits for it is not shown yet."
- timestamp: 2026-12-02T01:56:48.724Z
  checked: "Mining 599 past CEF starts in every Renderer-*.log under target/ (engine started->page loaded vs minutes since the previous CEF start)"
  found: "49 starts over 2.5 s; slow ones occur after long gaps (415 min 8.1 s, 873 min 9.1 s, 250 min 11.6 s, 44 min 12.4 s, 160 min 7.65 s) and also after short gaps (0.2-5 min: 5.3, 5.3, 12.2, 5.4 s). On two-monitor runs both renderers (separate CEF browser processes and profiles) finished their page loads within 1-9 ms of each other after 5-12 s (02:53:54 12388/12337 ms, 03:09:38 12208/12201, 03:03:01 5390/5389, 04:29:43 5655/5653, 16:39:09 9134/9137)."
  implication: "The gate is shared machine-wide and releases both browser processes at the same instant (a common OS resource: a system call both wait on, such as a name lookup or a scan), not per-process CPU work; idle time alone does not predict it."

- timestamp: 2026-12-02T02:01:05.394Z
  checked: "H1: release sucrose.exe (hard link) with every CEF file hard-linked from the never-executed CEF dist in target/engines/cef/156.0.31/cef_windows_x86_64 (same bytes, last read 2026-11-26: cold file cache and cold AV verdict for those files), populated profile, instrumented; H2: same folder again 40 s later"
  found: "H1 assignment->switches 135 ms, switches->engine started 871 ms, engine started->page loaded 356 ms (total 1362 ms). H2 18 / 196 / 71 ms (285 ms). v0 (first start of the session, release files last used 84 min earlier) had 147 / 962 / 7378 ms."
  implication: "Cold CEF files cost about 1.1 s, almost all before engine started, and they reproduce v0's pre-start numbers (135/871 vs 147/962). They do not produce the 7 s between engine started and page loaded: the 7 s comes from a different, machine-wide state that was warm during H1. (b) explains about 1 s of the first start, not the long black."

- timestamp: 2026-12-02T02:02:23.129Z
  checked: "JSON startup trace (trace-startup-format=json) of H1 (cold CEF files) and H2 (warm), timeline of CEF processes; t=0 is the first trace event of the browser process"
  found: "H1: page OnDidFinishLoad at 1389 ms, but the GPU process's gpu::GpuInit::InitializeAndStartSandbox ran 644->6221 ms (+5577 ms), almost all in ANGLE's eglInitializeFn display (+5482 ms, D3D11 device creation), and firstContentfulPaint/firstPaint came at 6401 ms, right after the GPU was ready. H2: page loaded at 310 ms, eglInitialize +1343 ms, firstContentfulPaint at 1663 ms."
  implication: "Sucrose's 'page loaded' line is not when the picture appears: the first paint waits for the GPU process to initialise, and that initialisation (ANGLE eglInitialize -> D3D11 on the NVIDIA dGPU, sucrose.exe has GpuPreference=2) varies from 1.3 s to 5.5 s here. The black lasts until first paint, so the GPU init is a measured contributor even on runs where 'page loaded' is fast."

- timestamp: 2026-12-02T02:05:40.000Z
  checked: "G runs (JSON startup trace, times from NavigationRequest::BeginNavigation, which is about engine started): bin-hl1 (CEF dist files, warm since H1/H2), populated profile; Engine.GraphicPreference HighPerformance (UserGpuPreferences GpuPreference=2, NVIDIA RTX 3050 Laptop) vs PowerSaving (GpuPreference=1, Intel UHD)"
  found: "G0 HighPerformance (3 min after the last CEF run): GpuInit 1412 ms, eglInitialize 1361 ms, first contentful paint at 1469 ms. G1/G1b PowerSaving right after: eglInitialize 152/160 ms, first contentful paint at 315/221 ms. Page loaded 78-92 ms after engine started in all three. H1 (cold files, 2.3 min idle) had eglInitialize 5482 ms with the same HighPerformance setting."
  implication: "The black after a CEF start lasts until ANGLE has created its D3D11 device in the GPU process. On the NVIDIA dGPU that costs about 1.2-1.4 s even when the files are warm, and 5.5 s with cold CEF files; on the Intel iGPU 150 ms. Cold files lengthen the GPU init, not only the browser start."

- timestamp: 2026-12-02T02:09:24.176Z
  checked: "K: bin-hl2 = warm release files, but d3dcompiler_47.dll, dxcompiler.dll, vk_swiftshader.dll, vulkan-1.dll hard-linked from target/debug (last executed about 45 min earlier), HighPerformance (GpuPreference=2 for that path), JSON trace; K2: same folder 2.3 min later (similar dGPU idle gap)"
  found: "K: eglInitialize 3144 ms, GPU ready 3160 ms and first contentful paint 3365 ms after BeginNavigation; page loaded 70 ms after engine started. K2 (now warm): eglInitialize 1511 ms, FCP 1694 ms; page loaded 80 ms."
  implication: "Cold GPU-side DLLs alone add about 1.6 s to the dGPU init (37 MB of DLLs: far more than an NVMe read of that size takes, so likely an on-load scan or image-load cost rather than plain disk reads). The warm dGPU init stays about 1.3-1.5 s."

- timestamp: 2026-12-02T02:14:34.446Z
  checked: "K3: bin-hl3 = target/debug CEF files (libcef.dll last executed about 45 min earlier; GPU-side DLLs warm since K) + release sucrose.exe hard link, NO Web/Cef folder, HighPerformance, CEF verbose log + JSON trace; K4: same, fresh profile again, 36 s later"
  found: "K3 reproduced the UAT symptom: assignment->switches 123 ms, switches->engine started 948 ms, engine started->page loaded 8338 ms; scheme handler got /index.html at +8.27 s after engine started. Trace (ms after BeginNavigation, which is engine started -15 ms): GPU eglInitialize -461 -> +8278 (+8738); renderer RenderThreadImpl::Init +47 -> +8266 (+8219, no traced work inside); browser thread-pool task (SequenceBound Construct) -551 -> +8292; network service IO-thread task sqlite_persistent_cookie_store FinishedLoadingCookies +166 -> +5560 (+5395) together with two browser cpu_probe_win (PDH) tasks +5035 -> +5541; browser UI thread (Sucrose's pump thread) inside a CEF task posted from browser_main_loop.cc CreateThreads:1011 +5035 -> +8250 (+3215, no traced work inside); then OnResponseStarted +8307, CommitLoad +8310, OnDidFinishLoad +8365, firstContentfulPaint +8496. The CEF verbose log shows the browser UI thread silent from 05:09:36.277 to 05:09:44.168 while the network service kept logging. K4 (warm, fresh profile): page loaded 212 ms, eglInitialize 1206 ms, FCP 1329 ms."
  implication: "The 7-8 s is one shared stall, not a chain of CEF steps: the GPU process, the renderer process and two browser threads were blocked in untraced OS-level code and released within 40 ms of each other (+8.25..+8.29 s), a second group (cookie load, PDH) at +5.54..+5.56 s. The page request reaches Sucrose's scheme handler only after the stall. This matches the two-monitor logs where both renderers finished within ms. Fresh profile alone (K4, A) or cold files alone with a populated profile (H1) do not stall the page load; both together (K3, v0, UAT) do (AND-gate), while the first paint waits for the GPU init in every case."

- timestamp: 2026-12-02T02:17:19.161Z
  checked: "C2/C3: fresh cp copies of the release CEF files (bin-c2, bin-c3, 30 s for both copies), fresh profiles; C2 HighPerformance, C3 PowerSaving (Intel iGPU), JSON trace (C2's trace was not written before the stop)"
  found: "C2: engine started->page loaded 7493 ms (reproduced on demand). C3 (iGPU): GpuInit 174 ms (eglInitialize 132 ms), yet page loaded 2451 ms after engine started and first contentful paint at +5347 ms after BeginNavigation. C3 trace: network-service IO task FinishedLoadingCookies +171 -> +2449 and storage-service DOM storage database Open +128 -> +2445 released together; the navigation's OnResponseStarted followed at +2451; the GPU process's Startup.GPU...ToGpuInitialized ended at +5241 together with a browser thread-pool SequenceBound Construct task (-136 -> +5246); first paint +5347."
  implication: "A new copy of the CEF files plus a fresh profile reproduces the stall on demand. The iGPU removes the D3D11 device cost but not the stall: the stalled operations are file/database creations in the fresh profile (cookie store, DOM storage, GPU disk caches) released in groups at the same instant, which points at a serialized machine-wide file gate (on-access AV scanning of the cold CEF binaries delaying other file operations, Kaspersky is the active AV) rather than GPU or CPU work. Not yet proven which OS component holds the gate."

- timestamp: 2026-12-02T02:18:32.958Z
  checked: "Probe without Sucrose (pwsh, target/cef-first-start/probe/av-probe.ps1): a thread creates a 4 KB file with FlushFileBuffers every 50 ms for 16 s while the main thread maps a never-loaded copy of libcef.dll (LoadLibraryExW DONT_RESOLVE_DLL_REFERENCES) at 3 s; control with the warm release libcef.dll"
  found: "Cold map 147 ms, warm map 79 ms; 257/258 file operations, slowest 19 ms (cold) and 13 ms (warm); no stall."
  implication: "Merely mapping an unverified 294 MB DLL neither blocks for seconds nor stalls other processes' file creation; whatever gates the CEF processes needs more than an image mapping (execution of the cold code, or the CEF process tree's own file operations)."

- timestamp: 2026-12-02T02:20:01.814Z
  checked: "C4: fresh cp copy of the release CEF files (bin-c4), fresh profile, HighPerformance, JSON trace, while a separate pwsh probe (target/cef-first-start/probe/fileops-probe.ps1) created a 4 KB file with FlushFileBuffers every ~60 ms on the same drive for 30 s"
  found: "C4: engine started->page loaded 2339 ms, eglInitialize 6166 ms, first contentful paint +6412 ms after BeginNavigation. The probe did 454 file creations during the run; the slowest took 29 ms, none stalled during the CEF stall."
  implication: "The stall is not a machine-wide disk or AV-queue stall that blocks every process: an unrelated process kept creating and flushing files at full speed. It is tied to the CEF process tree / the cold CEF binaries it runs (all CEF processes of a start, and both renderers of a two-monitor start, use the same libcef.dll). The size of the stall varies run to run with the same recipe (C2 7.5 s, C4 2.3 s page load / 6.4 s first paint)."

- timestamp: 2026-12-02T02:22:57.104Z
  checked: "C5/W5 with a CPU sampler (WMI Win32_PerfRawData_PerfProc_Process every ~230 ms, target/cef-first-start/probe/cpu-sampler.ps1): CPU of Kaspersky's avp.exe processes vs all sucrose.exe processes. C5 = fresh cp copy bin-c5 (made 8 s before; avp ran ~1 core during the copy and went idle at 02:21:29.7), fresh profile, HighPerformance; W5 = same files again, fresh profile"
  found: "C5: engine started 02:21:32.000, page loaded 34.871 (+2871 ms), eglInitialize 7335 ms, first contentful paint +7526 ms. From 02:21:32.1 to 39.2 avp.exe used 0.94-1.73 cores continuously while the 7 sucrose.exe processes together used 0-0.46 cores (waiting, not working); at 39.465 avp dropped to 0.13 and sucrose.exe rose to 0.98 cores, the moment the GPU init and first paint completed. W5: page loaded +207 ms, eglInitialize 1316 ms, FCP +1459 ms; avp busy about 1 core only from 02:22:02.9 to 03.9, sucrose resumed at 04.1."
  implication: "The stall is the active antivirus (Kaspersky avp.exe) scanning while the CEF processes wait: about 7.3 s of one full core on a cold CEF file set (consistent with scanning the 294 MB libcef.dll at ~40 MB/s), about 1 s on a warm set. The CEF processes are idle during the stall and resume the instant the AV goes idle. The AV had already scanned the copy on write, so it scans again when Sucrose's processes execute the files; the cache of its verdicts is what makes the 'first start' (after a build, an update, or some time) slow and the next starts fast."

- timestamp: 2026-12-02T02:24:26.186Z
  checked: "W6/W7 with the CPU sampler: warm bin-c5 files, populated profile; W6 HighPerformance (NVIDIA dGPU), W7 PowerSaving (Intel iGPU)"
  found: "W6: page loaded +88 ms, eglInitialize 1423 ms, FCP +1546 ms; avp.exe at ~1.0-1.16 cores from 02:23:06.1 to 06.8 while sucrose.exe was idle, sucrose resumed at 07.03 when the GPU init ended. W7: page loaded +101 ms, eglInitialize 171 ms, FCP +238 ms; avp only 0.66/0.31 cores for about 0.5 s at the process start, then idle."
  implication: "Even on warm files, about 1 s of the black on the NVIDIA dGPU is the antivirus working while the GPU process waits in its D3D11 initialisation (likely the NVIDIA user-mode driver DLLs loaded into the GPU process); on the Intel iGPU that wait does not occur and the first paint comes about 0.24 s after the navigation starts."

## Eliminated

- hypothesis: "(a) a fresh (empty) CEF profile folder, (d) empty GPU shader caches, (e) Chromium first-run work (First Run, Local State, component folders, variations) cause the seconds-long first-start delay"
  evidence: "With warm binaries, a run on no Web/Cef folder at all took 151 and 148 ms from engine started to page loaded; populated 56/52 ms; GPU caches removed 80/53 ms; component folders removed 58/57 ms; Local State removed 60/57; First Run removed 86/56. Only Default/ missing adds about 0.1 s. None is anywhere near the 7.4 s of the first run of the session (v0) on the same machine minutes earlier."
  timestamp: 2026-12-02T01:48:58.446Z

- hypothesis: "(c) the page load waits for the network service's proxy auto-detection (WPAD DHCP + system lookup of 'wpad'), which can take seconds"
  evidence: "P1: CEF switch proxy-pac-url=http://10.255.255.1/wpad.dat (unreachable): the net log shows the PAC fetch still in TCP_CONNECT_ATTEMPT and a preconnect still in PROXY_RESOLUTION_SERVICE_WAITING_FOR_INIT_PAC while the page loaded 100 ms after engine started (P2 no-proxy-server: 51 ms). The scheme-handled navigation does not wait for proxy resolution."
  timestamp: 2026-12-02T01:57:32.465Z

- hypothesis: "Raw cold page-in of the CEF image or a machine-wide disk/AV-queue stall blocks every process"
  evidence: "Touching every page of a never-loaded 290 MB libcef.dll copy mapped as an image took 201 ms (warm 89 ms); mapping it took 147-206 ms; an unrelated pwsh process created and flushed 454 files at <=29 ms each during the C4 stall. Plain I/O cannot explain seconds, and the stall does not reach processes outside the CEF tree."
  timestamp: 2026-12-02T02:25:37.065Z
- hypothesis: "The GPU/driver (dGPU power state) is the shared gate that holds the page load"
  evidence: "C3 on the Intel iGPU: GPU ready 83 ms after the navigation started, yet the page loaded 2451 ms after engine started and first paint came at +5347 ms; the held tasks were profile database creations. The dGPU only adds its own wait (W6 vs W7: 1546 vs 238 ms to first paint)."
  timestamp: 2026-12-02T02:25:37.065Z

## Resolution

root_cause: "Contributing causes (AND-gate): (1) environment: the active antivirus (Kaspersky avp.exe) works for about one full core while the CEF processes of a start wait - about 7 s when its verdicts for the CEF files are not cached (a new build or copy, or the first start after they aged: 84 min in v0, the UAT run), about 1 s on warm files and only when the GPU process runs on the NVIDIA dGPU; (2) config/code: Sucrose shows an opaque black CEF window until Chromium's first paint, which needs the GPU process's ANGLE eglInitialize (D3D11 device), and sucrose.exe has GpuPreference=2 so that device is the NVIDIA dGPU (first paint 1.47-1.55 s warm vs 0.22-0.31 s on the Intel iGPU); (3) data/state: on a fresh CEF profile the page's own request chain (CEF loads cookies from a new cookie database before Sucrose's scheme handler is asked; DOM storage database creation) waits for the same AV work, so 'page loaded' itself is late (K3 +8.3 s, C2 +7.5 s); on a populated profile only the first paint waits (H1: page +0.36 s, first paint +6.4 s). Not the profile contents, GPU shader caches, Chromium first-run work or WPAD."
fix: "none in code (maintainer verdict F, accepted 2026-12-02)"
verification: "diagnose-only: measured on the maintainer's machine, see Evidence (v0, the A-G matrix, H1/H2, K/K3/K4, C2-C5, W5-W7 with the CPU sampler); no AV-paused run, so the falsification test stays open"
files_changed: [docs/FEATURES.md, .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md, .planning/debug/knowledge-base.md]
oracle_type: "n/a (no code change, no regression test)"

## Prevention

five_whys:
  - branch: "environment"
    chain: "why black for seconds? every CEF process of the start waited idle while avp.exe worked at about one full core -> why only the first start? the AV caches its verdicts for the CEF files; a new build or copy, or aged verdicts (84 min in v0), make it work again (about 7 s, consistent with the 294 MB libcef.dll) -> why about 1 s more even warm? only on the NVIDIA dGPU: the GPU process creates its D3D11 device there under the same AV work (driver DLLs inferred, W6 vs W7)"
  - branch: "code / observability"
    chain: "why is the wait visible as black? Sucrose shows the opaque CEF window until Chromium's first paint and keeps no previous picture -> why was it read as a fresh-profile cost? the logs end at 'page loaded', which is late only when the profile is fresh too, and the UAT run combined a fresh profile with cold AV verdicts"
why_not_caught: "not a regression and no gate measures the time to first paint; automated runs reuse warm files; scratch logs showed long first starts since 2026-11-27 (8.1 s, 12.4 s) but only the UAT eye check flagged them"
recurrence_guard: "docs/FEATURES.md Web (local HTML) row records the accepted cost and the antivirus exclusion hint; deferred-items.md item accepted with options A/B kept open; KB entry cef-first-start-black-delay (pattern: sample the AV process CPU against the CEF processes before suspecting the profile, caches or WPAD; 'page loaded' is not first paint)"

## Orchestrator Notes

- Maintainer request (2026-12-02, verbatim with translation): "Önce gecikmenin nereden geldiğini bulsun, düzeltme yönüne sonra birlikte karar verelim." (translation: "First find where the delay comes from; we will decide the fix direction together afterwards.") This session is diagnose-only (goal: find_root_cause_only): return a Root Cause Report with fix options and do not apply a fix. One direction the maintainer already named in deferred-items.md: keep the previous picture until the page's first paint. List it among the options with its cost; do not pick one.
- Prove where the time goes by measurement, not by code reading (memory: engine claims need a real run). Say plainly in the report what was run and what was only read. Separate at least these candidates, since the UAT run confounds them: (a) fresh (empty) CEF profile folder vs (b) first CEF process of the session or after a build/boot (cold file cache, Defender scan of libcef.dll and the other CEF binaries) vs (c) first network/scheme request of a process (the fake host sucrose.wallpaper.engine, proxy auto-detection/WPAD, DNS) vs (d) empty GPU shader caches (GrShaderCache, ShaderCache, GPUPersistentCache) vs (e) Chromium first-run work (component installs, Local State, variations) vs anything else the evidence shows. A small matrix (fresh profile with warm binaries; populated profile; populated profile with only the GPU caches removed; and so on, two or three runs each) settles most of it. Also place the 7.65 s between CEF callbacks (browser created, load start, the scheme handler's request for index.html, load end/first paint) where possible.
- Instrumentation: prefer what needs no code change: Chromium's own log and trace (for example --enable-logging --v=1, --log-file, --trace-startup / --trace-startup-file / --trace-startup-duration, --log-net-log), passed through an existing settings path if the engine has one (check how the logged "chromium switches" list is built; the legacy settings may carry CEF arguments), or a separate probe under target/ (gitignored). If a temporary edit of a tracked file is unavoidable for a timing line, keep it minimal, revert it before you return (git status must show no product file changed), rebuild the release binaries from the clean tree, and list the edit in the report.
- Desktop runs are allowed for this diagnosis, short ones: release build only; SUCROSE_DATA_DIR set to a scratch folder under target/ (for example target/cef-first-start/<case>; from WSL also WSLENV=SUCROSE_DATA_DIR), never the maintainer's real %APPDATA%\Sucrose; the library for target/uat-04 is target/uat-04-lib (reuse its settings as a template, copy, do not edit target/uat-04 in place). Scratch settings gotcha: when the settings are PerDisplay, set Library.Selected and Engine.DisplayAssignments[].Theme together and check the Service log's "wallpaper placed" and the Renderer's engine started engine="Cef" lines before trusting a run. Never synthesize mouse or keyboard input, never capture the screen or desktop, never minimize/move/focus other windows; close (taskkill.exe) everything you started; Windows locks running executables, so stop the apps before any rebuild. Before an unattended run, check that the screen saver is off (HKCU\Control Panel\Desktop SCRNSAVE.EXE empty), because the ScreenSaver rule pauses wallpapers.
- Related knowledge-base entries to read first: webview2-browser-exit-slow (a never-used WebView2 profile folder made the browser exit about 6.3 s late, Edge SmartScreen), cef-web-themes-stuck-loading (GPU process crash, switches), cef-heavy-resume-stays-black, web-loading-white-border, cef-start-steals-focus.
- The session manager in this setup has no AskUserQuestion: return decision and human-verify checkpoints to the orchestrator as CHECKPOINT REACHED. The orchestrator asks the maintainer (in Turkish) and resumes the manager.
- Files: this session file is LF; keep it LF. .planning/debug/ is matched by the .gitignore rule [Dd]ebug/, so commit the session file with git add -f (gsd-tools commit returns staging_failed). Do not edit deferred-items.md, FEATURES.md or other docs in this diagnose-only session; the orchestrator records the outcome after the maintainer's decision.

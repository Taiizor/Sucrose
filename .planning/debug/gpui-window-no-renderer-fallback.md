---
status: diagnosed
trigger: "gpui-window-no-renderer-fallback: When the hardware DirectX renderer cannot be created on one adapter, the Portal, the compact Update window and the setup window still open (next adapter, finally Windows' software rasterizer WARP), as the legacy WPF windows fell back to software rendering; the log names the inner cause, not only 'Creating DirectX renderer'."
created: 2026-12-15T20:33:01.888Z
updated: 2026-12-15T20:39:45.887Z
goal: find_root_cause_only
gap: G-05-11b (05-UAT.md test 11)
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

hypothesis: CONFIRMED (structural part) / OPEN (exact failing step). GPUI picks one adapter per process at startup by D3D11CreateDevice alone and never retries another adapter or WARP when the per-window renderer cannot be built on it; in the Sandbox the Intel adapter (index 0) refuses the device with E_OUTOFMEMORY, so the NVIDIA adapter is chosen, the renderer fails on it every time, and the window is not created; Sucrose then logs only the outermost anyhow context.
bug_class: Bohrbug for the code path (deterministic: 12 of 12 starts on the NVIDIA adapter failed, 17 of 17 starts on the Intel adapter drew), triggered by an environment condition (Intel E_OUTOFMEMORY inside Windows Sandbox GPU-PV) that is intermittent across Sandbox sessions.
test: read-only code reading of the pinned sources and tabulation of every GPUI start in the 05-99 and UAT Sandbox logs (no app run, D-08)
expecting: n/a (diagnosis complete)
next_action: return ROOT CAUSE FOUND to the orchestrator; the fix goes to a gap-closure plan (fork change, D-059/D-061 pattern)
candidate_causes:
  - "code (gpui-pre-d3d11 0.3.16, crates.io): get_adapter accepts the first adapter on which D3D11CreateDevice succeeds; the renderer steps (swap chain, DirectComposition) are not part of that test, and the session keeps the adapter for the life of the process"
  - "code (gpui-pre-windows 0.3.16 fork): open_window has no retry; a renderer error ends window creation"
  - "code (Sucrose): six window-open sites log anyhow errors with tracing %error (Display), which prints only the outermost context"
  - "environment: Windows Sandbox GPU-PV; adapter 0 (Intel UHD) refuses D3D11CreateDevice with E_OUTOFMEMORY in some sessions; adapter 1 (NVIDIA RTX 3050 Laptop, render-only on an Optimus host) creates a device but the renderer cannot be built on it"
  - "data/config: none found (no Sucrose setting or env var changes adapter choice; GPUI_DISABLE_DIRECT_COMPOSITION is not set anywhere in the repo)"
and_gate: "yes. The window fails only when (1) adapter 0 refuses the device (environment, intermittent) AND (2) the renderer cannot be built on the next adapter that does create a device (environment + adapter) AND (3) nothing falls back after the adapter was chosen (code). (1) alone is harmless if (2) is false; (2) never shows while (1) is false (17 of 17 Intel starts drew). (3) is the part Sucrose can change. The empty log is a separate code cause (4) that hid which step of (2) fails."

## Symptoms
<!-- Written during gathering, then IMMUTABLE -->

expected: In a fresh Windows Sandbox after the silent trial install 26.11.22.1, with the Portal closed, Check for Updates in the tray opens a separate small "Sucrose Update" window; the setup then shows its update page and Sucrose comes back as 26.11.22.2. More generally: a GPUI window of Sucrose opens even when hardware rendering cannot be set up on the first adapter, and the log says why the renderer failed.
actual: "ne yükleme sonrası portal açıldı ne de update penceresi" (= neither the Portal after the install nor the Update window opened), in two fresh Windows Sandbox sessions. Maintainer decision: "Yedek çizim + log" (fallback rendering plus the inner cause in the log; a gpui-pre fork change is expected, D-059).
errors: Every GPUI start (Portal x4, compact Update window, setup window) logged "INFO gpui_d3d11::directx_devices: Using GPU: Intel(R) UHD Graphics", "ERROR : Bu işlemi tamamlamak için yeterli bellek kaynağı yok. (0x8007000E)" (E_OUTOFMEMORY), "Using GPU: NVIDIA GeForce RTX 3050 Laptop GPU", "Created device with Direct3D 11.1 feature level.", then "ERROR sucrose_portal: cannot open the Portal window error=Creating DirectX renderer" (also the Update window and "sucrose_setup::ui: cannot open the setup window error=Creating DirectX renderer"). In the 05-99 run of the same packages earlier that day the Portal created its device on the Intel adapter and drew its windows.
reproduction: UAT test 11 (05-UAT.md, gap G-05-11b). Sandbox GPU state cannot be reproduced here: diagnose from the gpui-pre code paths and the logs.
started: discovered 2026-12-15 during the Round E UAT of phase 05.

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: the fork changes of D-059/D-061 broke renderer creation
  evidence: the renderer is in gpui-pre-d3d11 0.3.16, which comes from crates.io unchanged (Cargo.lock:3207-3210, registry checksum); the fork's gpui-pre-windows differs from the published crate only in the drop handler of src/window.rs (gpui-pre-windows/SUCROSE.md in the fork; D-061 diff check), and the D-059 change is src/text_system/line_layout.rs. The same build drew on the Intel adapter 17 times.
  timestamp: 2026-12-15T20:39:45.887Z

- hypothesis: the renderer cannot be built anywhere in the Sandbox (no usable GPU path at all)
  evidence: 17 of 17 GPUI starts whose device was made on the Intel adapter opened their window (05-99 out/6, out/7, out/10 Portal and Setup logs); only the starts that fell through to the NVIDIA adapter failed (12 of 12)
  timestamp: 2026-12-15T20:39:45.887Z

- hypothesis: Sucrose window code (backdrop, title bar, options) makes the renderer fail
  evidence: the renderer is created inside WM_NCCREATE (gpui-pre-windows window.rs:1572-1584 -> WindowsWindowInner::new -> WindowsWindowState::new, window.rs:150) before any Sucrose view or backdrop call runs; the same options draw on the Intel adapter; the setup window (other crate, other options) fails the same way
  timestamp: 2026-12-15T20:39:45.887Z

- hypothesis: the Intel E_OUTOFMEMORY comes from our device flags (debug layer)
  evidence: release build: check_debug_layer_available() is false outside debug_assertions (directx_devices.rs:75-89), so the flags are D3D11_CREATE_DEVICE_BGRA_SUPPORT only (directx_devices.rs:150-154); the same call succeeded on the same adapter in 17 starts of the same packages; the failure varies by Sandbox session (05-99: only the first Portal start after each install; UAT: every start), so it is an environment condition of the Sandbox GPU-PV adapter
  timestamp: 2026-12-15T20:39:45.887Z

- hypothesis: GPUI already offers a switch that forces WARP or another adapter
  evidence: the only renderer switch in the pinned crates is GPUI_DISABLE_DIRECT_COMPOSITION (gpui-pre-windows platform.rs:255-256), which keeps the same adapter and swaps the DirectComposition swap chain for an HWND swap chain (directx_renderer.rs:959-968, 1416-1445; window.rs:522 then drops WS_EX_NOREDIRECTIONBITMAP, so window backdrops would no longer show through). No env var or API selects an adapter (grep of gpui-pre, gpui-pre-d3d11, gpui-pre-platform, gpui-pre-windows); the D3D_DRIVER_TYPE_WARP device in directx_atlas.rs:394-425 is inside #[cfg(test)] mod tests only. GPUI_RENDERER / gpui_software of upstream Zed (discussion #57066, PR #63936) are not in 0.3.16.
  timestamp: 2026-12-15T20:39:45.887Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-12-15T20:33:01.888Z
  checked: Cargo.lock gpui entries
  found: gpui-pre 0.3.16 and gpui-pre-windows 0.3.16 come from git+https://github.com/Taiizor/gpui-pre?rev=6043e558bf40a26a649dec0adf37d0b49cb55186 (Cargo.lock:3086-3088, 3556-3558); gpui-pre-d3d11 0.3.16 and gpui-pre-platform 0.3.16 come from crates.io (Cargo.lock:3207-3210, 3373-3376)
  implication: the D3D11 renderer code that fails is the crates.io gpui-pre-d3d11 0.3.16, not the fork; the fork rev in the lock is 6043e558 (D-061 moved both lines there; 9778a594 is the D-059 parent), Cargo.toml:129-133

- timestamp: 2026-12-15T20:39:45.887Z
  checked: gpui-pre-d3d11-0.3.16/src/directx_devices.rs (registry source)
  found: DirectXDevices::new (47-72) creates the DXGI factory and calls get_adapter (105-140), which walks EnumAdapters from index 0 (115-116), logs "Using GPU: <name>" (121), and returns the first adapter for which get_device succeeds; a failure is only logged by gpui_util log_err (133) and the loop goes on. get_device (142-193) is D3D11CreateDevice(adapter, D3D_DRIVER_TYPE_UNKNOWN, BGRA, FL 11.1/11.0/10.1) (156-171, no .context, hence the bare "ERROR : ... (0x8007000E)" line with an empty target) plus the StructuredBuffer feature check (174-192). Nothing in the selection touches a swap chain, DirectComposition or a window.
  implication: an adapter is "good" when a device can be created on it, not when a window can be drawn with it. EnumAdapters also lists the Microsoft Basic Render Driver (WARP, DXGI_ADAPTER_FLAG_SOFTWARE) last, so WARP is reached today only when every hardware adapter refuses D3D11CreateDevice.

- timestamp: 2026-12-15T20:39:45.887Z
  checked: gpui-pre-d3d11-0.3.16/src/gpui_d3d11.rs and the session's lifetime in the fork's gpui-pre-windows platform.rs
  found: D3D11Session::new (gpui_d3d11.rs:36-44) wraps DirectXDevices::new once; create_renderer (51-65) builds D3D11Renderer::new on those devices and adds the context "Creating DirectX renderer" (64). The session is made once per process in WindowsPlatform::attach_gpu (platform.rs:426-452, called from connect_initially 409-424) and every window gets a clone of it (generate_creation_info, platform.rs:311-336). Device-loss recovery (gpui_d3d11.rs:79-103) recreates devices with the same DirectXDevices::new (94-97), i.e. it would choose the same adapter again.
  implication: there is no place where a second adapter is tried after a renderer failure; even device-loss recovery re-runs the same "first device that creates" rule.

- timestamp: 2026-12-15T20:39:45.887Z
  checked: gpui-pre-d3d11-0.3.16/src/directx_renderer.rs D3D11Renderer::new (192-239)
  found: steps after the device: DirectXRendererDevices::new (203-204; IDXGIDevice cast, 171-175), DirectXAtlas::new (205, infallible), DirectXResources::new (207-208: CreateSwapChainForComposition 1390-1414 when DirectComposition is on, else CreateSwapChainForHwnd 1416-1445; GetBuffer/CreateRenderTargetView 1475-1483; D32 depth texture 1500-1528; rasterizer state 1531+), DirectXGlobalElements::new (209-210, constant buffers and sampler 1105+), DirectXRenderPipelines::new (211-212, precompiled shaders, blend states, structured buffers 1012-1080), DirectComposition (214-223: DCompositionCreateDevice(dxgi_device) 1386-1388, CreateTargetForHwnd 1085, CreateVisual 1086, SetContent/SetRoot/Commit 1095-1102). Each step has its own .context ("Creating DirectX resources", "Creating DirectComposition", "Setting swap chain for DirectComposition", ...), so the anyhow chain names the step and the HRESULT.
  implication: the steps whose outcome depends on the adapter owning (or being able to hand frames to) the output are the composition swap chain (CreateSwapChainForComposition) and the DirectComposition device/commit; the buffer, shader and state steps are plain device calls that a device that just passed the FL 11.1 + StructuredBuffer check rarely refuses. A public report matches the first: on a hybrid Intel + NVIDIA laptop, CreateSwapChainForComposition on the NVIDIA device loads the Intel driver and fails (NVIDIA developer forum "Issue calling CreateSwapChainForComposition() on driver v581.29"). Which step failed here is NOT proven: the log has only the outermost context.

- timestamp: 2026-12-15T20:39:45.887Z
  checked: error path from renderer to the Sucrose log
  found: window.rs:150 (create_renderer(...)?) inside WindowsWindowState::new, run from WM_NCCREATE (window.rs:1572-1584 stores Err and returns 0, so CreateWindowExW fails); WindowsWindow::new returns it at window.rs:577 (context.inner.take().transpose()?); WindowsPlatform::open_window returns it at platform.rs:780 with no retry; gpui-pre App::open_window_sync -> Window::new (src/app.rs:1786-1794; src/window.rs:1920) and gpui-kit open_window (gpui-kit-0.13.0/src/lib.rs:190-212, window.await? at 205) pass the same anyhow::Error on. Sucrose logs it with tracing's %error (Display): apps/sucrose-portal/src/main.rs:244, apps/sucrose-portal/src/dialogs/update.rs:728, apps/sucrose-setup/src/ui/mod.rs:803, and the same pattern at apps/sucrose-portal/src/app/editor.rs:1055, apps/sucrose-portal/src/crash_window.rs:445, apps/sucrose-setup/src/ui/uninstall.rs:657. anyhow's Display prints only the outermost context; {:#} prints the chain (gpui's own log_err already formats with {:#}, gpui-pre-util-0.3.16/src/lib.rs:273-293). No site in apps/ or crates/ uses {error:#} today.
  implication: the chain (step + HRESULT) existed in the error value and was dropped by the formatting at the Sucrose sites; that is why the log says only "Creating DirectX renderer". Each of those processes then quits (main.rs:245, update.rs:729, ui/mod.rs:804).

- timestamp: 2026-12-15T20:39:45.887Z
  checked: every GPUI start in the Sandbox logs (target/sandbox/round-e/out/{3,6,7,10}/Log, out-uat/now/Log, out-uat2/now/Log), adapter sequence per start
  found: 05-99 run: out/3 Portal "I(oom) N FAIL"; out/6 Portal "I(oom) N FAIL, I ok, I ok", Setup "I ok"; out/7 Portal "I(oom) N FAIL, I ok x4", Setup "I ok x2"; out/10 Portal "I(oom) N FAIL, I ok x5", Setup "I ok x3". UAT 1: Portal "I(oom) N FAIL" x4 (incl. the Update window pid 2484), Setup "I(oom) N FAIL". UAT 2: Portal x2 and Setup x1 the same. Totals: 12 starts reached the NVIDIA adapter, 12 failed; 17 starts made the device on Intel, 17 opened. The failure follows the device creation by 50-110 ms (e.g. out-uat Portal 20:05:35.341 theme applied -> 20:05:35.446 FAIL; out/7 Portal 18:51:30.884 -> 18:51:30.935), so it is an immediate refusal, not a timeout. Device creation on NVIDIA took 1.4-5.8 s (powering the discrete GPU through GPU-PV), on Intel about 50 ms.
  implication: the NVIDIA failure is deterministic for this Sandbox/host; the Intel E_OUTOFMEMORY is the intermittent trigger. The 05-99 run had the same failure for the first Portal of each install step (unnoticed then because later starts drew on Intel). Without a fallback every GPUI window of Sucrose is lost whenever adapter 0 refuses the device in such an environment.

- timestamp: 2026-12-15T20:39:45.887Z
  checked: Sandbox configuration target/sandbox/round-e/uat-11.wsb and uat-11b.wsb
  found: <VGpu>Default</VGpu> (GPU paravirtualization on): the guest sees the host's Intel and NVIDIA adapters as render adapters; the window output goes through the Sandbox's remote display
  implication: an Optimus dGPU without outputs inside GPU-PV is the adapter that cannot hand frames to the composition; WARP (CPU) has no such dependency and the Basic Render Driver is always enumerated (DXGI, Windows 8+)

- timestamp: 2026-12-15T20:39:45.887Z
  checked: GPUI switches and fallbacks in the pinned crates
  found: GPUI_DISABLE_DIRECT_COMPOSITION (gpui-pre-windows platform.rs:255-256) only; D3D_DRIVER_TYPE_WARP appears only in the test module of directx_atlas.rs (394-425); gpu_specs reports is_software_emulated from DXGI_ADAPTER_FLAG_SOFTWARE (directx_renderer.rs:911-943), so the renderer is meant to run on the software adapter (upstream Zed runs on it in VMs, discussion #57066); no adapter selection knob; WindowParams is not Clone (gpui-pre src/platform.rs:2866-2876, derive(Debug) only); WindowsPlatform already has detach_gpu/attach_gpu to drop and rebuild the session while no window is open (platform.rs:426-464); a session replacement is matched by same_session (Arc identity of invalidate_devices, gpui_d3d11.rs:72-75; platform.rs:1448-1462)
  implication: a fallback needs code in the fork: gpui-pre-d3d11 must be able to build a session on "the next adapter" (WARP last), and gpui-pre-windows must retry window creation on it; Sucrose alone can only fix the log

- timestamp: 2026-12-15T20:39:45.887Z
  checked: legacy parity reference
  found: the legacy windows are WPF (src/Portal, src/Update, src/Bundle); WPF draws through its own DirectX pipeline and falls back to software rendering (rendering tier 0) when hardware rendering is not available; the legacy Watchdog forces it (src/Project/Sucrose.Watchdog/App.xaml.cs:53, RenderOptions.ProcessRenderMode = RenderMode.SoftwareOnly)
  implication: a legacy window always opened, slower if needed; the Rust windows lack that floor

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: |
  AND-gate of four causes:
  (1) environment, the trigger: inside Windows Sandbox with GPU-PV, D3D11CreateDevice on adapter 0 (Intel UHD) fails with E_OUTOFMEMORY in some sessions (UAT: every start; 05-99: the first Portal start after each install);
  (2) environment + adapter: GPUI then takes adapter 1 (NVIDIA RTX 3050 Laptop, a render-only Optimus GPU under GPU-PV), where the device is created but D3D11Renderer::new fails, 12 of 12 times, within ~100 ms; the exact step is not in the log (most likely the composition swap chain or the DirectComposition device/commit, the only adapter-to-output dependent steps);
  (3) code, gpui-pre-d3d11 0.3.16 (crates.io) + gpui-pre-windows 0.3.16 (fork): the adapter is chosen once per process by "first adapter on which D3D11CreateDevice succeeds" (directx_devices.rs:105-140), the session keeps it (gpui_d3d11.rs:36-44, platform.rs:426-452), the per-window renderer error is returned without trying the next adapter or WARP (gpui_d3d11.rs:51-65 -> window.rs:150/577 -> platform.rs:780), and device-loss recovery would re-pick the same adapter (gpui_d3d11.rs:94-97);
  (4) code, Sucrose: the window-open sites log the anyhow error with tracing %error (Display), which prints only the outermost context "Creating DirectX renderer" and drops the step and HRESULT (apps/sucrose-portal/src/main.rs:244, dialogs/update.rs:728, app/editor.rs:1055, crash_window.rs:445; apps/sucrose-setup/src/ui/mod.rs:803, ui/uninstall.rs:657).
fix: (not applied: find_root_cause_only)
suggested_fix_direction: |
  Smallest change that makes every Sucrose GPUI window open on WARP when no hardware adapter can build the renderer:
  A. Sucrose (no fork): log the chain at the six sites: tracing::error!(error = %format_args!("{error:#}"), "...") (or a shared helper), so the step and HRESULT are in Portal/Setup logs. Optionally log once which adapter the window uses (Window::gpu_specs -> device_name, is_software_emulated) so a WARP window is visible in the log.
  B. Fork, third crate gpui-pre-d3d11 0.3.16 in the Taiizor/gpui-pre repository (same pattern as D-061: import the published crate unchanged in one commit, change it in the next, SUCROSE.md, one more [patch.crates-io] line at the same rev, a guard test like the_gpui_pre_windows_text_drop_patch_is_in_use): DirectXDevices remembers the adapter index it used and can start the walk at a given index; D3D11Session gets a "next adapter" constructor (same disable_direct_composition) and keeps that start index so device-loss recovery (gpui_d3d11.rs:94-97) does not go back to the failing adapter; when EnumAdapters runs out, create the device with D3D_DRIVER_TYPE_WARP explicitly (normally the Basic Render Driver, enumerated last, is already WARP). Add the adapter name as .context to D3D11CreateDevice in get_device so the E_OUTOFMEMORY line says which call and adapter.
  C. Fork, gpui-pre-windows (D-061 crate): in WindowsPlatform::open_window (platform.rs:775-787), when WindowsWindow::new fails while no window is tracked, log WARN with {error:#} and the adapter, detach_gpu(), attach the session for the next adapter (attach_gpu taking a session, so the vsync device monitor follows the new devices) and create the window again; repeat until a window is made or the WARP attempt fails. WindowParams is not Clone, so keep or rebuild the params for the retry (or do the retry inside WindowsWindow::new around CreateWindowExW, which already holds the destructured values, and swap the platform session from there). With windows already open, keep today's error.
  Cheaper alternative inside gpui-pre-d3d11 only (no gpui-pre-windows change): in get_adapter, after a device is made, probe the device-only renderer steps (a 1x1 CreateSwapChainForComposition, DCompositionCreateDevice) and move on to the next adapter when they fail. It does not cover a failure at CreateTargetForHwnd/Commit, which needs the window; choose it only after (A) has shown the failing step in one Sandbox run.
  Cost to accept: on such a machine the window opens after the slow NVIDIA attempt (1.4-5.8 s in the logs) plus WARP's CPU drawing; measure RAM/CPU of a WARP Portal (release) for docs/MEASUREMENTS.md. Record the change as a new decision (fork scope grows to three crates) and in docs/GPUI.md.
verification: (diagnosis only; the fix needs a Sandbox run of UAT test 11 with VGpu Default, plus a run with the env var GPUI_DISABLE_DIRECT_COMPOSITION unset)
files_changed: []
specialist_hint: rust

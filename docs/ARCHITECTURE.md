# Architecture (target)

> Status: **planned**, except what M1 and M2 ship (Windows only for the platform code that has a Windows implementation): `sucrose-core` (paths, legacy paths, theme, version, setting enums, and the library scan: validity rules, sort, search index, theme-folder containment), `sucrose-log`, `sucrose-config` (the versioned `Setting/Sucrose.json` with lenient reading, atomic store, `.bak` restore and the key-by-key migration from the legacy `Setting/*.json` files, plus the legacy reader), `sucrose-ipc` (service and renderer messages, the Portal protocol, one local endpoint per data folder routed by the first message, single instance), `sucrose-platform` (Windows desktop surface, monitors, event loop, tray, job object, foreground window and foreground handoff, GPU preference and adapters, autostart entries for Windows, macOS and Linux, move to the recycle bin or trash, `window_backdrop` and `recycle_bin` capabilities, the window backdrop type (DWM system backdrop, `Platform::set_window_backdrop`), hiding a window of the calling thread before the Portal closes it (`Platform::hide_window`), moving a window of the calling thread so that its client area starts at a physical origin (`Platform::place_client`, the properties editor's exact placement); macOS and Linux stubs), `sucrose-engine` (the engine identities, the availability report, the pure per-type engine choice with its fallback order, and the clock follower shared by the time-based engines), `sucrose-engine-mpv` (bundled libmpv bindings, loader, player), `sucrose-engine-vlc` (bundled libVLC 3.x behind runtime-loaded bindings, loader, player, the loop of the playing input through libvlccore's variable functions, set and read back with a fallback to a new media, and on Windows the child window of the surface libVLC plays in; D-047, D-044), `sucrose-engine-mf` (Windows only: the built-in video player, Media Foundation's media engine in HWND mode in a child window of the surface, free-threaded behind a worker that owns its apartment; D-048; stub elsewhere), `sucrose-engine-web` (pure: the virtual origin `https://sucrose.wallpaper.engine/` with its request-path resolver, `Range` math and MIME table; the JS API builders follow), `sucrose-sysinfo` (the system data providers; so far the Date group, sampled only on demand, and the first unsafe-allowed provider crate besides `sucrose-platform`, D-039), `sucrose-engine-webview2` (Windows only: the user-installed WebView2 Runtime behind the statically linked loader, D-013; a COM host on the surface thread whose pages come from the virtual origin through WebResourceRequested; stub elsewhere), `sucrose-engine-gif` (Windows only: the built-in GIF renderer, D-10; a decode thread hands frames over a bounded channel to a Direct2D presenter on a child window of the surface, driven by a loop timer from the surface thread; the shared `sucrose_engine::fit` gives the four stretch rectangles that both presenters, and Media Foundation, draw, and a GDI `StretchDIBits` presenter takes over where Direct2D cannot create or keep its render target; stub elsewhere), `sucrose-engine-cef` (the pinned CEF built through `CEF_PATH` and `libcef.dll` delay-loaded, so only CEF hosts map it, D-32; it routes CEF subprocess command lines and hosts the windowed browser, whose pages come from the virtual origin through a scheme handler), `apps/sucrose` (service and renderer; the service adds the settings host, the Portal registry, the lifecycle rules, the library operations worker, the on-demand data hub and the optional modules behind one gate), `apps/sucrose-portal` (the connected Portal: library, settings, status bar, dialogs) and `xtask` (ci, fetch-engines for libmpv, CEF and libVLC, which refuses a libVLC whose core lacks a function the player calls, bindgen-mpv, measure with a Portal mode, localize, synth-library). The `Engine` trait and the engines mpv, CEF, WebView2, the built-in GIF renderer, libVLC and the built-in video player have landed; the Application embedder and the macOS and Linux engines are planned. Update this file as code lands; when code and this file disagree, fix one of them in the same change.

## Goals

- Every feature of the C# app, on Windows, macOS and Linux (see `FEATURES.md` for what each OS allows).
- Lower memory and CPU than the C# app. The always-on part must be close to idle cost.
- No web runtime in the core. Engine binaries ship inside the package (D-028).
- Existing themes, the store and web wallpapers keep working; settings are migrated automatically (D-007).

## Targets

Sucrose builds for these targets (D-027):

- Windows: `i686-pc-windows-msvc`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`.
- macOS: `aarch64-apple-darwin` and `x86_64-apple-darwin`, combined into one universal binary at packaging.
- Linux: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`.
- CI (`.github/workflows/rust.yml`): clippy and the tests run natively on `windows-latest`, `windows-11-arm`, `ubuntu-latest`, `ubuntu-24.04-arm` and `macos-latest`; the `windows-latest` job also runs clippy and the tests for `i686-pc-windows-msvc`, and the `macos-latest` job runs `cargo check` for `x86_64-apple-darwin`.
- Which optional engines have a build for each architecture: `FEATURES.md` → Architectures.

## Processes (D-008)

| Process | Lifetime | Responsibilities |
|---|---|---|
| `sucrose` (service) | Always on while a wallpaper is active | Core: settings, single instance, IPC server, starting and supervising renderers. Optional modules, each started only when the user enables it (D-008): tray, performance rules + system data, audio capture, media session, cycling, Discord, crash/telemetry upload, update checks. |
| `sucrose --render …` (renderer) | One per running wallpaper (per monitor or per span) | Hosts one engine on one desktop surface. Crashes are contained; the service restarts it. The surface is a child of a shell window, so Windows attaches the renderer's input queue (and that of any window embedded in the surface, such as WebView2's widget) to the shell's desktop thread: a browser widget that holds the keyboard focus of that shared state gets the desktop's real keystrokes, so forwarded keys are posted only while it does not. The shared state also has one mouse capture: a browser that captured the mouse for a posted copy of a press would get the real press as well, so a forwarded button press is posted only once the shell's desktop thread has read the real one (the renderer reads the shared button state, at most 50 ms; `DesktopSurface::wait_for_shell_press`). The shell then handles that press like a desktop click: its icons window takes the shared keyboard focus and holds the mouse capture until the release, so at the release of the primary button the renderer gives the page the keyboard back (`Engine::focus_page`: WebView2 `MoveFocus`; CEF's browser does it itself when it handles the posted release), the only focus move a renderer asks for. With `InputDesktop` on, a button press is forwarded only when the window under the cursor belongs to the desktop (its root window is `Progman` or `WorkerW`; `sucrose_platform::press_lands_on_desktop`, a read-only hit test) and its release goes with it (`input::PressGate`): a click on the taskbar, Start, a menu or another program is that window's, not the page's. For the same reason an engine must never let its windows activate or take the focus on their own: a `SetFocus` or an activation in that state activates Progman and can take the foreground from the user's window (CEF: `WS_EX_NOACTIVATE` at creation and a focus handler that cancels the navigation focus). |
| CEF subprocesses (`sucrose.exe --type=…`) | While a Web wallpaper plays | Started by CEF from a renderer (`browser_subprocess_path` is the same executable, or `sucrose-cef.exe` had the delay-load gate failed, D-036); `--type=` routes them to CEF before any Sucrose code. The renderer hosts CEF on its surface thread with an external message pump; the service never loads `libcef.dll`. The renderer also closes the browser itself: its `DoClose` answers 1 and the browser window is destroyed, because CEF's default close posts `WM_CLOSE` to the browser's top-level ancestor, which under the desktop surface is the shell's Progman (the Shut Down Windows dialog). Because CEF runs this executable as its subprocesses, `apps/sucrose/build.rs` has the MSVC linker embed an application manifest (`/MANIFEST:EMBED`, `/MANIFESTINPUT`; no build dependency) with the Windows 10 compatibility entry that CEF's own executables carry (Chromium's GPU process crashes without it), and the browser process names its profile folder as `--user-data-dir` so Chrome keeps `disable-web-security`. The wallpaper browser window is created hidden and shown only after Chromium's widget inside it has lost `WS_THICKFRAME`: Windows paints the classic sizing frame of a visible `WS_THICKFRAME` child into the layered desktop surface (at creation, and through `DefWindowProc` on later non-client messages although the widget has no non-client area), and nothing paints over it until the GPU process presents the page's first frame. |
| `sucrose-portal` (UI) | Only while the window is open | Library, store, settings, theme creation/editing, and the properties editor (the legacy `Sucrose.Property`) as a second window of this same process (D-18): no new executable. Talks only to the service over IPC, never to engines directly. |

- The Portal is a peer on the one local endpoint of the service (D-033): its first message, `PortalHello`, routes it to the Portal registry instead of the renderer path. A second Portal gets `AlreadyOpen` (and a foreground grant) and exits before it opens a window. The endpoint name carries a hash of `SUCROSE_DATA_DIR` when that variable is set, so a scratch-folder service never meets the real one.
- When no service runs, the Portal starts it with `sucrose --no-portal` (the service then never starts a Portal itself) and reconnects with backoff if the link drops.
- Service lifetime (D-13): the service starts by the legacy Launcher rule (Portal, tray and wallpaper from the stored settings) and exits by itself when the tray is hidden and nothing needs it: no Portal registered, no renderer running, and no library operation under way. A second `sucrose` launch asks the running service to open the Portal and exits with code 0.
- Optional modules (tray, the 1 s memory report to a connected Portal, the performance governor, the data hub) go through one start gate and do not exist while their setting or the Portal's presence does not call for them (D-008). The data hub (`apps/sucrose/src/data_hub.rs`, D-24) exists only while at least one running web page needs system data: a renderer sends `DataWanted` with the groups its `SucroseCompatible.json` names once the page loaded, the hub ticks every 100 ms, reads each wanted group once (at the legacy rate of that group) through `sucrose-sysinfo`, and offers `Data` snapshots to each renderer through its bounded writer queue, which drops a snapshot instead of blocking; it ends with the last renderer that wanted data and never reads the `PerformanceCounter` setting. The performance governor (`apps/sucrose/src/governor.rs`, PERF-01, D-24, D-25) is the one owner of every performance rule: a pure state machine over the signals of the 15 conditions in `RuleCondition::ORDER` (the legacy order), with one debounce per condition (5 polls to act, 3 to recover; lock, sleep, user switch, log out and the screen saver act at once). It starts only while `PerformanceCounter` is on and a rule is armed (an action other than Resume), its 1 s timer reads only the signals of armed conditions, and `Governor::evaluate` returns the renderer actions (Pause, Resume, Close, Respawn) the service performs. The fullscreen rule is one of its conditions; while a rule acts the Portal's Use is refused and the tray shows the grey icon with a `Paused: <condition>` or `Closed: <condition>` tooltip. The slow signals of the governor (the process list behind the Remote and Virtual rules every 2 s, the processor load and the 3D load of the selected graphics adapter behind the Processor and Graphic rules every second) come from one worker thread (`apps/sucrose/src/signals.rs`, `SignalWorker`) that the service starts only while one of those rules is armed, for the armed rules only, and joins when none is (D-008); it publishes its latest answers through atomics, so the 1 s tick copies them and never waits for a process scan or a counter read (D-36). The service resolves the graphics adapter (the stored `GraphicAdapter`, else the first non-software adapter, saved) while the Graphic rule is armed; the data hub gets the stored name through `DataSettings`. The sound rules (`apps/sucrose/src/sound.rs`, PLAY-02..04) are one more optional module: it exists only while `VolumeDesktop` or `VolumeSilent` is on (D-008). The desktop rule is a 1 s loop timer that reads the foreground window class; the others-silent rule is a scan thread (`Scanner`) that asks `Platform::other_audio_playing` every `VolumeSilentSensitivity` seconds and wakes the main thread only when its answer changes. The service keeps the Engine Volume and what silences it in the fleet: every volume that reaches a renderer (`ToRenderer::SetVolume`, a new assignment, a promoted master) is the saved volume, or exactly 0 while a rule silences, and a Portal `WallpaperVolume` change reaches every running wallpaper at once.
- Properties (D-18..D-21, Phase 4 Round C): the editor window belongs to the Portal process (`apps/sucrose-portal/src/app/editor.rs`; the Customize icon of a card and the Customize buttons of Display Preferences open it) and holds no file: it asks the service for a theme's document (`OpenProperties`), sends one `ChangeProperty` per change and builds its controls from what the service answers. `apps/sucrose/src/service/properties.rs` is the single writer of the working copies under `<data_dir>/Properties` (D-20): it validates every change by key and control type, writes the copy atomically at most every 300 ms and once when the editor closes, forwards the value to every renderer of the theme as `ApplyProperty` (no watcher files), and never writes the theme's own file or the C# `Cache\Properties`. The Portal decides only whether to draw Customize, from the service's engine report and settings; which property set applies is the service's decision.
- Placement (`apps/sucrose/src/placement.rs`, next to `topology.rs`, D-042): the pure rules of which monitor shows which theme. `plan_targets` turns the connected monitors, `Engine.DisplayScreenType`, `Engine.DisplayAssignments` (matched by `MonitorInfo::stable_id`), `Library.Selected` and `Engine.ScreenDevice` into the monitors that get a renderer and the theme each plays; `derived_assignments` is what a migrated legacy file means (D-03). The fleet keeps one job per theme, starts a renderer only for a target monitor, and groups the renderers by theme: each group has its own master clock and its own sound (D-04, D-05).

## Workspace layout

```
Cargo.toml              # [workspace], [workspace.dependencies] (central versions), [workspace.lints]
rust-toolchain.toml
deny.toml               # cargo-deny: licenses (GPL-3.0 compatible), advisories
crates/
  sucrose-core/         # domain types and formats: themes (SucroseInfo/Properties/Compatible), wallpaper types, paths; no OS code
  sucrose-log/          # logging setup shared by the binaries
  sucrose-config/       # settings (new versioned format) + migration from legacy Setting/*.json
  sucrose-ipc/          # messages + local-socket transport + single instance
  sucrose-platform/     # Platform trait + windows/, macos/, linux-x11/, linux-wayland/
  sucrose-engine/       # Engine identities, availability report, per-type engine choice (choose_engine), shared clock follower, the shared stretch rectangles (`fit`), the Engine/EngineClock/SurfacePump traits
  sucrose-engine-web/   # Pure web core: virtual origin resolver (SEC-02), Range math, MIME table, profile rule, Chromium switches model (D-17), the legacy-exact JavaScript API strings (`js`: property and compatible calls, filedropdown lists, in-page pause); no OS code; sucrose-ipc carries its Switch type
  sucrose-engine-*/     # mpv, vlc, webview2, cef, wkwebview, webkitgtk, builtin: gif (`-gif`) and the OS video engine (`-mf`, Media Foundation on Windows)
  sucrose-sysinfo/      # CPU/RAM/GPU/network/battery/audio spectrum/media session providers (unsafe allowed, per-OS cfg inside, D-039); exists: the Date, Bios, Motherboard, Processor, Memory, Audio and media session, Graphic, Network, Storage and Battery groups, the power status and the process watch
  sucrose-store/        # store protocol, cache, downloads
  sucrose-update/       # update check, download, signature + hash verification (D-019)
apps/
  sucrose/              # service + renderer binary
  sucrose-portal/       # GPUI UI, built from scratch (exp/GPUI/Sucrose.Portal is not its base)
  sucrose-setup/        # installer and uninstaller (D-019)
xtask/                  # build, package, localize, release
docs/
src/                    # LEGACY C# reference (read-only, see src/CLAUDE.md)
exp/                    # experiments, not part of the product
```

### Dependency rules

- `sucrose-core` depends on nothing Sucrose-specific and contains no OS-specific code.
- Only `sucrose-platform`, `sucrose-sysinfo` (D-039) and `sucrose-engine-*` may contain `unsafe` and OS-specific code (D-011). Other crates use `cfg` only to pick an implementation, never to implement one.
- Apps depend on crates; crates never depend on apps.
- The UI never links engine crates.

## Platform layer

One trait, one implementation per OS (sketch, not final):

```rust
pub trait Platform {
    /// What this OS/session can do; the UI hides or explains anything unsupported.
    fn capabilities(&self) -> Capabilities;
    fn monitors(&self) -> Vec<Monitor>;
    /// A native surface behind the desktop icons on one monitor (or spanning several).
    fn create_desktop_surface(&self, target: SurfaceTarget) -> Result<DesktopSurface>;
    /// Fullscreen app, maximized window, desktop focused, locked, remote session, ...
    fn foreground_state(&self) -> ForegroundState;
    fn power_state(&self) -> PowerState;
    fn events(&self) -> Receiver<PlatformEvent>; // monitors changed, shell restarted, theme changed, ...
}
```

Known per-OS mechanisms:

| | Windows | macOS | Linux X11 | Linux Wayland |
|---|---|---|---|---|
| Desktop surface | Progman/WorkerW (handle the Windows 11 24H2 hierarchy) | window at desktop level | `_NET_WM_WINDOW_TYPE_DESKTOP` | wlr-layer-shell background layer; KDE/GNOME may need a DE plugin/extension |
| Fullscreen detection | shell notification state + foreground window | CGWindowList | EWMH | compositor-specific |
| Audio loopback | WASAPI loopback | ScreenCaptureKit / Core Audio taps (permission) | PipeWire/PulseAudio monitor | same |
| Media session | WinRT GlobalSystemMediaTransportControls | no public API (limited) | MPRIS (D-Bus) | MPRIS |
| Autostart | registry Run / Task Scheduler | LaunchAgent | XDG autostart | XDG autostart |
| GPU preference | registry UserGpuPreferences per exe | not available (capability false) | not available | not available |

A monitor carries the GDI device name (`\\.\DISPLAYn`) as `id`, which the surface slot map and the topology diff key on, and a stable id (`MonitorInfo::stable_id`: the display path's `monitorDevicePath` from `QueryDisplayConfig`, falling back to the GDI name when the OS reports none) that settings use to remember a monitor across restarts and replugs (D-08). The EDID key (manufacturer letters and product code) is read alongside for diagnostics and as a possible second key.

Audio session volume (D-06): `Capabilities::audio_session_volume` and `Platform::set_process_tree_volume(root_pid, level, muted)` set the volume and mute of every audio session of a process and its descendants and of no other process, which is how the Sucrose volume set of URL wallpapers and Web themes without their own file reaches a page that plays its own sound. The root is the caller's own process id, never a value from IPC. It is Windows only today (WASAPI sessions); elsewhere the capability is false and the call fails with `Unsupported`, which the renderer reports once and does not fake. Windows starts a session at the level it last kept for the executable path, one level shared by every `sucrose.exe` process (the mpv renderer and the CEF subprocesses), and a renderer killed with its service never gives its level back; so the renderer sets the level it wants at full volume too, and an mpv renderer, which applies the volume in its player, keeps its own session at full volume while it plays the sound (`render/audio.rs`, D-045 amended).

## Engines

```rust
pub trait Engine {
    fn id(&self) -> EngineId;
    fn supports(&self, kind: WallpaperType) -> bool;
    fn open(&mut self, surface: &DesktopSurface, theme: &Theme, settings: &EngineSettings) -> Result<()>;
    fn set_paused(&mut self, paused: bool);
    fn set_volume(&mut self, volume: f32);
    fn apply_property(&mut self, key: &str, value: &PropertyValue);
    fn push_data(&mut self, data: &WallpaperData); // audio, system, media for web wallpapers
}
```

- Engine binaries (libmpv now; libVLC and CEF later) ship inside the package and are loaded at runtime with `libloading` from next to the executable (D-028, D-013); a missing or unloadable engine is reported to the UI with a repair hint. The WebView2 Runtime and VC++ Redist are user-side prerequisites detected with download hints (ENG-06).
- `sucrose-engine` decides which engine plays a wallpaper and never touches an OS: `EngineId` names the seven engines (mpv, libVLC, CEF, WebView2, the built-in GIF renderer, the built-in video player, the application embedder), `Availability` is the report of what the machine can run (installed, missing with a repair hint, not loadable, unsupported), and `choose_engine(type, configured, availability)` is a pure function that returns a `Choice`. The configured engine wins when it is installed. Otherwise the fallback order is: Web, URL and YouTube try the other web engine; GIF tries the built-in GIF renderer, mpv, libVLC, then a web engine playing a generated page; Video tries mpv, the built-in video player, libVLC, then a web engine; Application tries the embedder only and is never faked by another engine (D-11). The `Choice` names the engine it fell back from and why, has no engine when none is available, and never changes the setting: a fallback applies to the current run only.
- The renderer plays through one seam, the `Engine` trait in `sucrose-engine` (ENG-03). The service chooses the engine with `choose_engine` and puts its legacy name into the `Assignment`; the renderer maps it with `EngineId::from_legacy` and starts it, or refuses an engine its build does not contain. An `Engine` is a thread-safe handle called from the IPC reader and the clock thread (pause with the migrated `PausePerformanceType` as its level, volume, loop, stretch, audio, `load_source`, and an optional `EngineClock` for engines that play on a timeline). An engine bound to the surface thread also returns a `SurfacePump`, which the renderer's message loop drives on `LoopEvent::Wake` and its timers: CEF queues commands from the IPC thread through a bounded channel and the pump drains them on the surface thread, so no CEF function runs on another thread. mpv follows its parent window by itself and has no pump. No pause path suspends a process or attaches a debugger (PLAY-05).
- Web pages are served from one virtual origin, `https://sucrose.wallpaper.engine/` (D-14): every theme shares it, no local port is opened and nothing is served from `file://`. `sucrose-engine-web::origin::resolve` is the one function that maps a request path to a file: query and fragment dropped, the path decoded once, NUL, backslash, colon, leading `//`, dot segments and double encoding refused, then the theme folder first and `<cache>/Content` second with canonical containment (a junction or link that leads out is refused). It holds no state and opens no file, so concurrent requests resolve independently. `sucrose-engine-web::serve::plan` turns a request (URL and `Range`) into the one reply both web engines stream: status, headers and a file range, with the refusals logged (a single `Range` is a 206, a range past the end a 416). CEF puts a scheme handler for that host only on it (`sucrose-engine-cef::scheme`); every other https address keeps CEF's own networking. WebView2 (`sucrose-engine-webview2`, the user-installed Runtime behind the static loader) puts a WebResourceRequested handler with a filter for that host on the same planner and decides nothing itself: both web adapters stream `serve::plan`. A WebView2 range is read into a memory stream of at most `serve::MAX_RANGE_BODY` (4 MiB) with the `Content-Range` of the bytes it carries (`serve::range_body`; CEF streams a range from the file and needs no cap), a whole file streams from disk. Both engines take the same `SurfaceHooks` from `sucrose-engine` and run on the surface thread behind `SurfacePump`.
- The settings keep the legacy engine names (D-10): `VexanaLive` and `XavierLive` both mean the built-in GIF renderer, `NebulaLive` the built-in video player, `AuroraLive` the application embedder, `WebViewLive` WebView2, `CefSharpLive` CEF, `MpvPlayerLive` mpv and `VlcPlayerLive` libVLC. An engine a type does not allow (a hand-edited file) counts as the type's default before the choice. The `Engine` trait above lands with its first two engines in plan 05 of Phase 4.
- All web engines expose the same JavaScript API (compatible with the C# one, see `FEATURES.md`).

## Data and paths

- Settings, cache, logs and showcase live in the same places as the C# app on Windows (`%APPDATA%\Sucrose\…`) and in the platform config directory elsewhere (`dirs::config_dir()/Sucrose`).
- Settings use a new versioned format with atomic writes (D-007): `Setting/Sucrose.json` with a `Setting/Sucrose.json.bak` restore copy (a corrupt file the store is about to replace is first kept as `Setting/Sucrose.json.corrupt`), written only by the service (the Portal sends `SettingChange` messages and shows the value the service broadcasts back, D-032). Runtime state (pause/close flags, ports) is never stored in settings. The nine legacy `Setting/*.json` files that carry settings are migrated key by key on first run, read-only (the C# files are never changed).
- The library location comes from the settings (legacy: `Setting/Library.json` → `Location`).
- File formats: see `FEATURES.md` → "Formats and contracts".

## Threading, errors, logging (D-012)

- Service: OS event loop on the main thread; IPC, network and decoding on worker threads; communication with `crossbeam-channel`. Each renderer connection has a bounded outgoing queue drained by a writer thread of its own, so a renderer that stops reading never blocks the main thread or the other renderers (a clock reading is dropped when the queue is full, any other message is a failure).
- UI: GPUI executor (`cx.spawn`, `background_executor`). Never block the UI thread with I/O or decoding.
- Errors: `thiserror` in crates, `anyhow` in apps. No `unwrap()` on I/O, parsing or FFI results.
- Logging: `tracing`; daily rolling files under `Log/`; no `println!` outside `xtask`.
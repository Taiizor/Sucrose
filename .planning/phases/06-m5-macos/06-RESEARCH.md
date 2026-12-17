# Phase 6: M5 — macOS - Research

**Researched:** 2026-12-17
**Domain:** macOS port of the Sucrose live wallpaper engine in Rust (AppKit/objc2 desktop surface, libmpv/libVLC/CEF/WKWebView/AVFoundation engines, Core Audio taps, SMAppService, self-signed packaging, in-place update), verified without a Mac of our own
**Confidence:** MEDIUM overall. HIGH for the engine pins, the Mach-O closure of the third-party libraries, the Apple API availability and the in-repo seams (all read or measured this session); MEDIUM for AppKit window-level and permission behavior (documented or reported by several projects, but unprovable here); LOW for items that only a real Mac or a CI probe can settle (flagged in the Assumptions Log and the Open Questions).

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions
### Verification without a Mac of our own
- **D-01:** Verification is CI-based. Automated tests run on the GitHub macOS runners (arm64; the x86_64 side as far as a runner or `--target x86_64-apple-darwin` allows). Steps that need human eyes are proven with screenshots taken on the CI macOS runner and shown to the maintainer, who approves them (a checkpoint that presents the images). Research must prove that a desktop screenshot actually works on the runner (screen capture permission on the hosted image); where it does not, those steps move to the real-Mac session below. A real Mac is the maintainer's friend's Apple Silicon Mac (most likely M2), used only when indispensable and then for all such steps in one batched session with one runbook (plain Turkish steps inside the question, see the project's checkpoint habits). No manual checks on Intel: x86_64 is proven by CI only. Last resort named by the maintainer: macOS in VMware on the maintainer's Windows PC. Recorded caveats: Apple's license allows macOS virtual machines only on Apple hardware, and a VMware macOS guest has no Metal GPU, so Portal (GPUI) and video checks there do not represent a real Mac. A requirement that only a real Mac can prove and that was not run stays "unproven" in VERIFICATION (as with Phase 5's halted checkpoints), never marked passed.

### Package, install, update, uninstall (MAC-05)
- **D-02:** macOS ships as a `.dmg`; the user drags `Sucrose.app` to `/Applications`. No setup window on macOS. The `.dmg` contains a picture with the first-open steps of an unsigned app (System Settings > Privacy & Security > Open Anyway). Updates come from Sucrose's own updater (D-019) with the Ed25519 signature check (D-063): download, verify, stage and swap the `.app` bundle in place, the macOS counterpart of D-066's stage-verify-swap; a failed update leaves the working app in place.
- **D-03:** Without a setup window, the consent of D-062 (issue #213: nothing is sent before the user answers) is asked by the Portal on the first launch, before any post, including the privacy policy and the telemetry opt-out the Windows installer shows.
- **D-04:** Every Mach-O in the bundle is signed with a self-generated (self-signed) code-signing certificate, not only ad hoc, so the app's designated requirement stays the same across versions and the macOS privacy grants (system audio recording, Input Monitoring, Accessibility) survive updates. The certificate and its password live in CI secrets and are read from environment variables, never logged (the D-025 rule). Not notarized: Gatekeeper still blocks the first open exactly as for an unsigned app. Amends D-025 (a new `docs/DECISIONS.md` entry). — **Reversibility:** costly — replacing the certificate later (for example with a Developer ID) changes the designated requirement, so every user's privacy grants reset once. Confirmed by the maintainer on 2026-12-17.
- **D-05:** Each release has three macOS packages: universal (arm64 + x86_64), arm64 only, and x86_64 only. Sucrose's own executables are the same universal binaries in all three (D-027); only the engine binaries differ (fat binaries in the universal package, one architecture in the others). An engine with no build for the running architecture (an arm64 package copied to an Intel Mac) is reported like a missing engine (D-027 consequences). Maintainer's reasoning: an informed user picks the smaller package of their architecture, everyone else downloads the universal one. Every engine ships inside every package (D-028; this closes D-028's open macOS packaging item, a new `docs/DECISIONS.md` entry); nothing is fetched at runtime.
- **D-06:** The updater keeps the installed flavor: a universal install updates to the universal package, an arm64 or x86_64 install to the package of the same architecture.
- **D-07:** Uninstall: the Portal settings get an "Uninstall Sucrose" action that stops Sucrose, unregisters the login item, moves `Sucrose.app` to the Trash and asks whether to delete the user data (library, settings). The login item lives inside the app bundle (the macOS 13+ bundled LaunchAgent registration), so dragging the app to the Trash also leaves no orphan login item. The label stays `dev.sucrose.Sucrose` (03-CONTEXT D-08, D-034). Note: today `crates/sucrose-platform/src/autostart.rs` builds a plist for `~/Library/LaunchAgents`; on macOS this moves to the bundled registration. Research verifies that the bundled registration works with the self-signed signature of D-04.
- **D-08:** Engine sources on macOS: libVLC from VideoLAN's official macOS VLC build, CEF from the official CEF builds (macosarm64, macosx64), both SHA256-pinned in `xtask/engines.toml` like the Windows rows. libmpv has no official macOS library build: first look for a maintained, verifiable third-party build (candidates: the libmpv builds IINA uses, Homebrew bottles; research verifies) and pin it by SHA256 as with shinchiro on Windows; if none is trustworthy, build it in CI from pinned sources. The maintainer confirms the chosen source at planning. License texts and the source offer as on Windows (D-028).

### Minimum macOS and permissions (MAC-01, MAC-03, MAC-04)
- **D-09:** Minimum macOS is 14.2 (Sonoma). One system-audio capture path: Core Audio process taps with the "System Audio Recording Only" permission (no screen recording permission, no monthly re-confirmation). The per-process audio state of 14.2 makes "Sound only when other apps are silent" possible (FEATURES row now `?`). The bundled login item of D-07 needs 13+, CEF 156 needs 12+, so both are covered. Macs that stop at macOS 13 (2017 iMac and MacBook Pro) are not supported. A new `docs/DECISIONS.md` entry. — **Reversibility:** costly — going lower later needs a second audio path (ScreenCaptureKit with the screen recording permission) and a non-bundled login item.
- **D-10:** The system audio permission is requested when needed: when a theme whose `SucroseCompatible.json` has `SystemAudio` (legacy `AudioRequired`) starts for the first time. A user who never runs such a theme never sees the prompt. If denied, the page gets silent data (as on Windows when nothing plays) and the Portal shows an "audio permission not granted" note with an "Open System Settings" button.
- **D-11:** Input forwarding on macOS: mouse forwarding is on by default (expected to need no permission; research verifies); keyboard forwarding needs Input Monitoring and asks for it only when the user turns keyboard forwarding on in the settings. The Windows default does not change; the macOS difference is recorded in `docs/FEATURES.md` (Mouse/keyboard forwarding row).
- **D-12:** Now playing (media session): macOS has no public API, and the private MediaRemote framework is closed to third-party apps since 15.4. Use it where it works: directly where the OS allows, on 15.4+ through the known workaround that reads it via an Apple-signed system tool (`/usr/bin/perl`, the mediaremote-adapter approach; research verifies). Sucrose checks at every start whether the path works; when Apple closes it, the media session is reported unsupported through capabilities and the page gets the "nothing playing" value. The data is real, never faked.
- **D-13:** Desktop focus rules ("Sound only when the desktop is focused", "Desktop not focused (Focus)"): the default needs no permission and approximates: the desktop counts as focused when Finder is the frontmost app and no Finder window holds focus (from the permission-free window list). Next to these rules the Portal offers "Grant Accessibility for precise detection"; the prompt appears only when the user presses it. With the permission the detection is exact; without it or after it is revoked the rules keep working with the approximation. Maintainer's words: whoever wants it gives the permission and gets better detection, whoever does not gets the simpler service. The approximation's limits are noted in `docs/FEATURES.md`.
- **D-14:** Remote and Virtual rules: macOS process-name lists for the same kinds of tools as the legacy lists (`Remote.cs`, `Virtual.cs`): AnyDesk, TeamViewer, RustDesk, VNC viewers, Parallels, VMware Fusion, UTM, VirtualBox, the Android emulator and the like, plus detection of an incoming macOS Screen Sharing session (the counterpart of the RDP session; research verifies). The exact lists are shown to the maintainer at planning. Same timing as Windows (5 polls to trigger, 3 to recover; the watcher runs only while a rule is armed, D-008).
- **D-15:** The permission prompt texts (Info.plist usage descriptions) are localized in all 25 languages of the Portal; macOS shows them in the system language (not Sucrose's language setting), English as fallback.
- **D-16:** GPU preference ("high performance", legacy default HighPerformance): honored on dual-GPU Intel Macs (stay on the discrete GPU); on Apple Silicon and single-GPU Macs it is reported through capabilities as not applicable. FEATURES cell changes from ❌. Verification on Intel is limited to CI and code review (D-01).
- **D-17:** BIOS and motherboard system data on macOS are filled with the Mac equivalents (model identifier, firmware version, and the hardware serial number), the same fields as on Windows. The maintainer chose parity with the legacy fields over withholding the serial number (2026-12-17), knowing that any web theme can read it.
- **D-18:** Prompts macOS raises by itself (Local Network when a URL wallpaper opens a LAN address such as a Home Assistant panel; protected folders when the library is moved to Documents, Desktop, Downloads or a removable volume) are not requested ahead of time. Their usage texts are in the 25 languages (D-15); a denial shows a note with "Open System Settings" where the Portal can tell. The default library stays inside the data folder (D-36), where no prompt appears.

### Engines and desktop (MAC-01, MAC-02, MAC-06)
- **D-20:** A fresh macOS install uses the legacy engine defaults (`docs/legacy/engines.md`: `GifEngine=MpvPlayer`, `VideoEngine=MpvPlayer`, `WebEngine`, `UrlEngine` and `YouTubeEngine` = `CefSharp`). AVFoundation (the built-in video player, `NebulaLive`, as Media Foundation on Windows) and WKWebView are built as engines the user can choose (MAC-02). AVFoundation cannot play WebM/VP9; then Sucrose says so and suggests mpv (D-006).
- **D-21:** The legacy engine name `WebViewLive` means the OS's own web view on every OS: WebView2 on Windows, WKWebView on macOS (and WebKitGTK on Linux in Phase 7). No new engine name enters the settings format; the Portal labels the engine "WKWebView" on macOS. Same pattern as `NebulaLive` = the OS's built-in video player. `crates/sucrose-engine/src/choice.rs` (`EngineId::WebView2`) is generalized accordingly. — **Reversibility:** one-way — the name is stored in `Setting/Sucrose.json` (and read from the legacy `Engine.json`); changing its meaning later breaks settings shared between OSes. Confirmed by the maintainer on 2026-12-17. A new `docs/DECISIONS.md` entry.
- **D-22:** WKWebView's known limits against CEF, confirmed with the maintainer as the starting list (research verifies and completes it; the maintainer did not know WKWebView's limits): (1) it is Safari's WebKit: some Chromium-only features (for example Web MIDI) are missing and some CSS and video formats behave differently; (2) "Edit engine arguments" (Chromium switches) means nothing for it, so that setting is hidden or explained while WKWebView is selected; (3) no remote debugging port: developer mode uses Safari's Web Inspector instead; (4) no GPU preference, the pages run in Apple's WebKit processes; (5) no official per-page mute switch, so muting (D-045) is done inside the page. Allow invalid certificates (D-037), the user agent and persistent web data per profile (macOS 14+, D-038, D-040) exist for it.
- **D-23:** "Hide desktop icons" changes macOS's own setting, like the legacy app changes Explorer's setting: Sucrose remembers the user's previous value and restores it when the toggle is turned off, at quit and at uninstall. If the change only takes effect after restarting Finder (its open windows close and come back briefly), this is asked at planning.
- **D-24:** Lock screen on macOS: no live playback is possible, but on macOS 14+ the lock screen shows the desktop picture. The `docs/FEATURES.md` lock screen macOS cell changes from "unsupported (reported)" (Phase 5) to ⚠️ "still picture through the OS desktop picture (DESK-09)". No separate lock screen mechanism; the lock screen card item stays hidden (Phase 5 rule) and the setting shows a short explanation.
- **D-25:** "Set the OS wallpaper from the thumbnail": the previous desktop picture is saved and restored as in the legacy app. When the current picture is of a kind that cannot be restored through public API (Aerial or dynamic wallpapers; research verifies), the Portal warns before the setting is turned on that turning it off may not bring that wallpaper back.
- **D-26:** macOS's "Click wallpaper to reveal desktop" is never changed by Sucrose. When mouse forwarding is on and that macOS setting is "Always", the input setting shows a note explaining that a click on an interactive wallpaper also moves the windows aside, with a button that opens the setting.

### Portal on macOS (MAC-06)
- **D-28:** Application themes on macOS: the library shows them as greyed cards (Use disabled, tooltip "Application wallpapers are not supported on macOS"), so a user with a library copied from Windows does not think the themes vanished; the Store does not list Application themes on macOS; theme creation does not offer the Application type.
- **D-29:** Settings macOS cannot honor (Windows-only startup modes Priority and Scheduler, WebView2 SmartScreen, GPU preference on Apple Silicon, …) stay visible but disabled with the reason in the tooltip, the 03-CONTEXT D-22 rule applied everywhere.
- **D-30:** Window backdrops: Acrylic and Mica are shown with macOS's window blur (GPUI's blurred window background); Tabbed has no counterpart and stays disabled with the reason. Amends 03-CONTEXT D-22 for macOS (it said all three are disabled there). The background image works as on every OS.
- **D-31:** Dock: the service is a menu-bar-only process (no Dock icon). The Portal shows in the Dock and in Cmd+Tab only while its window is open, like the taskbar button on Windows, with the standard app menu (Sucrose > Settings, About, Quit).
- **D-32:** The menu bar icon is a monochrome template image that adapts to a light or dark menu bar (the Brand kit already has a macOS `TrayIconTemplate`). Status and failure reasons go to the tooltip and the menu as on Windows.
- **D-33:** First launch: opening `Sucrose.app` (Applications, Launchpad) starts the service if it is not running (the menu bar icon appears) and opens the Portal; on the first launch the Portal asks the D-03 consent first. Opening the app while the service runs only brings the Portal forward.

### Identity names (one-way, confirmed)
- **D-35:** The bundle identifier is `dev.sucrose.Sucrose`, in the same namespace as the LaunchAgent label confirmed in Phase 3. — **Reversibility:** one-way — macOS privacy grants, the bundled login item and the preferences domain are keyed by it; changing it resets every user's grants and orphans the login item. Confirmed by the maintainer on 2026-12-17.
- **D-36:** The data folder is `~/Library/Application Support/Sucrose`, the macOS config folder and counterpart of `%APPDATA%\Sucrose` (`sucrose_core::paths::data_dir` already resolves `dirs::config_dir()` + `Sucrose`); settings, library (default `<data>/Library` as on Windows), cache and logs live there; `SUCROSE_DATA_DIR` overrides it. — **Reversibility:** one-way — moving user data later needs a migration of every install. Confirmed by the maintainer on 2026-12-17.

### Process steps and multi-rule decisions
- **D-37 [informational]:** The docs change with the code (CLAUDE.md "Keeping the docs true"): new `docs/DECISIONS.md` entries (next free number at execution time; D-069 is the last today) for D-04 (self-signed identity, amends D-025), D-05 and D-08 (macOS engine packaging and sources, closes D-028's open macOS item), D-09 (minimum macOS 14.2) and D-21 (`WebViewLive` = the OS web view); every macOS cell of `docs/FEATURES.md` set from what was learned, including the Architectures table's mac columns for libmpv, libVLC and CEF and the lock screen cell (D-24); macOS numbers in `docs/MEASUREMENTS.md`, labelled with where they were taken (CI runner or the friend's Mac, D-01); `docs/ARCHITECTURE.md` for the macOS process and bundle layout.

### Claude's Discretion
- **D-19:** The Battery saver rule maps to macOS Low Power Mode. If the user turns off "Allow in the Background" for Sucrose in System Settings, the Portal's startup setting shows that state with a button that opens the setting; every denied permission gets the same kind of note and button.
- **D-27:** The wallpaper shows on every Space (virtual desktop) of each monitor, the same picture on all of them; per-Space wallpapers would be a new capability (Deferred). The fullscreen rule works as in the legacy app (the configured action while a fullscreen app runs on that monitor). The wallpaper window takes no clicks, so clicks on the desktop keep reaching Finder (icons, desktop menu, macOS's own reveal-desktop); mouse forwarding to a web wallpaper runs separately.
- **D-34:** Portal details on macOS: shortcuts use Cmd where Windows uses Ctrl; the window uses macOS's own window buttons (`system_window_buttons` is already true in `os_macos.rs`); the system font; the 25 languages and right-to-left layout work as on Windows.
- How the desktop-level surface, Retina scale, fullscreen detection (CGWindowList), power and session events, the bundle layout (CEF helper apps), the IPC socket's per-user protection, the event loop and the menu bar are built is for research and planning, inside the rules above (D-002, D-011, D-039: unsafe only in `sucrose-platform`, `sucrose-sysinfo` and engine crates, each block with `// SAFETY:`).

### Deferred Ideas (OUT OF SCOPE)
- A different wallpaper per Space (virtual desktop) on macOS: a new capability, not a port; a future phase if wanted.
- Apple Developer ID signing and notarization: when an ID exists (D-025); switching from the self-signed certificate resets privacy grants once (D-04).
- A second audio capture path (ScreenCaptureKit) for macOS 13-14.1: only if the minimum version is ever lowered (D-09).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| MAC-01 | macOS platform layer: desktop-level window surface, monitors and DPI, fullscreen detection (CGWindowList), power state and events | "Desktop surface and event loop" (NSWindow at the icon level minus one, canJoinAllSpaces + stationary + ignoresCycle, backingScaleFactor), "Platform trait mapping", D-27 answers, Pitfalls 1, 5, 6, 12; Suggested Rounds A and B |
| MAC-02 | Engines on macOS: WKWebView, CEF, libmpv, libVLC and the AVFoundation built-in video engine | Engine pins (libmpv IINA dylibs v0.42.0, libVLC 3.0.24 dmgs, CEF 156.0.31 macosarm64/macosx64), mpv has no --wid on macOS (render API), WKWebView cannot take https, CEF helper bundles, AVFoundation notes; Rounds A and C |
| MAC-03 | System data, audio capture (ScreenCaptureKit / Core Audio taps, with permission) and the limited media session work on macOS as docs/FEATURES.md allows | Core Audio tap answers (D-09, D-10), mediaremote-adapter (D-12), IOKit/sysctl readers (D-17), input forwarding (D-11), Remote/Virtual lists (D-14), focus rules (D-13); Round D |
| MAC-04 | Tray, LaunchAgent autostart and data under the platform config directory on macOS | tray-icon NSStatusItem reuse (D-32), activation policy switching (D-31), SMAppService.agent answers (D-07, D-19), data folder already resolved (D-36); Rounds B and E |
| MAC-05 | macOS packages and updates as one universal binary (arm64 + x86_64), unsigned until an Apple Developer ID exists (D-025, D-027) | .app layout, self-signed signing (D-04), dmgbuild, lipo, per-arch engine rows, in-place swap and Ed25519 reuse (D-02, D-06), uninstall (D-07); Round E |
| MAC-06 | Every ? in the macOS column of docs/FEATURES.md (including the lock screen) is investigated and set; what macOS cannot do is reported through platform capabilities and hidden or explained in the UI | "FEATURES.md macOS column: every ? and ⚠️ with its answer", Capabilities mapping, UI-SPEC V1..V13 evidence routes; Round F (and the rows closed in B..D) |
</phase_requirements>

## Summary

Phase 6 is a port, not a redesign, and the repository is already shaped for it: every OS feature sits behind the Platform trait and its Capabilities flags, the renderer is a separate process that hosts one engine on one surface, the macOS Platform is a stub that re-exports unsupported.rs, and the CI already builds and tests on a macOS arm64 runner and checks x86_64-apple-darwin. The research found five facts that change how the work must be planned. (1) mpv has no --wid on macOS: its manual lists only X11, win32 and Android, so the libmpv engine on macOS must use the render API with an OpenGL context in a Sucrose-owned view, not the window-embedding path the Windows player uses. (2) WKWebView refuses a scheme handler for https, so the virtual origin https://sucrose.wallpaper.engine/ (D-14) cannot be reproduced; a custom scheme or another origin strategy needs a maintainer decision. (3) sucrose-ipc names its socket through GenericNamespaced, which is "always supported" and resolves to /tmp/<name> on macOS, and Platform::user_key is unsupported there, so the per-user protection the Windows build gets from the pipe DACL does not exist yet. (4) macos-latest is now macOS 26.7.3 arm64 and the hosted images are macOS 15 and 26 only, so the 14.2 minimum cannot be exercised in CI; Intel runners (macos-15-intel, macos-26-intel) do exist, so x86_64 can be tested natively. (5) A desktop-level screenshot on a hosted runner cannot be proven from evidence (permission rows were never confirmed beyond macOS 13), so the first plan of Round A is a CI probe job, and the Portal's screenshots do not depend on it because GPUI can render a window to an image without any permission (Window::render_to_image).

The third-party binaries are all available and verifiable. CEF 156.0.31 macosarm64 and macosx64 minimal builds exist on the Spotify CDN (arm64 archive downloaded and hashed this session; framework layout confirmed). libVLC 3.0.24 ships official arm64, intel64 and universal dmgs with .sha256 and .asc files (arm64 dmg downloaded, hashed, opened with 7z; libvlc.dylib and libvlccore.dylib parsed). For libmpv, IINA's dylib set is the only candidate that matches the engine's needs: a v0.42.0 libmpv built with the cocoa-cb backend and OpenGL, 48 dylibs per flavor in universal, arm64 and x86_64 variants (every dependency @rpath or system, minos 12.0, verified by parsing all 48 files), the same three flavors D-05 asks for; but IINA publishes no versions and no checksums ("latest"), so the pin has to be a mirrored snapshot hashed by us, with the maintainer's confirmation. The media-kit libmpv builds were rejected: they are compiled with cocoa, gl and coreaudio disabled.

**Primary recommendation:** Plan six rounds (A..F). Round A is a production-quality tracer: a CI probe job first, then the macOS EventLoop, per-user IPC socket, one DesktopSurface and the libmpv render-API player, proven end to end through the real service on a macos-latest runner with a Video theme. Everything that needs a human or a real Mac is recorded as a V13 item in one runbook and run once at the end.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Desktop-level window per monitor, Retina scale, Spaces | sucrose-platform (os_macos), renderer process main thread | engines receive an NSView handle | OS code lives only in sucrose-platform and engine crates (D-002); AppKit needs the process main thread |
| Fullscreen, power, session, display events | sucrose-platform EventLoop/LoopSignals | service governor (existing) | Same trait seam as Windows; the governor already consumes LoopEvent |
| Engines (mpv render API, CEF, libVLC, WKWebView, AVFoundation) | engine crates in the renderer process | sucrose-engine choice and availability | Engines load in the renderer only (D-028); the service never loads them |
| System data readers (IOKit, sysctl, Core Audio, adapter) | sucrose-sysinfo (unsafe allowed, D-039) | data hub in the service | Existing provider seam; the Windows readers have macOS siblings |
| Audio spectrum and per-process activity | sucrose-sysinfo (Core Audio taps) | service sound module (D-10, D-09) | Permission-gated; started only when a theme asks (D-008) |
| Menu bar icon | sucrose-platform Tray (tray-icon NSStatusItem) | service tray module | tray-icon is already in Cargo.lock for macOS |
| Start at login | sucrose-platform autostart (SMAppService, user LaunchAgent fallback) | Portal startup row | Bundled registration needs an .app bundle |
| Bundle, signing, dmg, packages | xtask (package, fetch-engines) and release.yml | — | Automation goes into xtask (CLAUDE.md) |
| Update swap and uninstall | sucrose-platform install seam + sucrose-update (Ed25519, reused) | Portal System page | Verification is reused; the .app swap is new |
| Capability-driven UI (disabled rows, notes, greyed cards) | apps/sucrose-portal | Capabilities from the service | D-002, D-28, D-29; no OS code in the Portal |

## Standard Stack

### Core (Rust crates for the macOS target; all behind cfg(target_os = "macos") dependency tables)

| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| objc2 | 0.6.5 | Objective-C runtime bindings | Already in Cargo.lock (0.6.5); tray-icon and gpui-pre-macos' neighbours use it [VERIFIED: Cargo.lock lines 5307-5308] |
| objc2-foundation / objc2-app-kit | 0.3.2 / 0.3.2 | NSWorkspace, NSScreen, NSWindow, NSApplication, NSStatusItem, notifications | Already in Cargo.lock [VERIFIED: Cargo.lock 5332, 5490] |
| objc2-core-foundation, objc2-core-graphics | 0.3.2 | CFRunLoop, CFPreferences, CGWindowList, CGDisplay | Already in Cargo.lock (tray-icon depends on both) [VERIFIED: Cargo.lock 5388, 5401, 8594-8602] |
| objc2-io-kit, objc2-metal, objc2-quartz-core, objc2-core-video | 0.3.2 | IORegistry reads, MTLCopyAllDevices, CALayer, display link | Already in Cargo.lock [VERIFIED: Cargo.lock 5503, 5536, 5563, 5458] |
| block2, dispatch2 | 0.6.2, 0.3.1 | Blocks for notification and Core Audio callbacks, main-queue dispatch | Already in Cargo.lock [VERIFIED: Cargo.lock 851-852, 1805] |
| objc2-core-audio + objc2-core-audio-types | 0.3.2 | AudioHardwareCreateProcessTap, CATapDescription, kAudioProcessPropertyIsRunningOutput | New; the 0.3.2 source defines CATapDescription, AudioHardwareCreateProcessTap and the selector [VERIFIED: crate source AudioHardware.rs lines 1794, 1852, 1768] |
| objc2-service-management | 0.3.2 | SMAppService.agent(plistName:), status, openSystemSettingsLoginItems | New; source defines agentServiceWithPlistName, registerAndReturnError, status, openSystemSettingsLoginItems [VERIFIED: crate source SMAppService.rs 135, 195, 267, 282] |
| objc2-web-kit | 0.3.2 | WKWebView, WKWebsiteDataStore, isInspectable | New; source defines dataStoreForIdentifier, setInspectable, setCustomUserAgent, setAllMediaPlaybackSuspended [VERIFIED: crate source] |
| objc2-av-foundation + objc2-core-media | 0.3.2 | AVPlayer / AVPlayerLayer for the built-in video engine | New [VERIFIED: crates.io API] |
| objc2-application-services | 0.3.2 | AXIsProcessTrusted for D-13's precise path | New [VERIFIED: crates.io API] |
| tray-icon / muda | 0.26.1 / 0.21.2 | Menu bar icon and native menu | Already the Windows tray; the macOS backend is NSStatusItem with objc2 0.6.5 [VERIFIED: Cargo.toml workspace + Cargo.lock 8590-8602] |
| libc | 0.2.191 | sysctlbyname, getpeereid, proc_pidpath | Already in Cargo.lock [VERIFIED: Cargo.lock 4584] |
| interprocess | 2.4.9 | Unix socket with ListenerOptionsExt::mode | Already used; the mode setter exists [VERIFIED: interprocess-2.4.9/src/os/unix/local_socket.rs:45] |

Version note: objc2 0.6.5 and the 0.3.2 framework crates are the current stable releases on crates.io (published 2025-10-04; objc2 2026-10-05) [VERIFIED: crates.io API]. The new framework crates all depend on the same objc2 0.6 and objc2-foundation 0.3 the lock file holds, so no second copy is built. objc2 0.5.3 / objc2-app-kit 0.2.2 in the lock come from gpui-pre-macos' older dependencies; do not depend on them.

### Engine and tool binaries (pinned in xtask/engines.toml, never committed)

| Item | Pin | Source and verification |
|------|-----|-------------------------|
| libmpv (mpv v0.42.0) | IINA dylib set, snapshot dated 2026-11-13, 48 files per flavor: universal, arm64, x86_64 | https://iina.io/dylibs/latest/<flavor>/filelist.txt; mirrored as one archive per flavor and pinned by the SHA256 of that archive (confirmed by the maintainer, 06-CONTEXT D-39) |
| libVLC 3.0.24 | vlc-3.0.24-universal.dmg sha256 2c8e89f7f42e53c2fb0e87b6dfa39b49f1364b25080aaa2e476ac74c0d7beb3c (99,312,422 B); arm64 64a89d93cdd30b0e97131743e246373db82d6826ea882d265d46d74b136da2b7 (56,960,605 B); intel64 1ef6c903e2dc026d4e58ddf7b2a9ed0eb6f8caf80a9a9f46f96490340b962707 (63,465,193 B) | download.videolan.org/vlc/3.0.24/macosx/ with .sha256 and .asc beside each dmg [VERIFIED: directory listing, .sha256 files, HTTP headers; arm64 dmg re-hashed locally] |
| CEF 156.0.31+ge603d97+chromium-156.0.8078.100 | macosarm64 minimal: 134,916,866 B, sha1 7d1d513c779db3829f69a35567f3fd8e641ed5a9, sha256 1bd39ff38db20baa5b52768919d6599aafb4aacbc7fd192458496749a0630ee8; macosx64 minimal: 141,698,452 B, sha1 e52c87e35b44b526268f79f5fe63e2519c0ec6a8 (sha256 to be printed by fetch-engines --print-sha256) | cef-builds.spotifycdn.com index.json (same version string as the Windows pins; the windows64 sha1 in the index equals the one in xtask/engines.toml) [VERIFIED: index.json; arm64 archive downloaded, sha1 matched the index, sha256 computed] |
| mediaremote-adapter v0.9.1 | built from the tagged source with CMake (universal framework); BSD-3-Clause | github.com/ungive/mediaremote-adapter (no release assets) [VERIFIED: gh api: license BSD-3-Clause, v0.9.1 published 2026-11-27, assets empty] |
| dmgbuild | pinned version in CI (pip) | writes the .DS_Store itself, no Finder session [CITED: dmgbuild README as reported by practitioner PRs; license not checked, see Assumptions A9] |
| codesign, lipo, hdiutil, security, plutil, ditto | runner image tools | macOS tools, no install |

### Alternatives Considered

| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| IINA dylibs for libmpv | media-kit/libmpv-darwin-build v0.7.3 (per-arch and universal tarballs with published sha256 digests) | Rejected: its mpv is configured with -Dcocoa=disabled, -Dgl=disabled, -Dcoreaudio=disabled, -Dlibmpv=false (render-only embedded build, no audio output, no gl context) [VERIFIED: nix/packages/mk-pkg-mpv/default.nix DISABLE_ALL_OPTIONS] |
| IINA dylibs | Build libmpv in CI from pinned sources | Correct supply chain, large maintenance (FFmpeg, libplacebo, libass, MoltenVK-free OpenGL path, 40+ dependencies). Fall back to it only if the maintainer rejects the mirrored snapshot. Homebrew bottles were not examined: their install names are /opt/homebrew absolute paths [ASSUMED] |
| tray-icon for the status item | hand-written NSStatusItem with objc2-app-kit | tray-icon already carries the menu model (muda) the service uses on Windows; reuse it |
| dmgbuild | create-dmg / hdiutil + AppleScript | The AppleScript path drives Finder and fails silently on headless runners [CITED: practitioner reports] |
| Core Audio taps | ScreenCaptureKit audio | Deferred by D-09 (needs the screen recording permission) |

**Installation (Cargo.toml, a [target.'cfg(target_os = "macos")'.dependencies] table in sucrose-platform, sucrose-sysinfo and each engine crate; versions in [workspace.dependencies])**

```toml
objc2 = "0.6.5"
objc2-foundation = "0.3.2"
objc2-app-kit = "0.3.2"
objc2-core-audio = "0.3.2"
objc2-core-audio-types = "0.3.2"
objc2-service-management = "0.3.2"
objc2-web-kit = "0.3.2"
objc2-av-foundation = "0.3.2"
objc2-core-media = "0.3.2"
objc2-application-services = "0.3.2"
```

Enable only the Cargo features each call needs (the objc2 crates are feature-gated per class); default-features = false as the workspace does for tray-icon. cargo deny: the objc2 family is Zlib OR Apache-2.0 OR MIT and deny.toml allows Zlib, Apache-2.0 and MIT, so no license change [VERIFIED: deny.toml allow list; license expression ASSUMED from the crates' metadata, see A10].

**Version verification:** every crate row above was read from crates.io and checked with the package legitimacy seam on 2026-12-17 (command in the audit below).

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| objc2-core-audio | crates.io | 1.9 yrs | 1.16M/wk | github.com/madsmtm/objc2 | OK | Approved |
| objc2-core-audio-types | crates.io | 2.0 yrs | 1.17M/wk | github.com/madsmtm/objc2 | OK | Approved |
| objc2-service-management | crates.io | 2.7 yrs | 133K/wk | github.com/madsmtm/objc2 | OK | Approved |
| objc2-web-kit | crates.io | 2.7 yrs | 1.16M/wk | github.com/madsmtm/objc2 | OK | Approved |
| objc2-av-foundation | crates.io | 2.3 yrs | 202K/wk | github.com/madsmtm/objc2 | OK | Approved |
| objc2-core-media | crates.io | 2.0 yrs | 238K/wk | github.com/madsmtm/objc2 | OK | Approved |
| objc2-application-services | crates.io | 1.7 yrs | 33K/wk | github.com/madsmtm/objc2 | OK | Approved |
| objc2-system-configuration | crates.io | 1.9 yrs | 1.84M/wk | github.com/madsmtm/objc2 | OK | Approved (optional) |
| objc2-core-video | crates.io | 2.0 yrs | 737K/wk | github.com/madsmtm/objc2 | OK | Approved (already in lock) |
| objc2-open-gl | crates.io | 1.3 yrs | 2.9K/wk | github.com/madsmtm/objc2 | OK | Approved but not needed: NSOpenGL types come from objc2-app-kit; skip unless a plan proves otherwise |

Command run: node gsd-tools.cjs query package-legitimacy check --ecosystem crates <the ten names> (all verdict OK, no postinstall field for crates).
**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

Package-name provenance: the names were discovered through the objc2 repository's own generated framework list (crates.io API returns madsmtm/objc2 as the repository for each) and the seam returned OK; the crate sources of objc2-core-audio, objc2-service-management and objc2-web-kit were downloaded from static.crates.io and read. The binary engine artifacts are not packages: their pins are verified by SHA256 as the Windows rows are.

## Architecture Patterns

### System Architecture Diagram

```
 user opens Sucrose.app (Finder, Launchpad)            launchd at login (SMAppService agent, or user LaunchAgent fallback)
          │                                                      │
          └───────────────► Contents/MacOS/sucrose ◄─────────────┘
                              (LSUIElement agent, NSApplication on the MAIN thread)
                                  │ single-instance bind: per-user private Unix socket (0700 dir, 0600 socket, peer uid check)
                                  ▼
   ┌──────────────────────── service process ────────────────────────────┐
   │ EventLoop (NSApplication run loop) ── LoopEvent: Wake/Quit/Timer/DisplayChanged/Session/Power/Input │
   │   ├─ Tray (tray-icon, NSStatusItem template icon, muda menu)                                          │
   │   ├─ governor: CGWindowList + isOnActiveSpace → fullscreen per monitor; NSWorkspace sleep/wake; lock;   │
   │   │            Low Power Mode; battery (IOPS); Remote/Virtual watcher (armed only while a rule is on)   │
   │   ├─ data hub: sysctl/IOKit/Metal readers; Core Audio tap (only if a theme has SystemAudio);           │
   │   │            mediaremote-adapter child (only if a page asks for media)                                │
   │   ├─ IPC server ◄──────► sucrose-portal (GPUI, Accessory policy; Regular while its window is open)      │
   │   └─ supervisor: spawns one renderer per monitor (RendererJob = plain child)                            │
   └──────────────────────────────────────────────────────────────────────┘
                                  │ IPC (postcard frames)
                                  ▼
   ┌──────────── renderer process: sucrose --render (main thread = AppKit thread) ───────────────┐
   │ DesktopSurface::attach(rect) → borderless NSWindow per NSScreen                              │
   │   level = desktop-icon level - 1 (probe decides), canJoinAllSpaces|stationary|ignoresCycle,  │
   │   ignoresMouseEvents, backingScaleFactor from the NSScreen; native_handle() = content NSView │
   │ engine on that view:                                                                         │
   │   libmpv  → render API (OpenGL) in a layer-backed NSView, driven by NSView.displayLink       │
   │   libVLC  → libvlc_media_player_set_nsobject(view)                                           │
   │   CEF     → child NSView of the surface, external message pump on the main run loop          │
   │             (helpers: Sucrose Helper*.app in Contents/Frameworks)                            │
   │   WKWebView → subview, custom-scheme page server, WKWebsiteDataStore(forIdentifier:)         │
   │   AVFoundation → AVPlayerLayer                                                               │
   │   built-in GIF → reported NotInThisBuild (mpv plays GIF, choose_engine falls back)           │
   └──────────────────────────────────────────────────────────────────────────────────────────────┘
```

### Recommended Project Structure

```
crates/sucrose-platform/src/
├── os_macos.rs                 # Current + re-exports, mirrors os_windows.rs (today: 31-line stub over unsupported.rs)
└── os_macos/
    ├── event_loop.rs           # NSApplication run loop, LoopProxy (dispatch to main queue), LoopTimers (CFRunLoopTimer), LoopSignals
    ├── surface.rs              # DesktopSurface (NSWindow per NSScreen), hold_frame, set_rect
    ├── display.rs              # monitors(), stable ids (CGDisplayCreateUUIDFromDisplayID), scale, CGDisplay reconfiguration
    ├── foreground.rs           # fullscreen per monitor (CGWindowList + isOnActiveSpace), desktop-focus approximation + AX path
    ├── session.rs              # lock/unlock (distributed notifications), user switch, screen saver, sleep/wake, Low Power Mode
    ├── tray.rs                 # tray-icon wiring (shared logic with os_windows/tray.rs where possible)
    ├── autostart.rs            # SMAppService.agent + user LaunchAgent fallback + status mapping
    ├── raw_input.rs            # NSEvent global monitors (mouse), CGEventTap listen-only (keyboard)
    ├── desktop_icons.rs        # CFPreferences com.apple.finder CreateDesktop + Finder restart (D-23)
    ├── os_wallpaper.rs         # NSWorkspace setDesktopImageURL / desktopImageURL (D-24, D-25)
    ├── install.rs              # .app swap, uninstall, translocation check
    └── user.rs                 # user_key (uid), known_folders, save_dialog (NSSavePanel), open_url, device_names
crates/sucrose-engine-wkwebview/    # new: WKWebView engine (the legacy name WebViewLive, D-21)
crates/sucrose-engine-avfoundation/ # new: built-in video player (NebulaLive on macOS)
crates/sucrose-engine-mpv/src/      # + macos/ render-API player (NSOpenGLContext), same Engine trait
crates/sucrose-engine-cef|vlc/      # cfg(windows) tables become cfg(any(windows, target_os = "macos"))
crates/sucrose-sysinfo/src/macos/   # sysctl, IOKit (Bios/Motherboard), Metal GPU, IOPS battery, coreaudio taps, media adapter client
xtask/src/package_macos.rs          # .app layout, lipo, codesign, dmg; engines.toml gets an os field
```

### Pattern 1: macOS Platform mapping onto the existing seam

**What:** Keep every signature of unsupported.rs and replace the bodies; Capabilities flags turn true only for what a CI run or a documented API supports.
**When to use:** all of MAC-01, MAC-04.
**Mapping** (EventLoop, LoopProxy, LoopTimers, LoopSignals, DesktopSurface, Tray, AppProcess, RendererJob are the types os_macos.rs re-exports today [VERIFIED: crates/sucrose-platform/src/os_macos.rs lines 5-8: "pub use crate::unsupported::{ AppProcess, DesktopSurface, EventLoop, LoopProxy, LoopSignals, LoopTimers, RendererJob, Tray, };"]):

| Seam | macOS implementation | Notes |
|------|----------------------|-------|
| EventLoop::new / run | NSApplication.sharedApplication, run() on the process main thread; the handler closure is invoked from the run loop | The renderer and the service already create the loop on their main thread (apps/sucrose/src/render.rs:169, service.rs:2716) [VERIFIED]. AppKit, WKWebView and CEF all require this thread |
| LoopProxy::wake / quit | dispatch_async onto the main queue (dispatch2) or a CFRunLoopSource + CFRunLoopWakeUp | thread-safe, Clone |
| LoopTimers::set(id, ms) / kill | one CFRunLoopTimer per id on the main run loop | ids and loop timer 11 (cycling) already assume this model |
| LoopSignals::watch_session | NSWorkspace.sessionDidResignActive / DidBecomeActive (user switch) and the distributed notifications com.apple.screenIsLocked / com.apple.screenIsUnlocked (lock) | the two distributed names are undocumented but widely used [CITED: practitioner reports; not Apple-documented, see A4] |
| LoopSignals::watch_power | NSWorkspace.willSleepNotification / didWakeNotification (documented; observers may delay sleep up to 30 s) | [VERIFIED: Apple documentation JSON, willSleepNotification] |
| LoopEvent::DisplayChanged | NSApplication.didChangeScreenParametersNotification, or CGDisplayRegisterReconfigurationCallback (called twice per display, before and after) | both documented [VERIFIED: Apple documentation JSON]; the receiver already debounces |
| LoopEvent::ShellRestarted | no macOS counterpart for the desktop surface (WindowServer owns it); Finder restart (D-23) is not a surface loss | map to nothing; re-apply the window level on Space or screen changes instead |
| register_raw_input(mouse, keyboard) | mouse: NSEvent.addGlobalMonitorForEvents; keyboard: CGEventTapCreate listen-only (Input Monitoring) | see D-11 |
| DesktopSurface::attach(rect) | NSWindow, styleMask borderless, backing buffered, level, collectionBehavior, ignoresMouseEvents | RectPx is physical pixels top-left origin; convert through the NSScreen frame and backingScaleFactor [VERIFIED: appkit/nsscreen/backingscalefactor documents the pixels-per-point factor] |
| native_handle() | the content NSView pointer as u64 | engines cast it back; mpv gets no wid on macOS |
| hold_frame / raise_held_frame | capture the surface into a screen-sized bitmap while Heavy pause holds the last frame | for an OpenGL or Metal layer, read the FBO or use CALayer rendering; see Pitfall 7 |
| Tray::new(ico, tooltip, entries, on_action) | tray-icon TrayIconBuilder with icon_as_template(true) on the main thread | the icon bytes are an ICO on Windows; on macOS pass PNG template bytes (the Brand kit has TrayIconTemplate, D-32) so the parameter needs a per-OS decoding branch in icon.rs |
| RendererJob | plain std Command spawn (what unsupported.rs does) is enough: macOS children are not killed with the parent, so terminate_all must kill by pid; a launchd-managed service gets the child tree from process groups | |
| AppProcess | stays unsupported: embed_application = false (D-28) | the Portal hides Application wallpapers |

**Capabilities that become true in this phase** (flag names read from crates/sucrose-platform/src/lib.rs lines 295-375): desktop_wallpaper, fullscreen_detection, autostart (already true), recycle_bin (already true), system_window_buttons (already true), performance_signals, desktop_icons (D-23), keep_awake (IOPMAssertion), os_wallpaper (D-24/D-25), save_dialog, known_folders, shell_thumbnail (QuickLook/NSImage thumbnail), other_audio_detection (D-09). They stay false: embed_application, gpu_preference (Apple Silicon and single GPU; true only on a dual-GPU Intel Mac), scheduler_startup, priority_startup, lock_screen_live, lock_screen_picture (the Windows account picture; the macOS lock picture is the desktop picture, D-24), audio_session_volume (no per-process volume API on macOS; the page mutes itself, D-22), window_backdrop (decide per D-30: GPUI's blurred background is done by the Portal, not by Platform::set_window_backdrop), hidden_window_start (gpui-pre-macos honors show, but nobody has run it on a Mac: leave false until the real-Mac session).

### Pattern 2: libmpv on macOS through the render API (mpv has no --wid here)

**What:** The mpv manual's --wid entry lists exactly three platforms: "On X11, the ID is interpreted as a Window on X11", "On win32, the ID is interpreted as HWND" and "On Android, the ID is interpreted as android.view.Surface" [VERIFIED: mpv master DOCS/man/options.rst lines 3844-3875, fetched this session]. The Windows Player::open sets wid from the surface handle (crates/sucrose-engine-mpv/src/player.rs:392-396) and cannot be reused. On macOS the supported embedding is the libmpv render API: create the client with vo=libmpv, create an mpv_render_context with MPV_RENDER_API_TYPE_OPENGL (OpenGL context owned by Sucrose, get_proc_address through dlsym on OpenGL.framework), render into the view's framebuffer from a display link, and call mpv_render_context_update on the wakeup callback. IINA's libmpv exports mpv_render_context_create and mpv_render_context_render and carries the cocoa-cb backend and the macos-force-dedicated-gpu option [VERIFIED: strings in the downloaded libmpv.2.dylib v0.42.0; option documented in options.rst:7179-7181].
**Why OpenGL:** the pinned dylib has no macvk (Vulkan) context string [VERIFIED: absent in libmpv.2.dylib]; OpenGL is deprecated since macOS 10.14 and still ships [VERIFIED: Apple documentation JSON, NSOpenGLContext deprecatedAt 10.14 "Please use Metal or MetalKit"]. Treat it as the known risk of this engine and keep the software render API type (MPV_RENDER_API_TYPE_SW) as the CI fallback if a hosted runner cannot create a GL context (the probe checks this).
**Frame pacing:** use NSView.displayLink(target:selector:) (macOS 14.0+) rather than CVDisplayLink (deprecated in macOS 15) [VERIFIED: Apple documentation JSON: displayLink(target:selector:) introducedAt 14.0; CVDisplayLinkCreateWithActiveCGDisplays deprecatedAt 15.0].
**Bindings:** add render.h and render_gl.h to the bindgen run (cargo xtask bindgen-mpv) so sys.rs stays generated; loader names: libmpv.2.dylib next to the other dylibs, never searched in the C# install or in PATH (D-028 rule), absolute path only.
**Example:** see Code Examples, "libmpv render context".

### Pattern 3: CEF on macOS

**What:** the Spotify archive is the same CEF 156.0.31 as the Windows pin. The minimal macosarm64 archive holds Release/Chromium Embedded Framework.framework (the framework binary, Libraries/libcef_sandbox.dylib, libvk_swiftshader.dylib, libvulkan.dylib, vk_swiftshader_icd.json, Resources with the .pak files, icudtl.dat and v8_context_snapshot.arm64.bin) and no helper apps [VERIFIED: tar listing of the downloaded archive]. cef-rs (the Taiizor fork rev 66dbfff9, already pinned) ships the macOS bundling code: build_util::mac::bundle copies the framework into Contents/Frameworks and creates one helper app per type named "<exe> Helper" plus (GPU), (Renderer), (Plugin) and (Alerts); LibraryLoader::new(exe, helper) loads the framework from ../Frameworks for the main executable and ../../.. for a helper; the NSApplication subclass must implement CefAppProtocol (isHandlingSendEvent) [VERIFIED: cef-rs checkout, cef/src/build_util/mac.rs, library_loader.rs, application_mac.rs].
**How it fits:** the existing design (renderer hosts CEF on its surface thread with an external message pump, D-036) maps to the main thread on macOS. The helper executable can be the same sucrose binary copied or hard-linked into each helper app (the Windows design already re-runs sucrose.exe --type=...), each helper app with its own Info.plist (LSUIElement 1, its own bundle id) so no Dock icon appears. The cef Cargo dependency table in sucrose-engine-cef is gated on cfg(all(windows, ...)) (Cargo.toml:21) and must be widened.
**Sandbox:** keep it off (no libcef_sandbox link), as on Windows; the framework's libcef_sandbox.dylib is not loaded [ASSUMED: matches the Windows no-sandbox design; CEF default when the sandbox is not initialized].
**Codecs:** official Spotify CEF builds do not include the proprietary codecs (H.264, AAC) [ASSUMED: CEF General Usage wiki, not re-fetched], so web wallpapers that play H.264 through CEF behave on macOS as they do on Windows; WKWebView plays H.264/HEVC through VideoToolbox. Verify with the first video-in-page test (Round C).

### Pattern 4: WKWebView engine (legacy name WebViewLive, D-21)

**What:** objc2-web-kit WKWebView as a subview of the surface view; one WKWebViewConfiguration per renderer; the shared web core (sucrose-engine-web: js.rs, pages, serve.rs, origin.rs, profile.rs) is reused.
**The headline problem:** WKWebViewConfiguration.setURLSchemeHandler(_:forURLScheme:) "raises an invalidArgumentException" for a scheme WebKit already handles, "such as https" [VERIFIED: Apple documentation JSON, seturlschemehandler(_:forurlscheme:)]. The Windows pages are served from https://sucrose.wallpaper.engine/ through WebView2's virtual host and CEF's scheme handler (D-14), so a WKWebView page cannot get the same origin. Options: (a) a custom scheme such as sucrose-wallpaper://sucrose.wallpaper.engine/ served by a WKURLSchemeHandler (no port opened, but location.origin and secure-context behavior differ from Windows); (b) loadFileURL with read access to the theme folder (opaque origin, fetch to local files blocked); (c) a loopback HTTP server (reaches https-like behavior but opens a port, which D-14 forbids). Recommendation: (a), with the first Round C task a spike that runs a real theme set (fetch, ES modules, WebGL, video with sound, localStorage) through (a) on a hosted runner and reports what breaks; (c) stays the fallback only with the maintainer's consent (Open Questions for the Maintainer, item 3).
**Limits against CEF (D-22, verified and completed):**

| Topic | WKWebView | Evidence |
|-------|-----------|----------|
| Web MIDI | not available in WKWebView or Safari | [CITED: practitioner and compatibility reports; WebKit has not shipped it] |
| Chromium switches / "Edit engine arguments" | not applicable; hide or explain (D-22 item 2) | by construction |
| Web Inspector | isInspectable (macOS 13.3+) then Safari's Develop menu; no remote debugging port | [VERIFIED: Apple documentation JSON, isInspectable introducedAt 13.3 macOS] |
| Persistent profile per Sucrose profile | WKWebsiteDataStore(forIdentifier:) macOS 14.0+ (fits the 14.2 minimum) | [VERIFIED: Apple documentation JSON, introducedAt 14.0] |
| Autoplay with sound | WKWebViewConfiguration.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone ("no user gestures are required"), set before the view is created | [VERIFIED: Apple documentation JSON] |
| Mute / pause | no public per-page mute switch; muting is done in the page by Sucrose's page script (D-045); public pauseAllMediaPlayback and setAllMediaPlaybackSuspended (macOS 12.0+) exist for the Light pause | [VERIFIED: Apple documentation JSON for the two pause calls] |
| Invalid certificates (D-037) | implement the authentication-challenge delegate and accept the server trust; reported to work for self-signed but not for expired or not-yet-valid certificates, and to have regressed on some OS versions | [CITED: practitioner reports; verify on the real Mac] |
| User agent | customUserAgent exists on WKWebView | [VERIFIED: objc2-web-kit source WKWebView.rs:758] |
| Transparent / background color | not needed for a wallpaper; underPageBackgroundColor exists | [VERIFIED: Apple documentation JSON] |
| WebM/VP9, H.265 | WebKit plays VP9 WebM and HEVC on current macOS; AVFoundation (the built-in engine) does not play WebM | [ASSUMED: WebKit release notes not re-fetched; D-006 already records that AVFoundation usually does not play WebM/VP9, docs/DECISIONS.md line 43] |
| GPU choice | Apple's WebKit processes decide; no flag | by construction |

### Pattern 5: AVFoundation built-in video engine

AVPlayer + AVPlayerLayer in a layer-backed view; loop with the end-of-item notification; volume through AVPlayer.volume (which, unlike Windows' session level, is a real per-player volume, so audio_session_volume is not needed). The first-frame report, Heavy pause (shut the player down, keep the last frame) and clock follower rules of D-044 apply unchanged. Files it cannot play (WebM, FFV1) produce the "suggest mpv" message of D-006/D-20.

### Pattern 6: Start at login (D-07, D-19)

**What:** Contents/Library/LaunchAgents/dev.sucrose.Sucrose.plist with Label, BundleProgram Contents/MacOS/sucrose and RunAtLoad; registered with SMAppService.agent(plistName:) (macOS 13.0+); the plist directory and the BundleProgram replacement of Program are as Apple's helper-executables article states [VERIFIED: Apple documentation JSON, updating-helper-executables-from-earlier-versions-of-macos: "Install LaunchAgent property lists in the app bundle in Contents/Library/LaunchAgents ... replace the Program key with the BundleProgram key and make the path relative to the bundle"]. register() bootstraps a LaunchAgent immediately; a status of requiresApproval means the user must allow it in System Settings (also returned when the user revokes it); notFound is "An error occurred and the framework couldn't find this service"; unregister() terminates a running agent [VERIFIED: Apple documentation JSON].
**Self-signed risk:** evidence conflicts (see the D-07 answer): one project reports it works with its self-signed certificate (sfltool dumpbtm shows enabled and allowed), another reports .notFound when its local certificate is not trusted in the keychain and ships a ~/Library/LaunchAgents fallback. A certificate generated in our CI is never trusted on a user's Mac, so the fallback may be the normal path, not the exception. Plan it as a first-class path from the start: status mapping Enabled to entry_present, RequiresApproval to disabled_by_os with the Open System Settings button, NotRegistered to absent, NotFound or a register error to the existing user-plist writer in autostart.rs (label dev.sucrose.Sucrose, written to the home folder; the pure builder launch_agent_plist is already tested on every OS).
**Pitfall coupling:** register() starts the agent at once; a second sucrose start "asks the running service to open the Portal and exits" (docs/ARCHITECTURE.md, Processes). Toggling Normal startup on while the service runs would therefore pop the Portal. Give the agent's start a cheap marker (the parent is launchd, getppid() == 1, or a plist argument) so the second instance exits silently; verify on the real Mac.

### Pattern 7: Core Audio process tap (D-09, D-10)

**What:** AudioHardwareCreateProcessTap (macOS 14.2 introduced) with a CATapDescription (global stereo tap excluding Sucrose's own pids), an aggregate device whose tap list holds the tap's UUID, an IO proc, AudioDeviceStart; teardown in reverse [VERIFIED: Apple documentation JSON, AudioHardwareCreateProcessTap introducedAt 14.2; objc2-core-audio exposes the function and class]. The usage key is NSAudioCaptureUsageDescription in Info.plist [CITED: Apple "Capturing system audio with Core Audio taps" as quoted by search; the page itself is script-rendered and could not be fetched]. Permission is requested by the first start of the aggregate device ("System Audio Recording Only" in System Settings > Privacy & Security).
**Detecting denied:** there is no public preflight API. The Apple-sample-style project AudioCap uses the private TCC framework through dlsym (TCCAccessPreflight and TCCAccessRequest with "kTCCServiceAudioCapture"; result 0 authorized, 1 denied, anything else unknown) [VERIFIED: insidegui/AudioCap source, AudioRecordingPermission.swift]. Recommended: use that SPI behind a symbol check, fall back to a public heuristic (tap delivers only zero samples for N seconds while another process reports kAudioProcessPropertyIsRunningOutput) and treat "unknown" as granted-but-silent. A denied tap returns noErr and delivers silence [CITED: practitioner reports], so the heuristic is the only portable signal.
**Per-process activity ("Sound only when other apps are silent"):** read kAudioHardwarePropertyProcessObjectList, then per process kAudioProcessPropertyPID, kAudioProcessPropertyBundleID and kAudioProcessPropertyIsRunningOutput (also IsRunning and IsRunningInput exist) [VERIFIED: AudioCap CoreAudioUtils.swift lists these selectors; objc2-core-audio defines kAudioProcessPropertyIsRunningOutput = 0x7069726f]. These property reads need no permission [ASSUMED: AudioCap reads them before any tap exists]. Exclude Sucrose's own pids (the existing other_audio_playing(own_root) contract) and the Core Audio daemon.

### Pattern 8: In-place update of the .app (D-02, D-06)

1. The existing updater (sucrose-update) downloads the macOS package with sucrose-http (ureq): files written by our own client carry no com.apple.quarantine attribute [CITED: Sparkle documentation as reported: quarantine is a property of the downloading app; ASSUMED for ureq, verify on the real Mac] and verifies the Ed25519 .sig (D-063: asset name, size, sha256 over fixed text). The sig format needs a macOS arch value and macOS asset names that the legacy C# rule (naming::csharp_pick: a "Contains" match on Sucrose_Bundle_<framework>_<arch>_<version><ext>) never picks; add them to the proven-over-every-order test.
2. Mount the .dmg read-only with hdiutil attach -nobrowse -readonly -noverify -noautoopen -mountpoint <private temp> (our own Ed25519 check replaces the dmg's checksum), ditto the Sucrose.app onto the same volume as the installed app (staging name beside it, same APFS volume so rename is atomic), detach.
3. Verify before swapping: codesign --verify --deep --strict on the staged app, and require its designated requirement to equal the running app's (otherwise a validly signed Sucrose by another identity could replace the app and, with it, the TCC grants).
4. Swap the whole bundle directory (rename old to Sucrose.app.old-<id>, new into place; or renamex_np RENAME_SWAP on APFS), never overwrite files inside the running bundle (the kernel validates code pages against the running binary's signature; in-place file overwrite crashes the app) [ASSUMED: standard Mach-O behavior], relaunch with open, delete the old copy after the new service has run 5 s (the D-066 rule).
5. Refuse and explain when the running bundle's path contains /AppTranslocation/ (the app was opened from the dmg or Downloads without being moved: macOS runs it from a randomized read-only copy) [CITED: practitioner reports on Sparkle and translocation].

### Anti-Patterns to Avoid

- **Setting wid for mpv on macOS:** unsupported by the manual (above). Do not "port" Player::open.
- **GenericNamespaced for the macOS socket:** it is supported everywhere and maps to /tmp/<name> on non-Linux Unix [VERIFIED: interprocess-2.4.9 src/local_socket/name/type.rs lines 100-117], so sucrose-ipc's else branch (the per-user temp folder) never runs on macOS [VERIFIED: crates/sucrose-ipc/src/lib.rs:139-149]. A fixed name in a world-writable folder lets another local user pre-create the socket (the service then reports AlreadyRunning and the Portal talks to the squatter). Use a file path in a private directory.
- **Calling AppKit from the IPC reader thread:** hop through LoopProxy::wake.
- **install_name_tool on vendor dylibs:** it invalidates their signature and our provenance; set the rpath on the executables instead (Pitfall 4).
- **Hardened runtime with a self-signed certificate:** library validation requires a Team ID or an Apple-signed library; a self-signed identity has no Team ID, so it would block the bundled third-party dylibs. Sign without --options runtime (no notarization, so it is not required) [ASSUMED, see A5].
- **Hand-rolled XML plist parsing:** write static plists from pure builders (as launch_agent_plist does), lint with plutil on the runner; read plists with CFPreferences.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Objective-C bindings | raw msg_send for classes the objc2 crates already generate | objc2 0.6.5 + the framework crates above | already in the lock, typed, feature-gated |
| Menu bar icon and native menu | NSStatusItem code | tray-icon 0.26.1 (muda) | the Windows tray already uses it; template flag and PNG decoding exist [VERIFIED: tray-icon macos/mod.rs set_icon_as_template] |
| Dock icon and activation policy of the Portal | NSApp calls in sucrose-portal | gpui-pre-macos Platform::set_activation_policy (ActivationPolicy::Regular / Accessory) | the GPUI platform already switches policy at run time and builds a dock menu [VERIFIED: gpui-pre-macos-0.3.16/src/platform.rs lines 204-214, 655-668] |
| Window blur | NSVisualEffectView | GPUI WindowBackgroundAppearance::Blurred | gpui-pre-macos adds its own BlurredView subclass of NSVisualEffectView [VERIFIED: window.rs:280, 1958-1995] |
| Portal screenshots in CI | screencapture of another process | GPUI Window::render_to_image (test-support; macOS impl exists) | no screen-recording permission, deterministic [VERIFIED: gpui-pre-0.3.16 window.rs:3483-3487, gpui-pre-macos window.rs:2602] |
| Ed25519 and SHA-256 of update packages | new crypto | sucrose-update (ring) | D-063, already tested |
| Disk image window layout | Finder AppleScript | dmgbuild | headless, writes .DS_Store itself |
| Zip/tar of the staged app | custom archive code | ditto for the .app copy; tar/zip crates already in xtask for fetch | symlinks and permissions inside frameworks survive ditto |
| 128-band spectrum | new FFT | the existing sucrose-sysinfo visualizer (realfft) | only the sample source is new |
| Code signing chain | hand-made signature blobs | codesign with a keychain identity | the only supported way |
| Process list | parsing ps output | sysinfo (already a workspace dependency) plus NSWorkspace.runningApplications for bundle ids | no permission needed |

**Key insight:** on macOS most "features" are one public API call each; the cost is in lifecycle (main thread, permissions, bundle layout, signing) and in proving behavior without a Mac, so plans should budget for proof tasks, not for API calls.

## Common Pitfalls

### Pitfall 1: AppKit on the wrong thread
**What goes wrong:** NSWindow, WKWebView, tray-icon and CEF crash or silently do nothing off the main thread.
**Why it happens:** the Windows renderer pumps messages on "the surface thread", and engines were written to be bound to it.
**How to avoid:** on macOS the surface thread is the process main thread; EventLoop::new is called in main(); IPC reader threads post work with LoopProxy::wake. Add a debug assertion helper (MainThreadMarker from objc2) at every public entry.
**Warning signs:** hangs only on macOS, "NSWindow drag regions should only be invalidated on the Main Thread" log lines.

### Pitfall 2: The window level
**What goes wrong:** a window at kCGDesktopWindowLevel renders behind Apple's own wallpaper backdrop on modern macOS, or covers the Finder icons.
**Evidence:** several open-source wallpaper apps use the desktop level with canJoinAllSpaces, stationary, ignoresMouseEvents; one write-up reports the plain desktop level sits behind the static wallpaper and recommends icon level minus one; Finder icons sit at the icon level [CITED: Backimate, macwall, magicwall and a Rust wallpaper write-up, all via search; not Apple documentation]. Apple documents only the constants: CGWindowLevelKey desktopWindow "The level for the desktop" and desktopIconWindow "The level for desktop icons"; CGWindowLevelForKey "is not recommended for use in applications. (This function is provided for application frameworks that create and manage windows, like Cocoa.)" [VERIFIED: Apple documentation JSON].
**How to avoid:** make the level a single constant (icon level minus one), prove it with the probe job's colored-window test on macOS 15 and 26, keep an offset knob for the real-Mac session.

### Pitfall 3: Occlusion throttling
**What goes wrong:** a desktop-level window is covered by every app window; AppKit, WebKit and AVPlayer throttle or pause content for occluded windows, and App Nap can throttle a process with no visible UI.
**How to avoid:** this matches the "pause when covered" intent but must not stop audio or timers the governor relies on: hold an NSProcessInfo activity (userInitiated) while a wallpaper plays; read NSWindow.occlusionState as an input to the Light pause only after measuring. [ASSUMED: general AppKit behavior; verify on the real Mac]

### Pitfall 4: @rpath and signatures of the third-party dylibs
**What goes wrong:** libmpv.2.dylib's dependencies are all @rpath/lib*.dylib and it has no LC_RPATH of its own (every one of the 48 IINA files has an @rpath id and no rpath) [VERIFIED: parsed all 48 Mach-O files, both slices]; a dlopen by absolute path fails to find the siblings unless an rpath exists somewhere in the chain.
**How to avoid:** give sucrose (renderer binary) LC_RPATH entries at build time (a build.rs link arg, -Wl,-rpath,@executable_path/../Frameworks/mpv, and .../vlc/lib) rather than editing the vendor files; re-sign everything with the one certificate at packaging (D-04). The libVLC pair is the same: libvlc.dylib depends on @rpath/libvlccore.dylib, no rpath [VERIFIED: parsed libvlc.5.dylib and libvlccore.9.dylib, arm64 slice]. Plugin discovery: VLC.app keeps plugins in Contents/MacOS/plugins beside lib/ [VERIFIED: dmg listing]; set VLC_PLUGIN_PATH or the --plugin-path argument explicitly from the engine rather than trusting a relative default [ASSUMED].
**Warning signs:** "Library not loaded: @rpath/libavcodec.63.dylib" at engine load; the report must be a NotLoadable availability with a repair hint, not a panic (D-013).

### Pitfall 5: Hosted runners are macOS 15 and 26
**What goes wrong:** every behavior is observed on 26.x (macos-latest = macOS 26.7.3 arm64 [VERIFIED: job log header]); the supported minimum is 14.2, and no hosted image runs it.
**How to avoid:** set MACOSX_DEPLOYMENT_TARGET=14.2 in the CI jobs and xtask package builds so minos is 14.2 (the minos of a build is readable from LC_BUILD_VERSION, as the Mach-O parser used in this research does; Rust's own defaults are lower, see A16) and gate post-14.2 APIs with objc2's availability checks; list what only 14.x can show in the V13 runbook (the friend's Mac decides which OS that is).
**Also:** the hosted arm64 runner has 3 vCPU and 7 GB, the Intel ones 4 vCPU and 14 GB [CITED: docs.github.com hosted runners]; budget the first full build (GPUI plus CEF wrapper) accordingly.

### Pitfall 6: 16-character process names
**What goes wrong:** kinfo_proc p_comm and proc_name truncate (MAXCOMLEN 16 / 32); "Parallels Desktop" does not compare equal.
**How to avoid:** compare against the executable path basename (proc_pidpath, sysinfo) and bundle ids from NSWorkspace.runningApplications, lower-cased, never against p_comm. [ASSUMED: general libproc behavior]

### Pitfall 7: Capturing a GPU layer
**What goes wrong:** hold_frame (Heavy pause) and CI screenshots of an OpenGL or AVPlayerLayer view return black with CALayer.renderInContext or NSView.cacheDisplay.
**How to avoid:** for mpv read the FBO after the last render; for AVPlayer use AVAssetImageGenerator or AVPlayerItemVideoOutput; for the CI proof use the window server capture the probe proves, or the engine's own frame read-back. CGWindowListCreateImage is deprecated and flagged for removal in macOS 15 SDKs [CITED: practitioner reports; the Apple page could not be fetched, so the exact deprecation text is unverified]; ScreenCaptureKit's SCScreenshotManager exists from macOS 14.0 [VERIFIED: Apple documentation JSON] but needs the screen recording permission for other apps' content.

### Pitfall 8: Registering the agent starts a second instance
See Pattern 6 (Pitfall coupling).

### Pitfall 9: The progress of tests that open windows on a runner
The probe may show the hosted runner has a GUI session; tests that need a WindowServer connection must fail loudly when it is missing (a skipped test is a lie), and must not leave windows or processes behind. Use the repository's test-log helper rule (apps/sucrose tests capture tracing only through crate::test_log::with_subscriber, .claude/rules/rust.md).

### Pitfall 10: Permission prompts that block a headless runner
A tap start, a CGEventTap or a screencapture on the hosted image can raise a system dialog that nobody can click (a second screencapture -x in one job raised an unclickable consent dialog on macOS 26 in one public workflow's notes) [CITED: qte77/gha-runner-gui-kit README]. Real tap and event-tap tests are V13 items; CI runs only pure logic and symbol-presence checks for them.

### Pitfall 11: WKWebView origin
See Pattern 4: no https scheme handler.

### Pitfall 12: Universal vs per-arch engine rows
xtask/src/fetch_engines.rs has const ARCHES: [&str; 3] = ["x86_64", "i686", "aarch64"] (line 29) and engines.toml rows keyed by name and arch: x86_64 and aarch64 already mean Windows. The macOS rows need an os field (or arch names such as macos-arm64), and the pins and the host-arch detection must not let a macOS host pick a Windows row. D-05's universal package needs the fat variant of each engine and the per-arch packages the thin ones; for libVLC the three dmgs map one-to-one, for IINA's dylibs the three flavors, for CEF there is no universal archive (macosarm64 and macosx64 only): the universal package's CEF framework binary must be merged with lipo (framework binary, libcef_sandbox, libvk_swiftshader and libvulkan dylibs; the .pak, icudtl.dat and v8 snapshot are shared except v8_context_snapshot.arm64.bin versus the x86_64 name [VERIFIED: arm64 listing; the x86_64 snapshot name ASSUMED]).

### Pitfall 13: Rosetta
An x86_64 package on Apple Silicon runs under Rosetta 2; report capabilities from the architecture the process runs as, and read sysctl.proc_translated to tell the user that the arm64 package is better [ASSUMED]. Rosetta and Intel support: macOS 26 is the last release for Intel Macs [ASSUMED: Apple WWDC25 announcement], so the x86_64 flavor has a bounded future.

### Pitfall 14: Display reconfiguration
Windows move and resize on wake, display add or remove and "Displays have separate Spaces" changes. Re-apply frame and level on didChangeScreenParameters and on NSWorkspace.activeSpaceDidChangeNotification (documented) [VERIFIED: Apple documentation JSON]; keep the 2000 ms + 500 ms debounce of D-11.

## Research Answers by Decision

Each item below answers the question 06-CONTEXT left to research. Tags: [VERIFIED] read or measured this session, [CITED] documented or reported by a named source, [ASSUMED] not verified.

### D-01: desktop screenshot on a GitHub-hosted macOS runner

**What the evidence shows**
- Image facts: the last macos-latest job of this repository ran on image macos-26-arm64 version 20261207.0551.1, macOS 26.7.3 (25G342), provisioned by "Hosted Compute Agent" in "MacCloud" [VERIFIED: job log of run 50091136604]. The documented labels are macos-latest, macos-15, macos-26 (arm64, 3 vCPU, 7 GB) and macos-15-intel, macos-26-intel (4 vCPU, 14 GB) [CITED: docs.github.com hosted runners].
- Screen recording permission: runner-images issue 7818 and discussion 7792 (2023) show that a Screen Recording row could be added to the system TCC.db only where SIP was disabled ("SIP disabled for macOS 13 only"); the issue was closed without a confirmed fix for macOS 12 and says nothing about 14, 15 or 26 [CITED: both threads]. The runner image script of today only touches Accessibility-related files when csrutil reports SIP disabled and never mentions TCC or kTCCService [VERIFIED: configure-machine.sh fetched this session].
- What others got: a public composite action reports that screencapture -x produced screenshots on macos-15 (2026-11-22 run), that a second screencapture -x in the same job raised an unclickable "requesting to bypass the system private window picker" dialog, and that macos-26 is "known broken" [CITED: qte77/gha-runner-gui-kit README]. A GUI session exists in practice (UI tests, simulators and Electron run on these images) but is not documented for our case.
- Metal: an offscreen Metal readback worked on a macos-26 arm64 runner on an "Apple Paravirtual device"; GPU passthrough was declined as "currently impossible due to runners' design" [CITED: Cruel/nt#739, actions/runner-images#7085]. So pixels from a real GPU are not a goal; correctness of layering and geometry is.
- Conclusion: a desktop-level wallpaper window being visible in a window-server screenshot of another process is NOT provable from evidence. What is provable without a Mac: the Portal's own windows through GPUI's offscreen renderer [VERIFIED: gpui-pre-0.3.16 window.rs:3483-3487 (test-support) and the macOS implementation at gpui-pre-macos window.rs:2602], which needs no permission. The workspace already enables gpui with the test-support feature for Portal tests [VERIFIED: Cargo.toml comment on the gpui dependency].

**Smallest CI probe (first task of the first plan; a throwaway, not product code)**
File .github/workflows/macos-probe.yml, triggers: push on develop-rust that changes the file itself (same reason as release.yml: workflow_dispatch only works for a workflow on the default branch, so there is none), matrix os: macos-latest, macos-15, macos-15-intel; permissions contents read; continue-on-error true (a probe, not a gate). Steps (bash unless stated):
1. Facts: sw_vers; uname -m; sysctl hw.model machdep.cpu.brand_string; system_profiler SPDisplaysDataType SPHardwareDataType; stat -f %Su /dev/console; launchctl managername; launchctl print gui/$(id -u) (first 20 lines); pgrep -lf 'WindowServer|Finder|Dock|loginwindow'; csrutil status; defaults read com.apple.WindowManager EnableStandardClickToShowDesktop (may fail); defaults read com.apple.finder CreateDesktop (may fail); sqlite3 on the system and user TCC.db selecting service, client, auth_value for kTCCServiceScreenCapture, kTCCServiceListenEvent, kTCCServiceAccessibility (may fail: record it).
2. xtask/data/macos-probe/DesktopLevel.swift compiled with swiftc (runner has Xcode): for each candidate level (desktop level, icon level minus one, icon level) open one borderless NSWindow per NSScreen filled with a distinct solid color, canJoinAllSpaces|stationary|ignoresCycle, ignoresMouseEvents; wait 2 s; print CGWindowListCopyWindowInfo entries of its own windows (pid, layer, bounds, isOnscreen); run /usr/sbin/screencapture -x -D 1 <file> (exit code, size); read the center pixel of the file; also capture its own window with CGWindowListCreateImage and report whether that works without any permission; print the Metal devices (MTLCopyAllDevices names, isLowPower) and whether NSOpenGLContext creation (hardware and software renderer) succeeds, plus each NSScreen's frame, backingScaleFactor and isOnActiveSpace.
3. Three consecutive screencapture -x runs with their exit codes and a screenshot of the Finder-visible desktop with no probe window (to see whether windows of other apps are captured at all).
4. Upload the PNGs and a JSON summary with if: always(); write a verdict table into GITHUB_STEP_SUMMARY.
**Decision matrix after the probe:** (a) the colored wallpaper window is visible in screencapture output at the icon-level-minus-one level on macOS 15 and 26: V1..V3, V5..V9 stay on GPUI render_to_image, V10 and the wallpaper tracer screenshots come from screencapture, V11 (Finder) from a capture of the mounted image if Finder is capturable; (b) screencapture shows only the desktop, but own-window capture works: the tracer proof is an in-process read-back (hold_frame style), V10 and V11 move to the real-Mac session; (c) neither works or the runner has no WindowServer: every wallpaper-visible check moves to the real-Mac session, and CI proves only IPC, process, engine-start and geometry logs. V4 (window blur over a bright and a dark desktop) and V13 are real-Mac steps in every case.

### D-07: bundled LaunchAgent registration with a self-signed signature

Answered in Pattern 6. Summary: SMAppService.agent(plistName:) is macOS 13.0+, the plist lives in Contents/Library/LaunchAgents and uses BundleProgram [VERIFIED]; status cases and register/unregister semantics [VERIFIED]; the user sees the item in System Settings > General > Login Items and gets a one-time notification, and from macOS 26 is prompted when background tasks stay active after the app quits [CITED: Apple deployment guide, fetched]. Whether a self-signed, non-notarized signature registers cleanly: not provable here. For: a project reports it works and sfltool dumpbtm shows "enabled and allowed" [CITED: ianbleaker/snoozy-scribe PR 92]. Against: SMAppService.mainApp returned .notFound on machines where the local certificate was not trusted, fixed by a user-LaunchAgent fallback [CITED: yuxino/Fuwa#35]; and a notarized Tailscale helper also hit .notFound [CITED: tailscale/tailscale#22166]. Reading the state for D-19: status maps to the table in Pattern 6; sudo sfltool dumpbtm is the diagnostic for the V13 session. Decision for the plan: implement both paths and the fallback as normal behavior; real Mac decides which one real users get.

### D-08: engine sources

**libmpv (confirmed by the maintainer on 2026-12-17, 06-CONTEXT D-39).** Use IINA's dylib set as a mirrored, hashed snapshot.
- Facts [VERIFIED by download and Mach-O parse, 2026-12-17]: https://iina.io/dylibs/latest/{universal,arm64,x86_64}/filelist.txt each list 48 dylibs; files last modified 2026-11-13; universal total 127,817,744 B for 48 files; libmpv.2.dylib universal 9,045,696 B (sha256 b57204fe0fe0a8c3d0b7da703c5000753023a7896f986f4d9e337abc10c1716a), arm64 slice 4,409,024 B, x86_64 slice 4,609,376 B; mpv string v0.42.0 (the Windows pin is v0.42.0-38); id @rpath/libmpv.2.dylib; every third-party dependency is @rpath/<name> and present in the list, the rest are /usr/lib or /System entries (incl. OpenGL, AppKit, CoreAudio, AVFoundation and the Swift runtime in /usr/lib/swift); no LC_RPATH anywhere; LC_BUILD_VERSION minos 12.0, SDK 26.5; contains mpv_render_context_create/render, cocoa-cb, gpu-next, videotoolbox, macos-force-dedicated-gpu; no macvk.
- Provenance caveat [VERIFIED: other/download_libs.sh]: IINA's own script downloads from the unversioned path latest with "no hash or signature verification" and ARCH one of universal, arm64, x86_64. So there is no upstream version or checksum to pin: the pin is the SHA256 of an archive we make of the 48 files and mirror as an asset of a release of this project (the shinchiro rows have the same trust level and note "upstream release disappears after a few weeks"). The xtask side: a new layout = "dylibs" row with the archive's url, sha256, size, the mpv version string, license, and a per-file sha256 manifest inside the archive that fetch-engines re-checks.
- Licenses: IINA is GPL-3.0; the set links GPL libraries (libmpv built gpl, librubberband, libbluray, libaribcaption, libzimg, FFmpeg) next to LGPL, BSD, Apache (OpenSSL 4 as libssl.4/libcrypto.4) and MIT ones. Same stance as D-028 (GPL-2.0-or-later libmpv inside a GPL-3.0-only package); the plan must add a per-library license inventory and a source offer pointing at IINA's build recipes (the iina/homebrew-mpv-iina tap and build scripts named in IINA's README) and the snapshot date [ASSUMED: license of each dylib not individually audited, see A7].
- Alternatives: media-kit (rejected, above); Homebrew bottles (not examined, non-relocatable install names assumed); CI source build (fallback if the maintainer declines the mirror).
**libVLC.** Official macOS dmgs: arm64, intel64 and universal for 3.0.24 with .sha256 and .asc [VERIFIED]. Layout inside VLC.app: Contents/MacOS/lib/libvlc.5.dylib, libvlccore.9.dylib (with unversioned symlinks), Contents/MacOS/plugins/*.dylib, Contents/MacOS/include/vlc/*.h [VERIFIED: 7z listing of the arm64 dmg, HFS image]. libvlc.dylib depends on @rpath/libvlccore.dylib; plugins link @rpath/libvlccore.dylib and carry odd ids (.libs/libavcodec_plugin.dylib) which do not matter for loading; minos 11.0 [VERIFIED: parsed]. fetch-engines needs a dmg reader: 7z (sevenz-rust2 does not read dmg), hdiutil on a macOS host, or a Rust HFS+ reader; since fetch-engines must also work from the Windows maintainer machine for development runs, the simplest uniform choice is to extract the needed files once in CI and publish them as the mirrored archive (same hash discipline), or to run hdiutil only on macOS and pin the extracted tree's manifest. Licenses: libvlc/libvlccore LGPL-2.1+, plugins GPL-2.0+ in the shipped package (the Windows row records license = "GPL-2.0-or-later" the same way). Only the plugin subset Sucrose needs should be shipped (size): the Windows row ships all plugins; decide in Round C.
**CEF.** Pins in Standard Stack; the builds are 156.0.31 like Windows [VERIFIED]. Helper app naming and cef-rs handling in Pattern 3. xtask must extract Release/Chromium Embedded Framework.framework into the bundle with symlinks intact (the tar crate preserves them; the Windows extractor flattens to files, so check) and print the macosx64 sha256 with fetch-engines --print-sha256 at pin time.

### D-09: Core Audio process taps

Answered in Pattern 7. Minimum version 14.2 matches the API's introducedAt [VERIFIED]. objc2-core-audio provides everything but the TCC SPI (dlsym on /System/Library/PrivateFrameworks/TCC.framework). The denied state is detected through the SPI plus the silence heuristic; the Portal note and "Open System Settings" button follow UI-SPEC "Permission note". The permission is requested only when a SystemAudio theme starts the first time (D-10): the service's audio module (D-008) starts the tap at that moment.

### D-11: mouse and keyboard forwarding permissions

Apple's NSEvent.addGlobalMonitorForEvents text: "Key-related events may only be monitored if accessibility is enabled or if your application is trusted for accessibility access"; "Note that your handler will not be called for events that are sent to your own application"; the monitorable event list includes mouse moved, dragged, down, up and scroll [VERIFIED: Apple documentation JSON]. So mouse forwarding needs no permission by the documentation; keyboard monitoring is gated. Newer practice: a listen-only CGEventTap needs the Input Monitoring permission (CGPreflightListenEventAccess / CGRequestListenEventAccess exist in CoreGraphics) rather than Accessibility [CITED: Apple developer forum threads and a measured write-up as found by search; the two CG pages are script-rendered stubs]. Plan: mouse through NSEvent global monitors (no prompt), keyboard through a listen-only CGEventTap created only when the user turns keyboard forwarding on, with CGRequestListenEventAccess at that moment (D-11) and the permission note on denial. Because our wallpaper window has ignoresMouseEvents (D-27), the real clicks reach Finder and the page only gets the forwarded copies. Coordinates: global monitors deliver NSEvent.mouseLocation in screen points with a bottom-left origin; convert to the renderer's top-left physical pixels using the NSScreen frame and backingScaleFactor, and drop events whose point lies on another monitor's slot. Runtime behavior on 14+ is documented, not measured: it is a V13 item (mouse works without any prompt).
Click-wallpaper-to-reveal (D-26): the key is EnableStandardClickToShowDesktop in com.apple.WindowManager, a boolean: true = Always, false = Only in Stage Manager [CITED: Der Flounder and a MacRumors thread, as found by search]; read it with CFPreferencesCopyAppValue (no change, no sandbox) and treat an absent key as Always [ASSUMED default].

### D-12: now playing (media session)

mediaremote-adapter (ungive): BSD-3-Clause, v0.9.1 published 2026-11-27, "last tested" badge for a macOS 27 beta on 2026-09-04, no release assets, 332 stars [VERIFIED: gh api]. It runs /usr/bin/perl with mediaremote-adapter.pl, passing the path of MediaRemoteAdapter.framework (bundled, not linked; built with CMake for x86_64 and arm64) so the framework is loaded into Apple's entitled perl; commands: get, stream (JSON lines on stdout), send, seek, shuffle, repeat, speed; the "test" command takes the bundled MediaRemoteAdapterTestClient and "an exit code of 0 then means the adapter is functional and safe to use" [VERIFIED: README read through gh api]. That is exactly D-12's "check at every start whether the path works". Recommendation: use the adapter on every macOS version (one path, one detector) instead of a direct private-framework call on 14.x; spawn it only when a page asks for the media group (D-008), run test at service start of the module, report media session unsupported through capabilities when it exits non-zero or perl is missing. Risks: it depends on an Apple allowlist for /usr/bin/perl [CITED: practitioner notes]; Apple has deprecated bundled scripting runtimes [ASSUMED]; the API of the adapter "may experience breaking changes across minor revisions" (README), so pin the tag and commit and build in CI (add cmake build to the package job; CMake is on the runner image [ASSUMED]). Data is the real now-playing info (title, artist, album, artwork as base64, durations, state) mapped to the existing media group; nothing is faked when it is off (the page gets the "nothing playing" value).

### D-13: desktop focus without and with Accessibility

- Permission-free: NSWorkspace.frontmostApplication ("the app that receives key events", KVO compliant) [VERIFIED: Apple documentation JSON]; CGWindowListCopyWindowInfo works from any process in the user session, "generating the dictionaries for system windows is a relatively expensive operation" and returns window bounds, ids and layers; the window name (kCGWindowName) is withheld without the screen recording permission and "few applications set the Quartz window name" anyway [VERIFIED: Apple documentation JSON; CITED: practitioner reports that names are withheld and that kCGWindowOwnerName behavior varies by OS version]. Use only owner pid (kCGWindowOwnerPID), layer, bounds and on-screen flag, never the name (T-02-28 already forbids reading titles). Approximation: desktop focused = Finder is frontmost AND no on-screen layer-0 window of Finder's pid exists. It is conservative: with a Finder window open it says "not focused" even when the user clicked the desktop, because macOS raises all Finder windows when Finder activates. Poll at the governor's 1 s tick only while a rule is armed.
- Precise (button "Grant Accessibility for precise detection"): AXIsProcessTrustedWithOptions prompts only when asked; then AXUIElementCreateApplication(finder pid) and read the focused window attribute: none = the desktop has focus. The ApplicationServices pages are script-rendered stubs here, so the API names are [ASSUMED] from general knowledge; objc2-application-services exposes them.
- Fullscreen per monitor (D-27): documented signals are weak (bounds equal to the display bounds, fails on notched displays and auto-hidden menu bars, and a layer-0 filter can catch background processes) [CITED: Apple developer forum threads via search]. Use CGDisplayBounds for the comparison, per display, owner pid not Sucrose, layer 0, and add NSWindow.isOnActiveSpace / occlusionState of Sucrose's own wallpaper window as a second signal: a native fullscreen app lives in its own Space where the desktop window does not appear [ASSUMED: needs the real Mac; candidate improvement, not a requirement].

### D-14: Remote and Virtual lists (exact proposal for the maintainer; every entry [ASSUMED] until checked on a real Mac)

Legacy matches case-insensitively on Process.ProcessName + ".exe" against two lists [VERIFIED: src/Shared/Sucrose.Shared.Space/Helper/Remote.cs and Virtual.cs]. The macOS match is on the executable file name (case-insensitive) or the bundle id of a running app (NSWorkspace.runningApplications needs no permission), never p_comm (Pitfall 6). Same timing as Windows (5 polls to trigger, 3 to recover; the watcher exists only while a rule is armed).

Remote (executable name / bundle id where known):
- AnyDesk: AnyDesk / com.philandro.anydesk. TeamViewer: TeamViewer, TeamViewer_Desktop, TeamViewer_Service / com.teamviewer.TeamViewer. RustDesk: RustDesk / com.carriez.rustdesk. Splashtop: Splashtop Streamer, Splashtop Business. Chrome Remote Desktop: chrome_remote_desktop_host, remoting_me2me_host. RealVNC: VNC Viewer, vncserver. TigerVNC / TightVNC viewers: vncviewer, tightvnc. Microsoft Remote Desktop and Windows App: Microsoft Remote Desktop, Windows App / com.microsoft.rdc.macos. Parallels Client: Parallels Client. Jump Desktop: Jump Desktop, Jump Desktop Connect. ScreenConnect and ConnectWise Control: ScreenConnect Client, connectwisecontrol. LogMeIn: LogMeIn Client, logmein, logmeinrescue. GoToMyPC: gotomypc. Zoho Assist: zohoassist. RemotePC: remotepc. NoMachine: nxplayer, nxserver, nxnode. FreeRDP: xfreerdp. Apple Remote Desktop: ARDAgent, Remote Desktop. Apple Screen Sharing viewer (the mstsc counterpart): Screen Sharing / com.apple.ScreenSharing.
- Incoming macOS Screen Sharing (the counterpart of an RDP session): the daemon screensharingd is running AND an established TCP connection has local port 5900 (outbound sessions, where 5900 is the remote port, must not count); lsof cannot see root's sockets, so read the table with netstat (or sysctl net.inet.tcp.pcblist) [CITED: a public project's detector logic and its follow-up PR, via search]. Poll only while the Remote rule is armed.

Virtual (emulators and virtual machines):
- VMware Fusion: VMware Fusion, vmware-vmx / com.vmware.fusion. Parallels Desktop: Parallels Desktop, prl_client_app, prl_vm_app, prl_disp_service / com.parallels.desktop.console. UTM: UTM, QEMUHelper / com.utmapp.UTM. VirtualBox: VirtualBox, VirtualBoxVM, VBoxHeadless, VBoxSVC / org.virtualbox.app.VirtualBox. QEMU and the Android Emulator: qemu-system-aarch64, qemu-system-x86_64, emulator. Apple Virtualization host processes (Tart, Virtual Buddy, UTM's Apple backend, Docker's VM): com.apple.Virtualization.VirtualMachine. Genymotion: genymotion, Genymotion. BlueStacks: BlueStacks, BlueStacksHelper. NoxPlayer: NoxPlayer. Android Studio's emulator is covered by emulator and the qemu names. (Hyper-V, Windows Sandbox and Sandboxie have no macOS counterpart.)
The maintainer confirmed both lists on 2026-12-17 (06-CONTEXT D-46).

### D-16: dual-GPU Intel Macs

- Apple's QA1734 text: by default creating an OpenGL context (directly or through Core Animation and similar) makes a dual-GPU MacBook Pro switch to the discrete GPU until the app quits; NSSupportsAutomaticGraphicsSwitching in Info.plist lets the app run on the integrated GPU [CITED: Apple QA1734 as quoted by search]. So leaving the key out of Info.plist is the "stay on the discrete GPU" state, which is also the legacy default (GpuPreference default HighPerformance, with Default and PowerSaving as the other values [VERIFIED: crates/sucrose-core/src/settings.rs:94-102]). For Metal the display mux setting does not decide; the app picks a device, and MTLCreateSystemDefaultDevice returns the discrete GPU on such Macs [CITED: a developer report via search]. mpv has its own switch: --macos-force-dedicated-gpu "Deactivates the automatic graphics switching and forces the dedicated GPU" [VERIFIED: options.rst:7179-7181]; CEF/Chromium selects its own adapter (flag names for it not verified here).
- Detection for the capability: gpu_preference is true only when MTLCopyAllDevices returns at least two devices of which one isLowPower and one is not (an Intel Mac with an integrated and a discrete GPU) [ASSUMED API usage; objc2-metal 0.3.2 is in the lock]. Apple Silicon: sysctlbyname hw.optional.arm64 is 1 (also under Rosetta), a single unified-memory device; report not applicable. Verification stays CI plus code review (D-01).

### D-17: model identifier, firmware and serial

Legacy payload keys [VERIFIED: docs/legacy/engines.md lines 313 and 322]: Bios {Name, State, Caption, Version, Description, ReleaseDate, Manufacturer, SerialNumber, CurrentLanguage}; Motherboard {Name, State, Product, Version, Manufacturer}. Mapping (same fields as Windows): Bios.SerialNumber = IOPlatformSerialNumber; Bios.Version and Bios.Caption = the firmware version; Bios.Manufacturer, Motherboard.Manufacturer = Apple Inc.; Motherboard.Product and Motherboard.Name = the model identifier. Sources: sysctl hw.model gives the model identifier; IOPlatformExpertDevice (IOKit) carries model, board-id, IOPlatformSerialNumber and IOPlatformUUID, readable by a normal process with no permission and no prompt; firmware: Intel boot ROM version through IODeviceTree:/rom or system_profiler, Apple Silicon through the firmware-version / system-firmware-version of IODeviceTree:/chosen [CITED: ioreg usage patterns and an identity tool's field map via search; the exact Apple Silicon key names are unverified, A8]. All reads are small IOKit/sysctl calls inside sucrose-sysinfo with // SAFETY comments (objc2-io-kit 0.3.2 is in the lock). A virtual machine can report serial "0" or a hypervisor board-id [CITED], so a runner test asserts only that the model identifier is non-empty.

### D-22: WKWebView limits

Pattern 4 table. The maintainer's starting list is correct and complete except two additions: (6) the https origin cannot be reproduced (item 3 of the maintainer questions); (7) no Chromium command-line or remote-debugging features of any kind, so the developer-mode port and the CDP-based pause of Heavy pages on Windows (D-044) need the WebKit equivalents (Web Inspector via isInspectable; Light pause in the page; Heavy pause by destroying the view and keeping a held frame).

### D-23: hide desktop icons

The macOS switch is the Finder preference CreateDesktop: defaults write com.apple.finder CreateDesktop false followed by killall Finder; every source found pairs the two and none found a way to apply it without restarting Finder (Finder "is already running, so it does not know the rule has changed") [CITED: several how-to sources via search]. **A Finder restart is required.** The open Finder windows close and reopen. Implementation: CFPreferencesCopyAppValue(CreateDesktop, com.apple.finder) to remember the previous value (absent = true), CFPreferencesSetAppValue plus CFPreferencesAppSynchronize to change it, then terminate the Finder process (the system relaunches it) [ASSUMED: no TCC prompt is expected for a same-user preference write and kill; verify in V13]. Alternative that never touches Finder: raise Sucrose's wallpaper window above the icon level so the icons are covered visually while still receiving clicks; this is not a parity feature and is listed only so the maintainer can decline it. UI-SPEC already records "ask every time" if a restart is needed.

### D-24 and D-25: lock screen picture and the OS wallpaper

NSWorkspace.setDesktopImageURL(_:for:options:) and desktopImageURL(for:) exist since macOS 10.6 and must be called on the main thread [VERIFIED: Apple documentation JSON]. On Sonoma and later the lock screen shows the signed-in user's desktop picture, and there is no separate lock-screen image API [CITED: Apple Community reports via search], which supports D-24's "still picture through the OS desktop picture" cell. Caveats found: since Sonoma the call affects the current Space only after the first set converts the wallpaper store to per-Space entries (a macOS 14.1 test with six Spaces); projects work around it by editing ~/Library/Application Support/com.apple.wallpaper/Store/Index.plist and restarting the wallpaper agent [CITED: pnitijarasrat/dotfile#102, xnmp/tauri-explorer#1441 via search]; the fillColor option is ignored on Sonoma [CITED]. For D-25: reading back is public (desktopImageURL(for:)); on macOS before 26 it can return a folder instead of the file [CITED: sindresorhus/macos-wallpaper Wallpaper.swift note that on macOS 26+ "desktopImageURL appears to return proper file paths"]. Which kinds cannot be restored through public API (Aerial and dynamic wallpapers, the Sonoma "landscape/cityscape" screensavers shown as wallpaper) is NOT verified here [ASSUMED]; detection rule for the warning: the returned URL is a directory, has a .heic extension, or lies under /System/Library/Desktop Pictures, /Library/Application Support/com.apple.idleassetsd or the com.apple.wallpaper store; verify in V13. Restore = set the saved URL back for each NSScreen (and the Store plist route is not used: private).

### D-27 and the event model

Window recipe: borderless NSWindow per NSScreen, level icon-level minus one (Pitfall 2), collectionBehavior canJoinAllSpaces ("The window can appear in all spaces"), stationary ("Mission Control doesn't affect the window, so it stays visible and stationary, like the desktop window") and ignoresCycle, ignoresMouseEvents true, no shadow [VERIFIED: Apple documentation JSON for the three behaviors; the recipe is used by several open-source wallpaper apps, CITED]. Retina: size the window in points from the RectPx divided by backingScaleFactor, give engines the backing size [VERIFIED: nsscreen/backingscalefactor]. Events: power (willSleep/didWake), displays (didChangeScreenParameters or the CG callback), Spaces (activeSpaceDidChange) are documented notifications [VERIFIED]; screensDidSleep exists for display sleep [VERIFIED]; lock and unlock are the two undocumented distributed notifications [CITED]; Low Power Mode is ProcessInfo.isLowPowerModeEnabled (macOS 12.0+) with NSProcessInfoPowerStateDidChange [VERIFIED for the property, the notification page returned nothing]. Mapping to the Platform trait is the table in Pattern 1; no change to the trait is required, only new SessionEvent/PowerEvent producers. No new LoopEvent or Capabilities variant is needed for Spaces: the governor re-reads its state on DisplayChanged and on the session and power events, so the enum does not grow.

### D-31 and D-32: agent service, Dock presence, menu bar

LSUIElement true in Info.plist makes both executables agents (no Dock icon, no menu bar of their own). NSApplication.setActivationPolicy(_:) "Attempts to modify the app's activation policy" and can be set to any policy on macOS 10.9+ [VERIFIED: Apple documentation JSON]. gpui-pre-macos implements set_activation_policy(Regular | Accessory) at run time and applies Accessory before the run loop for headless apps [VERIFIED: platform.rs:540-560, 655-668]; the Portal calls Regular when its window opens and Accessory when the last window closes (the service never does: it is the menu-bar-only process). tray-icon's macOS backend creates an NSStatusItem and honors the template flag (set_icon_as_template, NSImage setTemplate) [VERIFIED: tray-icon-0.26.1 src/platform_impl/macos/mod.rs lines 119-142]; the status item must be retained, or the icon vanishes when it is released [VERIFIED: Apple documentation JSON, statusItem(withLength:)]. The standard app menu (Sucrose > Settings, About, Quit, with Quit closing the Portal only) is built by GPUI's menu API in the Portal; the dock menu hook exists in gpui-pre-macos.

### D-02, D-06, D-04: package, update, signing

- .app layout and Info.plist keys: see "Bundle layout" below. dmg: dmgbuild with a committed settings file (window 660 x 440, the background picture of UI-SPEC, two icon positions, an /Applications symlink), run in CI after codesign; hide_extensions stays off (it breaks codesign verification) [CITED: practitioner PRs via search].
- Flavor detection: the updater reads its own bundle's executable architectures at start (the Mach-O header of its own binary: fat with two slices = universal, else the single cpu type) and writes the flavor into the update state; the sig file's arch field carries universal, arm64 or x86_64 (new values; add to the D-063 naming tests).
- Self-signed certificate in CI: generate once, outside CI, with openssl (req -x509, 4096-bit RSA or P-256, -days 36500, extendedKeyUsage = codeSigning, keyUsage digitalSignature), export a PKCS#12 with openssl pkcs12 -export -legacy (macOS security import rejects modern PBE defaults) [CITED: practitioner write-ups via search], store the .p12 and its password as secrets (SUCROSE_MAC_CERT, SUCROSE_MAC_CERT_PASSWORD, read from the environment like the Windows signing, D-025 rule). In the job: security create-keychain, set-keychain-settings, unlock, import with -T /usr/bin/codesign, set-key-partition-list -S apple-tool:,apple: -s, add the keychain to the search list, then codesign --force --timestamp=none --sign <SHA-1 of the cert> on every Mach-O inside out (dylibs, helper executables, helper apps, framework, then the .app). An OpenSSL-made self-signed certificate is not "valid for code signing" in security find-identity -v until a trust setting is added, but codesign can still sign with it (verification, not signing, needs trust) [CITED: practitioner issue via search]; security add-trusted-cert may show an authorization dialog, so sign by hash and do not add trust on the runner. No hardened runtime, no entitlements, no sandbox (see Anti-Patterns): nothing Sucrose does (JIT in CEF's V8, loading third-party dylibs, audio taps) needs an entitlement outside the hardened runtime. The designated requirement of such a signature is identifier "dev.sucrose.Sucrose" and certificate leaf = H"<sha1 of the certificate>"; check it with codesign -d -r- on the runner and fail the package step if it contains cdhash (an ad hoc fallback) [CITED: TCC csreq explanations via search]. TCC keeps grants across updates only while the identifier and the leaf hash are unchanged; a recreated certificate with the same name does not match, so the .p12 must be backed up (the loss would reset every user's grants once, as D-04 records). The generation command and its secret handling are a maintainer step (an .md in docs/RELEASE.md), like the SignPath one.
- Ed25519 reuse and the swap: Pattern 8.

### IPC socket protection

Today: sucrose-ipc builds the name with GenericNamespaced when it is "supported" and the temp-folder path otherwise [VERIFIED: lib.rs:139-149]; interprocess 2.4.9 says GenericNamespaced "is designed to be always supported on all platforms" and resolves to /tmp/ on non-Linux Unices [VERIFIED: type.rs:100-117]. Platform::user_key defaults to Err(PlatformError::Unsupported("user identity")) and os_macos does not override it [VERIFIED: lib.rs:709-712, os_macos.rs]. Fix for macOS (cfg inside sucrose-ipc, no behavior change elsewhere): a directory under the per-user temp folder (std::env::temp_dir() on macOS is $TMPDIR, a per-user 0700 folder under /var/folders; confirm with the real Mac) or under the data folder, created 0700 and checked (owned by the current uid, not group/world-writable, not a symlink) before use; the socket path inside it from the existing endpoint name (with the data-dir hash, so it stays short: sun_path is limited to about 104 bytes on macOS [ASSUMED]); ListenerOptionsExt::mode(0o600) on the listener [VERIFIED: the trait exists, interprocess-2.4.9 src/os/unix/local_socket.rs:45]; after accept and after connect compare the peer's effective uid with getpeereid or LOCAL_PEERCRED and refuse others; user_key = the numeric uid. A stale socket file left by a crash must be detected (connect fails) and replaced under the same single-instance rule.

### Cargo.lock duplicates

Already present (reuse these versions): objc2 0.6.5 (and 0.5.3 for the older gpui-pre-macos neighbours), objc2-app-kit 0.3.2 (and 0.2.2), objc2-foundation 0.3.2 (and 0.2.2), objc2-core-foundation 0.3.2, objc2-core-graphics 0.3.2, objc2-core-text/-core-video/-io-kit/-io-surface/-metal/-quartz-core/-security/-uniform-type-identifiers/-user-notifications 0.3.2, block2 0.5.1 and 0.6.2, dispatch2 0.3.1, core-foundation 0.9.4 and 0.10.1, core-graphics 0.23.2 and 0.24.0, cocoa 0.25.0 (gpui-pre-macos), muda 0.21.2, tray-icon 0.26.1, mach2 0.6.0, png 0.18.1, nix 0.32.0 (macOS and BSDs only, already approved for zip) [VERIFIED: Cargo.lock grep]. New packages are only the seven framework crates in the stack table (plus objc2-core-audio-types); no plist crate is needed (not in the lock: Info.plist is a pure builder).

## FEATURES.md macOS column: every ? and ⚠️ with its answer

The cells below are the ones MAC-06 must set (rows read from docs/FEATURES.md this session; "?" cells at rows 30, 31, 44, 61 and the Architectures rows for libmpv, libVLC and CEF; the ⚠️ and ❌ cells are listed because D-13, D-16, D-24, D-25 and D-11 change them).

| Row (FEATURES.md line) | Today | Proposed result | Basis |
|-----|-----|-----|-----|
| Monitor changes, shell restart recovery (30) | ? | ✅ monitor changes (didChangeScreenParameters, debounced); "shell restart" has no counterpart: Finder restarts do not affect Sucrose's window | D-27 answers; WindowServer owns the surface |
| Hide desktop icons toggle (31) | ? | ⚠️ works through Finder's CreateDesktop preference and requires a Finder restart (confirmation every time) | D-23 answer |
| Set OS wallpaper from thumbnail, disable slideshow (32) | ⚠️ | ⚠️ set/restore through NSWorkspace; applies to the current Space after the first set; Aerial/dynamic restore unproven (warning); no OS slideshow to disable (not a public setting) [ASSUMED] | D-25 answer |
| Lock screen wallpaper (33) | unsupported (reported) | ⚠️ still picture through the OS desktop picture (DESK-09) | D-24 |
| GPU preference (35) | ❌ | ⚠️ honored on dual-GPU Intel Macs (discrete stays), not applicable on Apple Silicon and single-GPU Macs, reported through capabilities | D-16 answer |
| Sound only when the desktop is focused (43), Desktop not focused (55) | ⚠️ | ⚠️ approximation by default, exact with Accessibility | D-13 |
| Sound only when other apps are silent (44) | ? | ✅ on macOS 14.2+ through kAudioProcessPropertyIsRunningOutput per process | D-09 |
| Session lock, sleep, user switch, log out (53) | ⚠️ | ✅ sleep/wake, lock/unlock (undocumented notifications flagged), user switch; no per-session remote event | D-27 |
| Remote desktop, virtual machine / emulator (61) | ? | ✅ with the lists above (tool names) and the incoming Screen Sharing check; lists are macOS-specific | D-14 |
| Battery level, battery saver (60) | ✅ | ✅ battery by IOPSCopyPowerSourcesInfo [ASSUMED API]; saver = Low Power Mode | D-19 |
| System data: BIOS, motherboard (70) | ⚠️ | ✅ with Mac equivalents (model identifier, firmware, serial) | D-17 |
| Audio spectrum (71) | ⚠️ permission | ⚠️ permission ("System Audio Recording Only"), prompted on first SystemAudio theme | D-09, D-10 |
| Now playing (72) | ❌/⚠️ | ⚠️ real data through the adapter where it works, reported unsupported otherwise | D-12 |
| Mouse/keyboard forwarding (73) | ⚠️ | ✅ mouse without permission; keyboard needs Input Monitoring, asked when turned on; default differs from Windows (recorded) | D-11 |
| Application (18) | ❌ | ❌ unchanged, hidden/greyed in the Portal | D-28 |
| Architectures: libmpv, libVLC, CEF mac arm64 and x86_64 (196-198) | ? | libmpv ✅/✅ (IINA flavors), libVLC ✅/✅ (official dmgs), CEF ✅/✅ (Spotify macosarm64, macosx64) once the pins land and a CI load test passes; WebView2 stays ❌; mac "universal binary" row (187) ✅ at Round E | D-08 |
| Startup (146) | ✅ LaunchAgent | ✅ bundled SMAppService with user-plist fallback | D-07 |
| Tray (145) | ✅ | ✅ template NSStatusItem | D-32 |

## Bundle layout and Info.plist (proposal)

```
Sucrose.app/Contents/
  Info.plist                      CFBundleIdentifier dev.sucrose.Sucrose (D-35), CFBundleExecutable sucrose, LSUIElement true,
                                  LSMinimumSystemVersion 14.2, NSAudioCaptureUsageDescription, NSLocalNetworkUsageDescription,
                                  NSDesktopFolderUsageDescription / NSDocumentsFolderUsageDescription / NSDownloadsFolderUsageDescription /
                                  NSRemovableVolumesUsageDescription (D-18), CFBundleIconFile, LSApplicationCategoryType;
                                  NO NSSupportsAutomaticGraphicsSwitching (D-16)
  MacOS/sucrose, sucrose-portal   universal Mach-O (lipo of aarch64-apple-darwin and x86_64-apple-darwin builds), rpath entries for Frameworks
  Frameworks/
    Chromium Embedded Framework.framework/
    Sucrose Helper.app, Sucrose Helper (GPU).app, (Renderer), (Plugin), (Alerts)
    mpv/            libmpv.2.dylib + the 47 other IINA dylibs (flavor-specific slices)
    vlc/lib, vlc/plugins   libvlc.dylib, libvlccore.dylib, plugins
    MediaRemoteAdapter.framework
  Library/LaunchAgents/dev.sucrose.Sucrose.plist     Label, BundleProgram Contents/MacOS/sucrose, RunAtLoad
  Resources/        AppIcon.icns, TrayIconTemplate png, <lang>.lproj/InfoPlist.strings (25 languages, D-15), mediaremote-adapter.pl, licenses/
```

The localized InfoPlist.strings reuse cargo xtask localize's 25 languages; macOS picks them by the system language (D-15). Plist keys and their texts are in UI-SPEC "Info.plist usage descriptions".

## Code Examples

Sketches that show the shape of each seam; names marked [VERIFIED] come from sources opened this session, everything else must be confirmed against the generated bindings when the plan is executed.

### Desktop-level window (objc2-app-kit)

```rust
// Source: Apple documentation (NSWindow.CollectionBehavior: canJoinAllSpaces, stationary, ignoresCycle;
// CGWindowLevelKey.desktopIconWindow) via the Apple documentation JSON, verified this session.
// SAFETY comments belong on every unsafe block; the level number comes from CGWindowLevelForKey.
fn attach(mtm: MainThreadMarker, screen: &NSScreen, rect_points: NSRect) -> Retained<NSWindow> {
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer_screen(
            mtm.alloc(), rect_points, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false, Some(screen))
    };
    window.setLevel(icon_level() - 1);          // icon_level() = CGWindowLevelForKey(desktopIconWindow), one constant
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle);
    window.setIgnoresMouseEvents(true);
    window.setOpaque(true);
    window.setHasShadow(false);
    unsafe { window.setReleasedWhenClosed(false) };
    window.orderFrontRegardless();               // an agent app is never active; do not activate
    window
}
```

### SMAppService (objc2-service-management)

```rust
// Source: objc2-service-management 0.3.2 SMAppService.rs (agentServiceWithPlistName, registerAndReturnError, status,
// openSystemSettingsLoginItems) [VERIFIED]; semantics from the Apple documentation JSON [VERIFIED].
let service = unsafe { SMAppService::agentServiceWithPlistName(ns_string!("dev.sucrose.Sucrose.plist")) };
match unsafe { service.status() } {
    SMAppServiceStatus::Enabled => AutostartState { entry_present: true, ..Default::default() },
    SMAppServiceStatus::RequiresApproval => AutostartState { entry_present: true, disabled_by_os: true, ..Default::default() },
    SMAppServiceStatus::NotRegistered => AutostartState::default(),
    _ /* NotFound or newer */ => fall_back_to_user_launch_agent(),   // the autostart.rs writer, label dev.sucrose.Sucrose
}
// register: unsafe { service.registerAndReturnError() }; on kSMErrorLaunchDeniedByUser show the Open System Settings button
// (SMAppService::openSystemSettingsLoginItems()). unregister() also terminates a running agent: call it last.
```

### Core Audio tap

```rust
// Source: objc2-core-audio 0.3.2 (AudioHardwareCreateProcessTap, CATapDescription, kAudioProcessPropertyIsRunningOutput) [VERIFIED].
// Order (Apple "Capturing system audio with Core Audio taps"): description -> tap -> aggregate device (tap list) -> IO proc -> start.
let desc = CATapDescription::initStereoGlobalTapButExcludeProcesses(alloc, &own_process_objects); // own pids excluded [ASSUMED initializer name]
let mut tap_id = 0;
check(unsafe { AudioHardwareCreateProcessTap(Some(&desc), &mut tap_id) })?;   // returns noErr even when access is denied [CITED]
// build the aggregate-device dictionary with the tap's UUID, AudioHardwareCreateAggregateDevice, AudioDeviceCreateIOProcIDWithBlock,
// AudioDeviceStart (the permission prompt appears here). All-zero samples for N seconds while another process IsRunningOutput => denied.
```

### libmpv render context (shape only)

```rust
// render.h and render_gl.h were not opened this session: regenerate sys.rs with cargo xtask bindgen-mpv and take the parameter
// names from the generated file. Shape: mpv_create -> set vo=libmpv, hwdec=auto-safe -> mpv_initialize ->
// mpv_render_context_create(&ctx, mpv, [API_TYPE "opengl", OPENGL_INIT_PARAMS{get_proc_address}]) ->
// mpv_render_context_set_update_callback(ctx, wake_main_loop) -> on the display link: if the context reports a new frame,
// mpv_render_context_render(ctx, [OPENGL_FBO{fbo, w, h}, FLIP_Y]) inside the view's NSOpenGLContext, then flushBuffer.
// Never call these from the IPC thread; the update callback only posts LoopProxy::wake.
```

### Probe workflow skeleton (first task of Round A)

```yaml
name: macOS probe
on:
  push:
    branches: [develop-rust]
    paths: [".github/workflows/macos-probe.yml", "xtask/data/macos-probe/**"]
permissions: { contents: read }
jobs:
  probe:
    strategy:
      fail-fast: false
      matrix: { os: [macos-latest, macos-15, macos-15-intel] }
    runs-on: ${{ matrix.os }}
    continue-on-error: true
    steps:
      - uses: actions/checkout@v7
      - name: Facts
        run: |
          sw_vers; uname -m; sysctl hw.model machdep.cpu.brand_string
          system_profiler SPDisplaysDataType | head -40
          stat -f %Su /dev/console; launchctl managername; csrutil status || true
          pgrep -lf 'WindowServer|Finder|Dock|loginwindow' || true
      - name: Desktop level and capture
        run: |
          swiftc -O xtask/data/macos-probe/DesktopLevel.swift -o /tmp/probe && /tmp/probe | tee probe.json
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: probe-${{ matrix.os }}
          path: |
            *.png
            probe.json
```

The Swift probe is a throwaway under xtask/data; it is not a test-only flag of the app (the maintainer's rule: no test-only app flags).

### Self-signed identity for CI (shape; confirm on the first run)

```bash
# once, on the maintainer's machine (kept outside the repository; the .p12 and its password are CI secrets):
openssl req -x509 -newkey rsa:4096 -nodes -keyout key.pem -out cert.pem -days 36500 \
  -subj "/CN=Sucrose Self-Signed Code Signing" -addext "keyUsage=critical,digitalSignature" -addext "extendedKeyUsage=critical,codeSigning"
openssl pkcs12 -export -legacy -inkey key.pem -in cert.pem -out sucrose-sign.p12
# in the job (reads SUCROSE_MAC_CERT and SUCROSE_MAC_CERT_PASSWORD from the environment; never echo them):
security create-keychain -p "$KC_PW" build.keychain && security unlock-keychain -p "$KC_PW" build.keychain
security import cert.p12 -k build.keychain -P "$SUCROSE_MAC_CERT_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple: -s -k "$KC_PW" build.keychain
codesign --force --timestamp=none --sign "$CERT_SHA1" --identifier dev.sucrose.Sucrose  <each Mach-O, inside out>  Sucrose.app
codesign --verify --deep --strict Sucrose.app && codesign -d -r- Sucrose.app     # the requirement must name the certificate leaf, not a cdhash
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| CGWindowListCreateImage for screenshots | ScreenCaptureKit (SCScreenshotManager, macOS 14.0+) | CGWindowListCreateImage deprecated around the macOS 15 SDK [CITED, text unverified] | CI and hold_frame must not depend on the old call without a fallback |
| CVDisplayLink | NSView/NSWindow/NSScreen displayLink(target:selector:) (macOS 14.0+) | CVDisplayLink deprecated 15.0 [VERIFIED: Apple documentation JSON] | use the new link, fine with the 14.2 minimum |
| OpenGL via NSOpenGLView | Metal; the pinned mpv has no Metal render API | OpenGL deprecated 10.14 and still shipped [VERIFIED] | the mpv engine carries a deprecation risk |
| SMLoginItemSetEnabled / ~/Library/LaunchAgents scripts | SMAppService (macOS 13.0+) | macOS 13 | D-07 |
| Direct MediaRemote.framework calls | blocked for unentitled apps from macOS 15.4; mediaremote-adapter through /usr/bin/perl | 15.4 | D-12 |
| Screen recording permission for system audio | Core Audio process taps with "System Audio Recording Only" (14.2+) | 14.2 [VERIFIED availability] | D-09 |
| Developer ID + notarization | none yet (D-025) | — | Open Anyway first launch; self-signed identity keeps TCC grants stable (D-04) |
| Control-click to open an unnotarized app | System Settings > Privacy & Security > Open Anyway | macOS 15 [ASSUMED; D-02 already states Open Anyway] | dmg picture text |

**Deprecated/outdated:** the NSOpenGL stack (still shipping), Rosetta 2 (macOS 26 is the last Intel release [ASSUMED]); the kAudioProcessProperty* selectors carry no availability marker in the documentation JSON [VERIFIED: empty platforms list for kAudioProcessPropertyIsRunningOutput other than the OS names].

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | The hosted macOS runner has a logged-in GUI session and a WindowServer so an NSWindow can be created | D-01 | Round A's tracer cannot run on CI; the probe decides |
| A2 | Icon level minus one renders above Apple's static wallpaper and below the Finder icons on macOS 14, 15 and 26 | Pitfall 2 | wallpaper invisible or covering icons; offset knob + V13 |
| A3 | A tap start on a denied permission returns noErr and delivers silence; the TCC SPI preflight (0 granted, 1 denied) works on 14.2 through 26 | Pattern 7 | wrong "granted" or "denied" note; heuristic fallback |
| A4 | com.apple.screenIsLocked / screenIsUnlocked still post on 14.2-26 | Pattern 1 | lock rule never fires |
| A5 | No hardened runtime and no entitlements are needed for CEF, the third-party dylibs, audio taps or SMAppService with a self-signed identity | D-04 | library-validation or JIT failures; add entitlements and re-test |
| A6 | Files written by our HTTP client carry no quarantine attribute, and a Finder-dragged app in /Applications is not translocated | Pattern 8 | updater must clear xattr or refuse; Gatekeeper prompt after update |
| A7 | The IINA dylib set is acceptable under GPL-3.0-only with a per-library license inventory; no library license was individually audited | D-08 | package cannot ship; rebuild or drop libs |
| A8 | Apple Silicon firmware version is readable from IODeviceTree:/chosen without permission | D-17 | field stays empty, cell becomes ⚠️ |
| A9 | dmgbuild's license is permissive (MIT) | Standard Stack | pick another disk-image tool |
| A10 | The objc2 framework crates are licensed Zlib OR Apache-2.0 OR MIT | Standard Stack | cargo deny fails |
| A11 | WebKit plays VP9 WebM and HEVC; CEF's official builds lack H.264 | Pattern 3, 4 | codec notes in the Portal wrong |
| A12 | Aerial and dynamic wallpapers cannot be restored through NSWorkspace; the detection rule in D-25 finds them | D-25 | silent loss of the user's wallpaper, or a needless warning |
| A13 | The 16-character p_comm truncation exists and proc_pidpath works for other users' processes | Pitfall 6 | missed Remote/Virtual detections |
| A14 | Overwriting files inside a running bundle crashes the app, a whole-bundle rename does not | Pattern 8 | swap design too cautious (harmless) or unsafe |
| A15 | A LaunchAgent registered through SMAppService needs no arguments and a getppid() marker keeps the second launch silent | Pattern 6 | the Portal pops open when Normal startup is toggled |
| A16 | Rust's default macOS deployment targets are 11.0 (arm64) and 10.12 (x86_64) | Pitfall 5 | none once MACOSX_DEPLOYMENT_TARGET is set |
| A17 | NSWindow.isOnActiveSpace / occlusionState flags a native fullscreen Space for a canJoinAllSpaces desktop window | D-13 | fullscreen detection stays heuristic |
| A18 | macOS 26 is the last release for Intel Macs | Pitfall 13 | none for the plan |
| A19 | Remote and Virtual process names and bundle ids in the D-14 lists are right | D-14 | missed or false detections; the maintainer checks the lists |
| A20 | CMake is available on the hosted runner image for the mediaremote-adapter build | D-12 | install it with brew in the job |

## Open Questions (RESOLVED)

Technical questions, each with a status line. Every item is RESOLVED for planning: it is either answered or assigned to a named proof route (the Round A probe job, a Round C spike, a Round E package job, or the one real-Mac session of 06-CONTEXT D-38). "OPEN" below means the fact itself is not yet known; the plans carry the proof task and a fallback, so planning is not blocked.

1. **Is a desktop-level window visible to a window-server capture on hosted runners?** Status: OPEN, proof route: the probe job (Round A, first task); fallback matrix in D-01. RESOLVED for planning (proof route named above).
2. **Can an OpenGL context (hardware or the Apple software renderer) be created on a hosted runner (Apple Paravirtual device)?** Status: OPEN, proof route: the probe; fallback MPV_RENDER_API_TYPE_SW for the CI test only. RESOLVED for planning (proof route named above).
3. **Does SMAppService accept a self-signed, non-notarized bundle on a user's Mac?** Status: OPEN, proof route: V13 (sfltool dumpbtm); the design implements both the bundled registration and the user-plist fallback, so the answer changes which path is common, not the plan. RESOLVED for planning (proof route named above).
4. **Which origin do WKWebView pages get?** Status: RESOLVED as a recommendation (custom scheme) with an OPEN verification: the Round C spike. Maintainer confirmation below.
5. **Does icon level minus one sit above Apple's wallpaper and below Finder icons on macOS 14?** Status: OPEN for 14 (V13); 15 and 26 through the probe. RESOLVED for planning (proof route named above).
6. **Can Aerial/dynamic wallpapers be detected and warned about?** Status: OPEN (V13); the detection rule is a proposal. RESOLVED for planning (proof route named above).
7. **Does the TCC SPI preflight work on the friend's macOS version?** Status: OPEN (V13); the heuristic fallback ships regardless. RESOLVED for planning (proof route named above).
8. **Performance of the OpenGL render path against the Windows numbers.** Status: OPEN, measured in Round A on the runner (labelled "CI runner") and once on the real Mac (docs/MEASUREMENTS.md, D-37). RESOLVED for planning (proof route named above).
9. **A universal CEF framework (lipo of the two Spotify archives).** Status: RESOLVED as an approach (the framework binary and the dylibs merge with lipo, the .pak files are shared); verified by the Round E package job.
10. **fetch-engines on a Windows development host cannot mount a dmg.** Status: RESOLVED: CI extracts the VLC dmg once and mirrors the extracted tree as an archive; the row records the archive SHA256 and the dmg's published SHA256 in its notes.
11. **Are the 14.2-only behaviors reachable at all?** Status: RESOLVED as a limit: hosted images are macOS 15 and 26 [CITED: docs.github.com hosted runners; runner-images README], so 14.x behavior is a V13 item on whatever the friend's Mac runs.
12. **GPUI on macOS: hidden_window_start, window blur, traffic-light layout.** Status: OPEN (V4, V13); the render_to_image captures cover layout, not compositor effects. RESOLVED for planning (proof route named above).

## Open Questions for the Maintainer (RESOLVED)

Each item had a recommendation; the maintainer answered all of them on 2026-12-17 (recorded in 06-CONTEXT D-38..D-46).

1. **libmpv source (D-08).** Recommended: mirror IINA's dylib snapshot of 2026-11-13 (three flavors, 48 files each, mpv v0.42.0) as release assets of this project and pin the archives by SHA256, because IINA publishes no versions or checksums and the files sit at an unversioned "latest" URL. Alternative: build libmpv in CI from pinned sources (more work, full provenance). Also decide where the mirror lives (a GitHub release of this repository, or the Sucrose-Brand repository). RESOLVED (06-CONTEXT D-39): IINA snapshot mirrored as release assets of this repository, pinned by SHA256.
2. **Finder restart for Hide desktop icons (D-23).** The research answer: a restart is required; keep the confirmation every time (UI-SPEC decision 3). RESOLVED (06-CONTEXT D-42): restart Finder, confirm every time.
3. **WKWebView page origin (new, from D-22).** WKWebView cannot serve https://sucrose.wallpaper.engine/ (no handler for https). Recommended: a custom scheme with the same host (sucrose-wallpaper://sucrose.wallpaper.engine/), the difference recorded in FEATURES.md (location.origin and secure-context behavior differ from CEF), checked by a Round C spike on real themes. A loopback http server is the alternative and conflicts with D-14 (no local port). RESOLVED (06-CONTEXT D-41): custom scheme sucrose-wallpaper://sucrose.wallpaper.engine/, Round C spike first.
4. **Remote and Virtual process lists (D-14).** The exact lists are under "D-14" above; confirm or edit before Round D plans. RESOLVED (06-CONTEXT D-46): lists confirmed as proposed.
5. **Media session path (D-12).** D-12 says "directly where the OS allows, on 15.4+ through the adapter". The adapter works on all versions and has its own test command; recommended: use the adapter on every macOS version (one code path, one detector). RESOLVED (06-CONTEXT D-43): the adapter on every macOS version.
6. **Signing options (D-04).** Recommended: no hardened runtime, no entitlements, no sandbox (the bundle is not notarized and the self-signed identity has no Team ID). RESOLVED (06-CONTEXT D-44): no hardened runtime, no entitlements, no sandbox.
7. **Built-in GIF renderer on macOS.** MAC-02 lists five engines and no GIF renderer; recommended: report the built-in GIF engine as not in this build on macOS (mpv is the GIF default, D-20, and the choice falls back to mpv, libVLC or a web page). RESOLVED (06-CONTEXT D-45), against the recommendation: the maintainer chose a macOS presenter for the built-in GIF renderer (Core Animation, shared decoder), planned in Round C.
8. **Real-Mac session.** Ask the friend which macOS version the Mac runs (a 14.x Mac covers the minimum, a 26 Mac only repeats CI) and plan the single session after Round F, with one early checkpoint only if the probe shows the desktop window cannot be proven. RESOLVED (06-CONTEXT D-38): one session after Round F, an earlier one only if the probe cannot prove the desktop window; the friend is asked for the macOS version before Round F.
9. **Intel CI leg.** Add macos-15-intel (and optionally macos-26-intel) to rust.yml so the x86_64 flavor runs its tests natively (D-01 "x86_64 as far as a runner allows"); cost: one more job per push. RESOLVED (06-CONTEXT D-40): both macos-15-intel and macos-26-intel legs.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| A real Mac | V13 checks, real permissions, GPU behavior | no (the friend's Apple Silicon Mac, one batched session, D-01) | — | requirement stays "unproven" in VERIFICATION, never passed |
| macOS CI runner (arm64) | every macOS compile, test and tracer proof | yes: macos-latest = macOS 26.7.3 arm64, image 20261207.0551.1; macos-15 also exists | 26.7.3 | — |
| macOS CI runner (Intel) | native x86_64 tests | yes as a label (macos-15-intel, macos-26-intel); not yet in rust.yml | — | cargo check --target x86_64-apple-darwin (exists) |
| macOS 14.x runner | the 14.2 minimum | no hosted image (only 15 and 26) | — | real-Mac session; deployment target 14.2 plus availability checks |
| Windows host cargo (WSL wrapper) | local gates of pure code (geometry, plist builders, update swap logic on temp dirs) | yes | cargo 1.100.1 | — |
| Docker (rust image) on the maintainer PC | Linux container cross-clippy for the macOS target (about 14 crates; sucrose, sucrose-portal and xtask need the Apple SDK and stay CI-only) | yes | Docker 29.10.2 | CI only |
| 7z, curl, gh, python3 (this research host) | reading dmgs, Apple documentation JSON, run logs | yes | 7z present | — |
| Apple SDK, swiftc, codesign, hdiutil, lipo, security, plutil, sfltool | packaging and probes | only on macOS runners | image tools | none locally |
| CMake | mediaremote-adapter build, cef-dll-sys wrapper | on the hosted macOS images [ASSUMED]; Ninja for CEF is already required on Windows jobs | — | brew install in the job |
| dmgbuild (pip) | the .dmg | installed in the package job | pinned | hdiutil without layout (plain image) |

**Missing dependencies with no fallback:** a real Mac for V13 (accepted by D-01).
**Missing dependencies with fallback:** the 14.x runner (V13), Intel runner in rust.yml (add leg or cargo check).

## Validation Architecture

Nyquist validation is enabled (workflow.nyquist_validation is true in .planning/config.json).

### Test Framework

| Property | Value |
|----------|-------|
| Framework | cargo test (Rust 1.100.1, edition 2024), GPUI test context (gpui with test-support) for Portal captures, tracing capture through crate::test_log::with_subscriber in apps/sucrose |
| Config file | workspace Cargo.toml; .github/workflows/rust.yml (macos-latest leg and the x86_64-apple-darwin check); new: macos-probe.yml and an Intel leg |
| Quick run command | cargo test -p <crate> on the Windows host for pure code; Docker: cargo clippy -p <crate> --target aarch64-apple-darwin --all-targets -- -D warnings for the crates the container can reach |
| Full suite command | cargo xtask ci locally (fmt, clippy, test: Windows only for the Windows-gated parts); the CI macOS job runs cargo clippy --workspace --all-targets and cargo test --workspace |

### Where each check runs

| Place | What it proves | What it cannot prove |
|-------|----------------|----------------------|
| Windows local gate | pure logic compiled on every OS: geometry/scale conversion, tray entry structure, plist and InfoPlist.strings builders, Remote/Virtual matchers over a process list, fullscreen decision over a window list, update swap rules on temp folders, sig naming tests, capability-to-UI mapping, FEATURES.md macOS-column scan | any objc2 call (it is cfg-gated away) |
| Linux container cross-clippy | the macOS-gated code type-checks and lints for aarch64-apple-darwin and x86_64-apple-darwin on the reachable crates | linking, runtime, the three Apple-SDK crates |
| macOS CI runner (arm64, macOS 26) | build, clippy, tests including objc2 calls: monitors, window creation (if the probe shows a WindowServer), tray creation, sysctl/IOKit reads, dylib load of libmpv/libvlc/CEF, engine start against a fixture, IPC socket permissions and peer-uid refusal, package build, codesign verify and requirement check, dmg create/attach/copy/detach, update swap on a real bundle, GPUI render_to_image captures of the Portal | permission prompts, macOS 14, real GPU, Apple's wallpaper compositing at the desktop level (unless the probe says yes) |
| macOS CI runner (Intel) | native x86_64 slices of the above | same |
| Real Mac (one session) | V4, V13: audio tap prompt, Input Monitoring, Accessibility, SMAppService approval, Finder restart for icons, Aerial warning, Local Network, TCC persistence across an update, Open Anyway first launch, window level on the real wallpaper, media session | Intel (D-01) |

### Phase Requirements to Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| MAC-01 | scale/rect conversion, stable monitor id, fullscreen decision, debounce | unit (all OS) | cargo test -p sucrose-platform geometry | existing geometry.rs; new macOS tests Wave 0 |
| MAC-01 | desktop window exists on every NSScreen, level, collection behavior, Retina size | macOS runner integration | cargo test -p sucrose-platform --test macos_surface (name proposed) | Wave 0 (new) |
| MAC-01 | tracer: service + renderer + libmpv plays a Video fixture, renderer reports Playing | macOS runner integration | cargo test -p sucrose --test macos_tracer (proposed) | Wave 0 (new; needs a video fixture, see gaps) |
| MAC-02 | engine availability for mpv, VLC, CEF (installed / missing / wrong architecture) | unit + runner | cargo test -p sucrose-engine choice; runner load tests per engine crate | choice.rs tests exist; engine load tests new |
| MAC-02 | WKWebView page loads a theme through the origin strategy; AVFoundation plays H.264 | macOS runner | per-crate tests | Wave 0 (new) |
| MAC-03 | sysctl/IOKit readers fill the Bios/Motherboard keys; battery; GPU list | macOS runner | cargo test -p sucrose-sysinfo | Wave 0 (new macOS module tests) |
| MAC-03 | spectrum math reused; tap lifecycle code compiles; permission note states | unit + GPUI capture | cargo test -p sucrose-sysinfo visualizer; Portal tests | visualizer exists |
| MAC-03 | adapter "test" exit code gates the media session; bundled perl path | macOS runner | cargo test with the built adapter | Wave 0 (new) |
| MAC-04 | tray entries build on macOS; status item created | macOS runner | cargo test -p sucrose-platform tray | Wave 0 |
| MAC-04 | status mapping (Enabled, RequiresApproval, NotRegistered, NotFound) and plist text | unit (all OS) | cargo test -p sucrose-platform autostart | autostart.rs tests exist; mapping Wave 0 |
| MAC-05 | bundle layout, rpaths, deployment target, codesign requirement is not a cdhash, dmg attach and copy | macOS runner via cargo xtask package --os macos then xtask verify-package | cargo xtask verify-package (extended) | Wave 0 (new) |
| MAC-05 | Ed25519 + naming + swap + translocation refusal + failure keeps the old app | unit (all OS) + runner | cargo test -p sucrose-update; -p sucrose-platform install | partly existing |
| MAC-06 | no ? left in the macOS column; every unsupported capability has a UI note | unit scan + GPUI capture | cargo test -p xtask features_macos (proposed); Portal capability tests | Wave 0 (new test) |

### Sampling Rate

- **Per task commit:** the crate's cargo test on the Windows host plus the container cross-clippy for the macOS target.
- **Per wave merge:** push and read the macOS arm64 job (and the Intel leg once it exists); do not dispatch workflows by hand.
- **Phase gate:** full workspace green on every CI leg, the macOS packages built and verified on the runner, then the single real-Mac session before /gsd-verify-work; V13 items not run stay "unproven" (Phase 5 precedent).

### Wave 0 Gaps

- [ ] .github/workflows/macos-probe.yml and xtask/data/macos-probe/DesktopLevel.swift (D-01).
- [ ] macOS video fixture: the tests that read the tone video are Windows-only today (rust.yml makes it on Windows legs); the macOS leg needs a fixture route (synth-library --video-file with a committed or CI-made file; ffmpeg is not guaranteed on the image) before the tracer test.
- [ ] rust.yml: MACOSX_DEPLOYMENT_TARGET=14.2 env, an Intel leg (macos-15-intel), the tracer test step.
- [ ] xtask engines.toml os dimension and macOS rows; fetch-engines dylib/dmg/framework layouts.
- [ ] A macOS test helper that fails loudly when no WindowServer session exists (never silently skips).
- [ ] Docs: new DECISIONS entries (next free number after D-069) and FEATURES cells at the end of each round (D-37).

## Security Domain

security_enforcement is true and security_asvs_level is 1 in .planning/config.json; the block threshold is high.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | local single-user product |
| V3 Session Management | no | — |
| V4 Access Control | yes | per-user 0700 socket directory, 0600 socket, peer-uid check (getpeereid), uid as user_key; the Portal and renderers authenticate only by being the same user, as on Windows |
| V5 Input Validation | yes | existing IPC frame and path validators (sucrose-ipc, origin resolver); new: plist text builder escaping (xml_escape exists), .dmg and .app paths from the update flow validated before use, mediaremote-adapter JSON lines parsed with serde and size-capped |
| V6 Cryptography | yes | Ed25519 and SHA-256 through sucrose-update (ring); the self-signed code identity through codesign only; never a hand-made signature |
| V10 Malicious Code / V14 Configuration | yes | no hardened runtime by choice (documented), no sandbox; third-party dylibs pinned by SHA256 and re-signed; rpaths limited to the bundle; no DYLD_ environment use |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Socket squatting in a world-writable /tmp | Spoofing, Elevation | private directory, mode checks, peer uid check (Anti-Patterns) |
| Update replaced by a validly signed app of another identity | Tampering | verify Ed25519 first, then require the staged app's designated requirement equal to the running one |
| Downgrade or replay of an older package | Tampering | the existing update version rules; add the macOS arch to the sig naming tests |
| Dylib planting through @rpath | Tampering | rpaths only inside the bundle, every Mach-O re-signed with one identity, fetch-engines hash check, no PATH search |
| Abuse of /usr/bin/perl invocation | Elevation | absolute path, fixed argv, script and framework taken from the bundle, never from settings or IPC |
| Private SPI breakage (TCC preflight, MediaRemote) | Denial of service | symbol checks, fail closed to "unsupported/unknown", never block startup |
| Finder preference and kill (D-23) | Tampering | absolute paths, same-user only, previous value remembered and restored at toggle-off, quit and uninstall |
| Hardware serial exposed to any web theme (D-17) | Information disclosure | accepted by the maintainer on 2026-12-17 (recorded in D-17); document in FEATURES.md |
| Quarantine-evading update | Tampering | files come from our own verified download; refuse translocated bundles |
| TCC grant loss through a changed signing identity | Denial of service | one certificate across releases, backed up; the requirement check in the package step |

## Suggested Planning Rounds

Phase 4 and Phase 5 were planned in rounds because later plans must cite real symbols from earlier rounds; the same applies here (the macOS surface, the loop and the engine seam are cited by every later plan). Each round is planned only after the previous one executed. Round A is the Mode: mvp tracer.

| Round | Scope | Requirement IDs | Depends on | Real-Mac (V13) items it adds |
|-------|-------|-----------------|------------|------------------------------|
| A: tracer | (1) macos-probe.yml and the Swift probe, read the verdict, record which checks move to the real Mac; (2) rust.yml: deployment target 14.2, Intel leg decision; (3) xtask engines.toml os dimension and the libmpv macOS row (mirrored IINA snapshot) with fetch-engines; (4) sucrose-platform os_macos split: user_key (uid), private IPC socket and peer check in sucrose-ipc, EventLoop/LoopProxy/LoopTimers on NSApplication, monitors() with stable ids and scale, DesktopSurface::attach/set_rect for one monitor, capabilities desktop_wallpaper; (5) sucrose-engine-mpv macOS render-API player (new bindings for render.h), dylib loading with rpath; (6) macOS Video fixture route; (7) the end-to-end CI test: real service starts a renderer which plays a Video theme on the desktop of one monitor of the runner, the Playing report arrives, the window list shows the surface at the expected level, a screenshot artifact per the probe verdict is attached for the maintainer; (8) docs: DECISIONS entries for D-04/D-05/D-08/D-09/D-21 as soon as their code lands, FEATURES cells for libmpv rows | MAC-01 partly (surface, monitor, scale, one monitor), MAC-02 partly (libmpv); completes none | none | none required; the probe may add an early checkpoint |
| B: desktop behavior, menu bar, login, bundle skeleton | all monitors and Spaces, hot-plug, Retina on mixed scales, fullscreen per monitor, power/session events, Low Power Mode, battery, keep awake, desktop icons (D-23), OS wallpaper set/restore (D-24, D-25), GPU capability (D-16), tray with the template icon and activation policies (D-31, D-32), Normal startup through SMAppService with fallback (D-07, D-19), save dialog, known folders, shell thumbnail, device names, the dev .app bundle builder in xtask (Info.plist, LSUIElement, LaunchAgent plist), Portal rows that depend on these capabilities | MAC-01 complete, MAC-04 complete | A | SMAppService approval and fallback, Finder restart, Aerial warning, window level, fullscreen per monitor, lock/unlock notifications |
| C: engines | CEF (pins, helper apps, loader, CefAppProtocol, external pump), libVLC (pins from the dmgs, plugin path, set_nsobject), WKWebView engine (origin spike first, then pages, profiles, inspector, mute in page, certificates), AVFoundation built-in player, choice.rs and settings: WebViewLive means the OS web view (D-21, one-way), availability for the wrong architecture (D-05), built-in GIF reported not in this build, Portal engine labels and notes (UI-SPEC V5) | MAC-02 complete | A, B (bundle skeleton for CEF helpers) | WKWebView/CEF/AVFoundation on a real GPU, codec notes |
| D: system data, audio, input, rules | sysinfo macOS readers (CPU, memory, GPU, network, storage, battery, Date, Bios/Motherboard), Core Audio tap + spectrum + permission states (D-09, D-10), per-process audio for the silent rule, mediaremote-adapter module (D-12), mouse and keyboard forwarding (D-11, D-26 note), desktop focus rules (D-13), Remote/Virtual rules with the maintainer's lists (D-14), Local Network and protected-folder notes (D-18), the permission-note component and its seven causes | MAC-03 complete (with C for web pages receiving data) | A, B, C | tap prompt and denial, Input Monitoring, Accessibility, adapter on the real OS, Screen Sharing detection |
| E: packages, signing, update, uninstall, consent | xtask package --os macos: lipo universal, per-arch engine selection (D-05), bundle with all engines, Info.plist localization (D-15), self-signed signing and requirement check (D-04), dmgbuild picture (D-02), release.yml macOS jobs and update metadata (sig arch values, asset names), in-place update with flavor (D-06), uninstall action (D-07), first-launch consent (D-03, D-33), docs/RELEASE.md steps for the certificate | MAC-05 complete | A..D | Open Anyway first launch, update in place with TCC persistence, Trash uninstall, dmg Finder window (V11) |
| F: Portal on macOS and closure | window chrome, Dock policy, app menu, shortcuts (D-31, D-34), blur backdrops (D-30), Application cards and Store/Create rules (D-28), disabled settings with reasons (D-29), the remaining UI-SPEC captures V1..V12 through render_to_image, every FEATURES.md macOS cell set (MAC-06 scan test), MEASUREMENTS numbers labelled by place, ARCHITECTURE.md macOS layout, the real-Mac runbook and then the one batched session | MAC-06 complete; closes the others' V13 | A..E | the whole V13 list in one session (plain Turkish runbook inside the question) |

Maintainer answers (2026-12-17, 06-CONTEXT D-38..D-46): the round split is accepted; Round C also gets the macOS presenter of the built-in GIF renderer (D-45); CI gets both Intel legs (D-40).

Round A's first task is the probe; the rest of Round A is planned after its verdict only where it changes proof routes (the code plans do not depend on it). Parallelism inside a round: plans on different crates (platform, engine-mpv, xtask, ipc) can run in parallel waves; the tracer test is the last plan.

## Project Constraints (from CLAUDE.md)

- Parity (non-negotiable 1): every C# feature stays tracked in docs/FEATURES.md; no silent drops; behavior changes recorded there (D-11 forwarding default, D-17 serial, WKWebView origin).
- Compatibility D-007: themes and the web JS API unchanged; legacy settings migrated; prove by fixture tests (WKWebView must pass the same page tests).
- No web runtime in the core (D-004): UI is GPUI; engines are bundled and hash-pinned by fetch-engines (D-028, D-013); WebView2 stays user-installed (not applicable on macOS).
- Cross-platform (D-002): OS code only in sucrose-platform and engine crates; unsupported things via capabilities, never faked; CI builds Windows, macOS and Linux.
- unsafe isolated (D-011, D-039): only sucrose-platform, sucrose-sysinfo, engine/FFI crates; each block with a SAFETY comment; the new sucrose-engine-wkwebview and -avfoundation crates may opt out of the unsafe_code deny like the other engine crates.
- Low resource use: optional modules (tap, adapter, watcher, tray) start only when enabled (D-008); measure user-visible changes on a release build and record in docs/MEASUREMENTS.md with the place labelled.
- Decisions written down: new DECISIONS entries after D-069; do not reopen Accepted entries.
- Conventions: Rust edition 2024, rustfmt and clippy -D warnings, English code and docs, LF everywhere (D-051), no /mnt paths and no symlinks in committed files, automation in xtask (no shell or PowerShell scripts).
- Environment: the Windows cargo wrapper builds Windows binaries only; macOS code runs only on CI; GUI runs set SUCROSE_DATA_DIR to a scratch folder; no test-only app flags (maintainer memory); never print the signing secrets.
- Git/GSD: no pushes or workflow dispatches by this research; GSD workflows may commit planning files.
- Provenance for planners: hardware-serial exposure (D-17) and the self-signed identity (D-04) are maintainer-confirmed; the engine mirror, origin strategy and lists are not yet.

## Sources

### Primary (HIGH confidence)
- Repository (read this session): .planning/phases/06-m5-macos/06-CONTEXT.md and 06-UI-SPEC.md; docs/ARCHITECTURE.md, DECISIONS.md (D-025, D-027, D-028, D-063, D-066), FEATURES.md (macOS column, Architectures), docs/legacy/engines.md (payload keys); crates/sucrose-platform (lib.rs, os_macos.rs, unsupported.rs, autostart.rs, os_windows/tray.rs), crates/sucrose-ipc/src/lib.rs, crates/sucrose-engine/src/choice.rs, crates/sucrose-engine-mpv, xtask/src/fetch_engines.rs and engines.toml, .github/workflows/rust.yml and release.yml, deny.toml, Cargo.toml and Cargo.lock.
- Cargo registry sources: gpui-pre 0.3.16 and gpui-pre-macos 0.3.16 (activation policy, BlurredView, render_to_image), tray-icon 0.26.1, interprocess 2.4.9, the Taiizor/cef-rs checkout 66dbfff (build_util/mac.rs, library_loader.rs, application_mac.rs), and the downloaded objc2-core-audio, objc2-service-management and objc2-web-kit 0.3.2 crate sources.
- Apple documentation JSON (developer.apple.com/tutorials/data/documentation/...): AudioHardwareCreateProcessTap (macOS 14.2), SMAppService (13.0), register/unregister/status texts, the Helper executables article, WKWebView isInspectable (13.3), WKWebsiteDataStore(forIdentifier:) (14.0), setURLSchemeHandler (https refused), mediaTypesRequiringUserActionForPlayback, NSWorkspace notifications and setDesktopImageURL, NSWindow.CollectionBehavior, NSEvent.addGlobalMonitorForEvents, NSApplication.setActivationPolicy, NSOpenGLContext and CVDisplayLink deprecations, NSView/NSScreen displayLink (14.0), CGWindowLevelKey, CGWindowListCopyWindowInfo.
- Downloaded and measured: IINA dylibs (48 files universal, parsed), VLC 3.0.24 arm64 dmg (hashed, listed, libvlc parsed), CEF 156.0.31 macosarm64 minimal (hashed, listed), Spotify CEF index.json, media-kit v0.7.3 release digests, mpv master options.rst and meson.options, ungive/mediaremote-adapter README and releases, AudioCap source, CI run 50091136604 job log (runner image facts), crates.io API, package-legitimacy seam.

### Secondary (MEDIUM confidence)
- docs.github.com hosted runner table; actions/runner-images README, issues 7818, 7085, discussion 7792; qte77/gha-runner-gui-kit README; Cruel/nt#739; ianbleaker/snoozy-scribe#92; yuxino/Fuwa#35; tailscale/tailscale#22166; Apple deployment guide on login items; Apple QA1734 as quoted; WebSearch reports on desktop window levels (Backimate, macwall, magicwall), TCC csreq stability, quarantine and translocation, dmgbuild, Screen Sharing detection, Finder CreateDesktop, EnableStandardClickToShowDesktop, setDesktopImageURL on Sonoma.

### Tertiary (LOW confidence)
- Anything tagged [ASSUMED] (Assumptions Log), notably the Remote/Virtual lists, Apple Silicon firmware keys, Aerial restore behavior, App Nap and occlusion behavior.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH for crate versions and engine pins (read, hashed, parsed); MEDIUM for the libmpv source (provenance is a mirrored third-party snapshot).
- Architecture: MEDIUM-HIGH for the seam mapping (read from the code); MEDIUM for AppKit behavior that only a Mac proves (window level, SMAppService with a self-signed identity, TCC flows).
- Pitfalls: MEDIUM; each names its evidence or is tagged ASSUMED.

**Research date:** 2026-12-17
**Valid until:** 2026-12-31 for the runner facts (images rotate), 2027-01-15 for the engine pins and API facts. Re-check the IINA snapshot hashes and the mediaremote-adapter tag before the Round C and D plans.

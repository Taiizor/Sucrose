# Phase 6: M5 — macOS - Context

**Gathered:** 2026-12-17
**Status:** Ready for planning

<domain>
## Phase Boundary

macOS users get every feature macOS allows, and the Portal shows clearly what macOS cannot do instead of faking it (ROADMAP Phase 6, MAC-01..MAC-06). Concretely: the macOS platform layer (desktop-level surface on every monitor, Retina, fullscreen and power events), the engines on macOS (WKWebView, CEF, libmpv, libVLC, the built-in AVFoundation player), system data, audio spectrum and the media session data macOS allows, the menu bar (tray) icon, start at login through a LaunchAgent, data under the macOS config folder, unsigned macOS packages that install and later update Sucrose, and every `?` in the macOS column of `docs/FEATURES.md` (lock screen included) investigated and set. Features macOS cannot do (for example Application wallpapers) are reported through platform capabilities and hidden or explained in the Portal.

Not in this phase: Linux (Phase 7), the parity sign-off and removal of the C# code (Phase 8), an Apple Developer ID and notarization (none exists, D-025), any new capability that is not a macOS port of an existing feature.

</domain>

<decisions>
## Implementation Decisions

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

### Planning rounds and research follow-ups (confirmed by the maintainer on 2026-12-17, after 06-RESEARCH)
- **D-38:** Planning rounds. Phase 6 is planned in six rounds (06-RESEARCH "Suggested Planning Rounds"); each round is planned only after the previous one executed, and plan numbers and T-06-NN threat IDs continue across rounds. A = tracer: the macOS probe job, the platform event loop, the private IPC socket, one desktop surface on one monitor, libmpv through the render API, an end-to-end Video wallpaper test on a CI runner (MAC-01 and MAC-02 partly, completes none). B = all monitors and Spaces, fullscreen, power and session events, desktop icons, OS wallpaper, GPU capability, menu bar, start at login, the .app skeleton (MAC-01, MAC-04). C = engines: CEF, libVLC, WKWebView, AVFoundation and the built-in GIF renderer of D-45 (MAC-02). D = system data, audio tap, media session, input forwarding, focus and Remote/Virtual rules (MAC-03). E = packages, signing, update, uninstall, first-launch consent (MAC-05). F = the Portal on macOS, the FEATURES.md closure, then the one batched real-Mac session (MAC-06). A requirement partly delivered in a round says "partial in Round X, not marked Complete; completes in Round Y". Phase verification, code review and phase completion run after Round F. The real-Mac session (D-01) runs once after Round F; an earlier session is added only if the Round A probe shows that the desktop window cannot be proven on a hosted runner. Which macOS version the friend's Mac runs is asked before Round F (a 14.x Mac covers the minimum, a 15 or 26 Mac repeats what CI shows).
- **D-39:** libmpv source (closes D-08's confirmation): IINA's dylib set (snapshot of 2026-11-13, mpv v0.42.0, three flavors universal, arm64 and x86_64, 48 dylibs each) mirrored as release assets of this repository (a separate engines release of Taiizor/Sucrose) and pinned in `xtask/engines.toml` by the SHA256 of our archives, with a per-file SHA256 manifest inside each archive that `fetch-engines` re-checks; a license inventory and a source offer pointing at IINA's build recipes and the snapshot date, as on Windows (D-028). Uploading the release assets is an outward step the maintainer approves when Round A runs. libVLC comes from VideoLAN's official 3.0.24 dmgs (published sha256) and CEF from the 156.0.31 macosarm64 and macosx64 builds (06-RESEARCH "D-08"). — **Reversibility:** reversible — the source is one engines.toml row.
- **D-40:** CI gets two Intel macOS test legs, `macos-15-intel` and `macos-26-intel`, next to `macos-latest` (arm64); they run clippy and the tests natively on x86_64 (D-01 "x86_64 as far as a runner allows"). Hosted images are macOS 15 and 26 only, so 14.x behavior stays a real-Mac item.
- **D-41:** WKWebView page origin: WKWebView refuses a scheme handler for https, so WKWebView pages are served from a custom scheme with the same host, `sucrose-wallpaper://sucrose.wallpaper.engine/`, through the same reply planner and resolver as CEF and WebView2 (no local port; Phase 4 D-14 kept). The differences (`location.origin`, secure-context behavior) go into `docs/FEATURES.md`; a Round C spike with real themes checks the route first. — **Reversibility:** costly — the origin keys the WKWebView profile's localStorage and cookies, so a later change loses stored page data once.
- **D-42:** Hide desktop icons (closes D-23's question): a Finder restart is required (06-RESEARCH "D-23"). Sucrose writes Finder's CreateDesktop preference, restarts Finder and asks for confirmation every time the toggle changes (06-UI-SPEC decision 3); the previous value is saved and restored when the toggle turns off, at quit and at uninstall.
- **D-43:** Media session (amends D-12): mediaremote-adapter (BSD-3-Clause, pinned tag and commit, built in CI) is the only path, on every supported macOS version (one code path, one detector). Its `test` command runs when the media module starts (only when a page asks for media data, D-008); a non-zero exit or a missing `/usr/bin/perl` reports the media session unsupported through capabilities and the page gets the "nothing playing" value.
- **D-44:** Signing options (refines D-04): no hardened runtime, no entitlements, no App Sandbox. Library validation under the hardened runtime needs a Team ID, which a self-signed identity lacks, so it would block the bundled libmpv, libVLC and CEF; notarization, the only thing that requires the hardened runtime, is not used (D-025). The package step fails when the designated requirement contains a cdhash (an ad hoc fallback). Revisit when a Developer ID exists.
- **D-45:** Built-in GIF renderer on macOS: `XavierLive` and `VexanaLive` get a macOS presenter (a Core Animation layer on the desktop surface) that reuses the shared decoder and fit code of `sucrose-engine-gif` (`decode.rs`, `fit.rs`), so the built-in GIF engine behaves as on Windows; planned in Round C. The default GIF engine stays mpv (D-20). The maintainer chose this over reporting the engine "not in this build".
- **D-46:** Remote and Virtual process lists (closes D-14's confirmation): as proposed in 06-RESEARCH "D-14: Remote and Virtual lists" (executable name or bundle id, case-insensitive; an incoming Screen Sharing session = `screensharingd` running and an established TCP connection on local port 5900). Every entry stays an assumption until the real-Mac session checks it.
- **D-47:** CI proofs during Round A (confirmed by the maintainer on 2026-12-17): macOS code runs only on the GitHub runners, so the orchestrator pushes `develop-rust` to `origin` at each point where a Round A plan needs a macOS CI result (the probe job, the macOS and Intel legs, the tracer test) and reads the run with `gh`; this approval covers Round A only. Executors never push. Plans mark such points as a step that waits for the orchestrator's push and the CI result, and their local proof is the Windows host tests plus the Linux-container cross-clippy for the macOS targets. The release upload of the IINA snapshot (D-39) is still asked separately when Round A runs.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Phase scope
- `.planning/ROADMAP.md` → "Phase 6: M5 — macOS" — goal, success criteria 1-5, notes (unsigned, CI builds, manual checks need a real Mac)
- `.planning/REQUIREMENTS.md` → "macOS (M5)" — MAC-01..MAC-06
- `.planning/PROJECT.md` — constraints (D-002, D-025, D-027, D-028), Validated list of what Windows already does

### Decisions
- `docs/DECISIONS.md` — D-002 (capabilities, never faked), D-006 (built-in engines: AVFoundation on macOS, codec caveat), D-007 (compatibility), D-008 (optional modules never start when disabled), D-011 and D-039 (unsafe isolation), D-013 (runtime loading), D-019 (own installer/updater/uninstaller), D-025 (signing, macOS pending; amended by D-04), D-027 (architectures, universal binary), D-028 (engines in the package; macOS packaging left to Phase 6), D-034 (start entry names), D-037, D-038, D-040, D-041, D-044, D-045 (web engine rules WKWebView must follow or report), D-055/D-068/D-069 (lock screen design and capability rule), D-062 (consent first), D-063 (Ed25519 update signature), D-066 (stage, verify, swap)
- `.planning/phases/03-m2-service-ipc-and-portal-connected/03-CONTEXT.md` — D-08 (start entry names, LaunchAgent label `dev.sucrose.Sucrose`), D-22 (backdrops an OS cannot show; amended for macOS by D-30)
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-CONTEXT.md` — engine choice, fallback and availability rules (D-10, D-11 there), web API and profile rules
- `.planning/phases/05-m4-product-features/05-CONTEXT.md` — D-42..D-45 (consent, installation ID), lock screen capability rule (card item hidden where unsupported), updater and installer design

### Parity and legacy behavior
- `docs/FEATURES.md` — macOS column of every table, the Architectures table (mac arm64/x86_64 engine cells), "Legacy problems not to carry over"
- `docs/legacy/engines.md` — engine defaults (`SSp/Manage/Internal.cs`), web API §6-7, Backgroundog payload (Bios, Motherboard, Audio fields), `AudioRequired`
- `docs/legacy/services.md` §1.1 — performance rules, evaluation order, Remote and Virtual lists, Focus rules
- `docs/legacy/formats.md` — `SucroseCompatible.json` (`SystemAudio`), Engine.json keys
- `docs/legacy/portal.md` — data folders (Library default), settings rows that need macOS handling
- `docs/legacy/lock-screen.md` — the lock screen feature the macOS cell describes

### Architecture and conventions
- `docs/ARCHITECTURE.md` — processes, crates, `Platform` trait and capabilities, Targets
- `docs/PORTING.md` — porting procedure
- `docs/GPUI.md` — UI notes (GPUI on macOS uses Metal through `gpui-pre-macos`)
- `docs/MEASUREMENTS.md` — where macOS numbers go
- `.claude/rules/platform-ffi.md`, `.claude/rules/rust.md` — unsafe, FFI, capability and test rules

### Assets
- `../Brand/` (repo Taiizor/Sucrose-Brand, outside this repository) — app icons per platform (`platforms/macos`) and the macOS menu bar `TrayIconTemplate` (D-32)

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/sucrose-platform/src/os_macos.rs`: the macOS `Platform` is a stub that re-exports `unsupported.rs` (`DesktopSurface`, `EventLoop`, `LoopProxy`, `LoopSignals`, `LoopTimers`, `Tray`, `AppProcess`, `RendererJob` and free functions) and reports only `autostart`, `recycle_bin` and `system_window_buttons`. Phase 6 replaces these with real macOS types behind the same signatures.
- `crates/sucrose-platform/src/lib.rs`: `Capabilities` (desktop_wallpaper, embed_application, fullscreen_detection, gpu_preference, autostart, scheduler_startup, priority_startup, window_backdrop, hidden_window_start, recycle_bin, audio_session_volume, other_audio_detection, performance_signals, desktop_icons, keep_awake, os_wallpaper, shell_thumbnail, known_folders, save_dialog, lock_screen_live, lock_screen_picture, system_window_buttons, installed) and the `Platform` trait; the Portal and service already hide or explain features from these flags.
- `crates/sucrose-platform/src/autostart.rs`: `LAUNCH_AGENT_LABEL = "dev.sucrose.Sucrose"` and the pure `launch_agent_plist` builder; the write target changes to the bundled registration (D-07).
- `crates/sucrose-core/src/paths.rs`: `data_dir()` = `SUCROSE_DATA_DIR` or `dirs::config_dir()/Sucrose`, already `~/Library/Application Support/Sucrose` on macOS (D-36).
- `crates/sucrose-engine/src/choice.rs`: `EngineId` with `from_legacy`/`to_legacy`, `supports`, `Availability` and `Unsupported::Architecture`/`NotInThisBuild`; the macOS engines plug in here (D-20, D-21, D-05).
- `crates/sucrose-engine-web`: the shared web wallpaper API (`js.rs`, `pages`, `serve.rs`, `origin.rs`, `profile.rs`, `youtube.rs`) that WKWebView and CEF on macOS reuse.
- `crates/sucrose-engine-mpv`: runtime loading through `libloading` with committed bindgen bindings, no Windows-only dependencies in its manifest; macOS needs the dylib name/search and an `NSView` for `wid`.
- `crates/sucrose-sysinfo`: Windows readers (`wmi_info.rs`, `audio.rs`, `visualizer.rs`, `media.rs`, `power.rs`, …); the 128-band visualizer math is reusable, the readers need macOS sources (IOKit, sysctl, Core Audio taps, MediaRemote).
- `crates/sucrose-ipc`: `interprocess` local sockets with a non-Windows branch already in `lib.rs`.
- `xtask`: `fetch_engines.rs` + `xtask/engines.toml` (pinned, SHA256-verified rows; macOS rows are new), `package.rs` (Windows packages; the `.dmg` builds are new), `bindgen_mpv.rs`/`bindgen_vlc.rs`, `localize.rs` (25 languages, reusable for the Info.plist strings of D-15).
- The Phase 5 updater (Ed25519 verification, stage/verify/swap) and the setup/uninstaller in `apps/sucrose-setup` and `sucrose_platform::install`: the verification is reused; the macOS swap of an `.app` bundle is new.

### Established Patterns
- OS code only in `sucrose-platform` and engine crates; anything an OS cannot do is a `Capabilities` flag the UI reads (D-002); stubs keep other targets compiling.
- Engines are pinned and hash-verified by `cargo xtask fetch-engines`, loaded at runtime; a missing or unloadable engine is a normal reported state with a repair hint (D-028, D-013).
- Settings keep the legacy names; only `choice.rs` maps them to engines (D-21 extends this).
- Optional services start only when their rule or feature is on (D-008), e.g. the process watcher of the Remote and Virtual rules.

### Integration Points
- CI: `.github/workflows/rust.yml` runs fmt, clippy and tests on `macos-latest` (arm64) and `cargo check --workspace --target x86_64-apple-darwin`; `.github/workflows/release.yml` builds Windows only, so the macOS release jobs (universal and per-architecture builds, signing with the self-signed certificate, `.dmg` packaging, update metadata) are new.
- `sucrose-engine-cef`, `sucrose-engine-vlc`, `sucrose-engine-gif` and `sucrose-engine-mf` have Windows-only target dependencies today; CEF on macOS also needs its helper app bundles inside `Sucrose.app`.
- The Portal (`apps/sucrose-portal`) already builds for macOS in CI through `gpui-pre-macos`; the Windows-only fork crates (D-061, D-067) do not apply there.

</code_context>

<specifics>
## Specific Ideas

- Three `.dmg` files per release (universal, arm64, x86_64): "an informed user finds and downloads the right one of the two separate packages, everyone else downloads the universal one."
- Focus detection: "whoever wants it gives the permission and gets better detection, whoever does not gets the simpler service."
- The friend's Mac (Apple Silicon, probably M2) is a scarce resource: batch every real-Mac step into one session, or use it only when really necessary.
- The maintainer does not know WKWebView's limits: research must list them concretely against CEF (D-22) so the defaults and the Portal texts can be checked.

</specifics>

<deferred>
## Deferred Ideas

- A different wallpaper per Space (virtual desktop) on macOS: a new capability, not a port; a future phase if wanted.
- Apple Developer ID signing and notarization: when an ID exists (D-025); switching from the self-signed certificate resets privacy grants once (D-04).
- A second audio capture path (ScreenCaptureKit) for macOS 13-14.1: only if the minimum version is ever lowered (D-09).

</deferred>

---

*Phase: 06-m5-macos*
*Context gathered: 2026-12-17*

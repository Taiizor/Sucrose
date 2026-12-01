# Phase 4: M3 — Engines and the wallpaper API - Context

**Gathered:** 2026-11-25
**Status:** Ready for planning

<domain>
## Phase Boundary

Every wallpaper type plays on Windows on every engine that supports it, existing web wallpapers work unchanged with the C#-compatible JavaScript API, and display modes, property editing and the performance rules match or improve on the C# app. This phase covers 46 requirements: TYPE-02..06, ENG-02..07, DESK-02..05, PLAY-01..05, PERF-01..04 and PERF-06..09, WAPI-01..10, PROP-01..05, FMT-03, FMT-07 and SEC-02. Concretely:
- GIF (with APNG and WebP), Web, URL, YouTube and Application themes besides Video.
- Engines: WebView2, CEF, libVLC, a built-in GIF renderer and built-in OS video (Media Foundation), with detection, install hints and a per-type engine choice with fallback.
- The full web wallpaper JavaScript API: properties, `SucroseCompatible.json`, system data, audio spectrum, now playing and input forwarding.
- Display modes, including a different wallpaper per monitor, plus stretch modes.
- The properties editor and the engine arguments editor.
- All performance rules, and volume, loop, shuffle and the two sound rules.

Windows only; macOS and Linux follow in Phases 6–7. Store, theme creation, cycling, the card context menu (LIB-05), the full tray menu (TRAY-02), 25 languages (UI-06) and packaging stay in Phase 5.

</domain>

<decisions>
## Implementation Decisions

### Monitor placement and display modes (DESK-02..05)
- **D-01:** **Three modes stay, with the legacy enum names** `PerDisplay`, `SpanAcross` and `SameDuplicate`. **Per display now means each monitor holds its own wallpaper** (DESK-03). The legacy "Selected Screen Only" is the case where one monitor is filled and the others are empty; it is not a separate fourth mode. — **Reversibility:** costly — the per-monitor assignments become part of the versioned `Setting/Sucrose.json` schema, and the service orchestration and Display Preferences are built on them. Changing the model later needs a settings migration step.
- **D-02:** **Use applies to the target monitor** the user picks on the Display Preferences monitor map (legacy `ScreenDevice` semantics; an empty value auto-chooses the first screen, as in the legacy app).
  - Use asks no question per click.
  - Theme cards show which monitor(s) a theme runs on, for example a monitor number badge.
  - Display Preferences arrives now as the header action (Phase 3 D-15). It uses the legacy layout: a monitor canvas scaled from the monitor rectangles plus Placement Mode radios (`portal.md` DisplayPreferences).
  - A placement change restarts the affected renderers unless the wallpaper is closed or paused, as in the legacy app.
- **D-03:** **The migrated `PerDisplay` + `ScreenDevice` keep their legacy meaning.** The selected theme plays only on that monitor (the maintainer's is `\\.\DISPLAY1`), and the other monitors show the Windows wallpaper. Legacy defaults are kept (D-024).
  - The M1-only "same video on every monitor" behavior (Phase 2 D-01) ends here; record that in `docs/FEATURES.md`.
- **D-04:** **Duplicate runs one instance per monitor on every engine**, web engines included. Mirroring one instance was offered and declined.
  - **Time-based content follows the D-030 master clock**: Video, YouTube and GIF, also when they run as generated pages inside a web engine. Each engine follows the clock its own way:
    - generated web pages through JS (`currentTime` / `playbackRate` correction, seeks);
    - YouTube through `seekTo` / `getCurrentTime`;
    - the built-in GIF renderer by frame index;
    - mpv as in M1;
    - libVLC through its time API.
  - Only the master plays audio (Phase 2 D-02).
  - **Web and URL pages are synced on a best-effort basis where it is feasible**, for example by starting them together after load or aligning the `requestAnimationFrame` / time base. Research decides the technique. If it is not feasible, they run independently and `docs/FEATURES.md` records it.
  - The legacy Duplicate radio was disabled in the XAML, so record Duplicate as effectively new.
  - The same theme on two monitors in Per display mode follows the same sync and master-audio rule.
- **D-05:** **Different wallpapers on different monitors each play their own sound** at the global `WallpaperVolume`. The sound rules (PLAY-03 desktop focused, PLAY-04 others silent) apply to every one of them.
- **D-06:** **New, in this phase: a per-wallpaper volume through the properties editor.** Effective volume = global `WallpaperVolume` × per-wallpaper volume. Record it as "New" in `docs/FEATURES.md` and update the TYPE-04 and PROP-05 wording in `.planning/REQUIREMENTS.md`.
  - The built-in property sets (mpv, VLC and the web engines' generated Gif/Video/YouTube pages) gain a `volume` slider (0–100) next to their existing `mute`/`muted`.
  - A **Web theme with its own `SucroseProperties.json` keeps using that file unchanged** (no Sucrose volume is added).
  - A **Web theme without one, and every URL wallpaper, get a small Sucrose set (mute + volume)**. The editor shows it, and it is never written into the theme folder. URL had no properties in the legacy app.
  - As in the legacy app, a theme's own file still overrides the built-in set for mpv and VLC.
  - The volume is applied through the engine API or the renderer process's own audio session.
- **D-07:** **A monitor's wallpaper is removed with a Remove button for that monitor on the Display Preferences map**; the monitor then shows the Windows wallpaper again. Assignments of monitors that are not connected are listed there and can be removed.
- **D-08:** **Assignments are remembered by a stable monitor id**, not by `\\.\DISPLAYn`, which can change order. The id is the device interface path or an EDID-based identity, falling back to the device name when none is available.
  - A wallpaper comes back automatically when its monitor returns; until then the map shows the monitor as "not connected".
  - The maintainer tests with DISPLAY1 (physical) plus an intentional DISPLAY9 virtual display (VDD).
  - **Reversibility:** costly — the id format is stored in settings; changing it needs a migration step. **Confirmed by the maintainer on 2026-11-28 (Round C planning):** a new key `Engine.DisplayAssignments` in `Setting/Sucrose.json`, a list of `{MonitorId, DeviceName, Theme}`; `MonitorId` is the `monitorDevicePath` from `QueryDisplayConfig` / `DisplayConfigGetDeviceInfo`, falling back to the GDI device name (`\\.\DISPLAYn`) when there is none; recorded in `docs/DECISIONS.md` when it is built. If the slice-4 spike shows that the path changes when the same monitor moves to another port, an EDID-derived second key is added; execution does not stop for a decision on that.
- **D-09:** **Span keeps the legacy union rectangle**: one renderer covers the union of all monitors. Stretch (DESK-05, mapped per engine as in `engines.md` §3) and the working-area / display-bounds choice (DESK-04) apply to that rectangle.

### Engines, defaults and web engine behavior (ENG-02..07, WAPI-07..10, SEC-02)
- **D-10:** **Fresh-install engine defaults stay as in the legacy app (D-024)**: Web, URL and YouTube on CEF, Gif and Video on mpv, Application on the native embedder. Migrated choices are kept (the maintainer's: Web/URL/YouTube CEF, Gif/Video mpv).
  - Legacy engines that no longer exist map to their replacements (D-006): `VexanaLive` and `XavierLive` to the built-in GIF renderer, `NebulaLive` to built-in OS video. Record the mapping in `docs/FEATURES.md`.
  - Measure the built-in GIF renderer against mpv playing the same GIF (RAM/CPU, release build) and record the numbers in `docs/MEASUREMENTS.md`.
- **D-11:** **Fallback (ENG-07) notifies the user and keeps the setting.** The fallback applies to the current run only.
  - It is reported through a Portal toast with an install or repair hint (when the Portal is open), the tray tooltip and the log.
  - The engine's settings row shows a persistent warning.
  - Once the missing piece is installed, the next start goes back to the chosen engine.
  - The fallback order is Claude's discretion: the other web engine for web types; for Gif/Video, the built-in engine or another installed one.
- **D-12:** **Web engines validate TLS certificates by default.** This is a behavior change: the legacy CEF `IgnoreCertificateErrors` and WebView2 `AlwaysAllow` accepted everything.
  - The web engine settings get a new **"Allow invalid certificates"** switch (default off) that restores the legacy behavior.
  - Record it in `docs/FEATURES.md` and in a `docs/DECISIONS.md` entry that relates it to D-017 and D-021 (the Chromium switches themselves stay user-controlled).
- **D-13:** **Developer mode (WAPI-09) never opens DevTools by itself.** With per-monitor instances, the legacy auto-open would open one DevTools window per monitor.
  - Developer mode enables the context menu (Inspect) and the keyboard shortcuts.
  - With `DeveloperPort > 0`, it also enables the remote debugging port with the legacy switches.
  - The Portal's developer settings offer **"Open DevTools"** for a running web wallpaper (pick the monitor) and an `edge://inspect` / `chrome://inspect` hint.
  - The maintainer has `DeveloperMode` on and `DeveloperPort` 0. Record the change in `docs/FEATURES.md`.
- **D-14:** **Both web engines serve local pages from one fixed virtual HTTPS origin, `https://sucrose.wallpaper.engine/`**, shared by all themes. No local port is opened: WebView2 uses virtual host mapping or a resource-request handler, CEF a scheme handler.
  - Requests look in the theme folder first, then in the generated-content folder (the legacy CEF lookup order).
  - **The path is normalised and anything outside these folders is rejected (SEC-02)**, proven with fixture tests that try traversal (`..`, percent-encoded forms, absolute and UNC paths).
  - The YouTube `origin` playerVar then matches the real origin on both engines; research checks whether the `youtube.com` Referer injection (`engines.md` §8) is still needed on both.
  - Each engine gets its own Rust-owned user data folder, not the C# `Cache/WebView2` / `Cache/CefSharp`.
  - **Reversibility:** one-way — after release, the localStorage, IndexedDB and cookies of every web wallpaper are bound to this origin; changing it loses that data. **Confirmed by the maintainer on 2026-11-25: one shared origin `https://sucrose.wallpaper.engine/` for all themes (per-theme subdomains were offered and declined; `--disable-web-security` is on by default, so origin isolation would add no security).**
- **D-15:** **Prerequisite detection and install (ENG-06):** the WebView2 Runtime must be newer than 131.0.2903.70 and the VC++ Redist at least 14.40.33816.0 for the right architecture (legacy thresholds and URLs, `engines.md` §9). The bundled engine binaries (libmpv, libVLC, CEF) are checked as present and loadable, with a repair hint.
  - **Install** downloads the official Microsoft bootstrapper and **verifies that its Authenticode signature chains to Microsoft before running it** (D-017, D-019).
  - It asks the user to confirm, leaves UAC to Windows, re-detects afterwards and switches to the chosen engine.
- **D-16:** **The fallback toast has a "Don't remind me for a day" snooze** that uses the migrated Warehouse `WebViewTime` / `CefSharpTime` fields (Phase 3 D-06). The persistent warning on the settings row is never snoozed.
- **D-17:** **Engine arguments (WAPI-10, D-021) have one editor per web engine**, under that engine's row on the Wallpaper page.
  - Each row is a switch with an optional value. Rows can be added and removed, and **Reset** restores the legacy defaults.
  - Sucrose converts between the CEF dictionary (`CefArguments`) and the WebView2 list (`WebArguments`).
  - Switches Sucrose adds itself (hardware acceleration, the debugging port, developer mode) are shown read-only and are not stored.
  - Unknown switches are not blocked, only logged.
  - **When saved while web wallpapers on that engine are running, the editor asks "Restart now / Later"**; Later applies the change on the next start.

### Properties editor (PROP-01..05, FMT-03)
- **D-18:** **The editor is a separate small window opened by the Portal process**: a second GPUI window, no new executable (D-008).
  - Like the legacy `Sucrose.Property`, it sits next to the taskbar and respects the taskbar edge, DPI and RTL, so the wallpaper stays visible while editing.
  - It stays open while the Portal window is minimized and releases its resources when it closes.
- **D-19:** **Entry points in Phase 4:**
  - A **Customize icon appears on hover on cards of themes that have properties.** It follows the legacy Customize enable rule (`portal.md`), extended by D-06: every Web and URL theme now has at least the Sucrose volume set.
  - The Display Preferences map has **Customize** next to each running monitor.
  - There is still no "…" button and no context menu (Phase 3 D-18); LIB-05 later calls the same action.
- **D-20:** **The C# property copies are copied once into a Rust-owned folder and the C# files are never written.**
  - When `<data_dir>/Properties` does not exist, every working copy `Cache\Properties\<Theme><Type>` is copied there with the same file name. The source is always the real `%APPDATA%\Sucrose\Cache\Properties`, whatever `SUCROSE_DATA_DIR` says (Phase 2 D-08 / Phase 3 D-03 rule).
  - Delta files (`<guid>.<Theme><Type>`) are skipped.
  - `PropertiesType` names stay (`Base`, `WebView`, `CefSharp`, `MpvPlayer`, `VlcPlayer`) so the copies keep working.
  - The maintainer has 34 copies.
  - **Reversibility:** one-way — every later Rust version reads this folder; moving it needs another migration. **Confirmed by the maintainer on 2026-11-25: `%APPDATA%\Sucrose\Properties` (outside `Cache`, so the Phase 5 cache cleaning never deletes customizations), file names `<Theme><Type>` as in the legacy app.**
- **D-21:** **Theme property texts use the migrated `Culture`** (the maintainer's is `TR`) to pick `PropertyLocalization` entries, falling back to the first culture as in the legacy app. PROP-03 is proven in this phase. Sucrose's own editor strings (Restore Default, Refresh, Delete Copy and others) stay English until UI-06 in Phase 5, through rust-i18n keys named after the legacy `Property.*` keys.

### Performance rules and pausing (PERF-01..04, PERF-06..09, PLAY-05)
- **D-22:** **Light and Heavy are two real engine-level levels.** Neither uses `NtSuspendProcess` or a debugger attach (PLAY-05).
  - **Light** pauses playback with an instant resume: mpv/VLC pause, `visibilitychange`/hidden plus `video.pause()`, YouTube `pauseVideo()` and `SucrosePause()` on web pages, and pause in the built-in GIF and OS video engines.
  - **Heavy** also releases resources: WebView2 `TrySuspend`, CEF `WasHidden` plus stopped painting and throttled timers (CDP where needed). Research finds the equivalent for mpv, VLC and GIF that keeps the position.
  - The migrated `PausePerformanceType` is kept (the maintainer's is Light).
  - This supersedes the Phase 2 discretion "Heavy is handled like Light"; update `docs/FEATURES.md`.
- **D-23:** **Remote desktop and VM detection (PERF-09) uses OS APIs plus the legacy lists.**
  - RDP and console switches come from the WTS session API and session-change notifications.
  - Third-party remote tools (the legacy 52-entry list) and VM/emulator apps (the legacy 40-entry list) are matched through **process start and stop events, not the legacy 2 s full process scan**, and only while the rule is not `Resume`.
  - The lists are kept as data with tests.
- **D-24:** **Data collection is decoupled and on demand (D-008).**
  - The performance rules run only when `PerformanceCounter` is on and at least one rule is not `Resume`, and they read only the signals the active rules need.
  - Web wallpaper data is collected only while a page with `SucroseCompatible.json` runs, and only for the groups it defines (`SystemBios` … `SystemMotherboard`).
  - The audio spectrum is captured only when `SystemAudio` is defined.
  - Push cadences follow the legacy app (`services.md` §1.2–1.3).
  - **`PerformanceCounter` off now disables only the rules, not the web data.** This is a behavior change; record it.
  - There is no `CommunicationType`: one IPC (D-009, Phase 3 D-05).
- **D-25:** **Condition evaluation keeps the legacy semantics.**
  - Conditions are evaluated in the legacy order (Lock, Focus, Sleep, Memory, Remote, Battery, Console, Graphic, Network, Session, Virtual, Processor, FullScreen, ScreenSaver, BatterySaver), and **the first match wins**.
  - **While a condition is active, only its recovery is evaluated.**
  - The legacy debounce applies: 5 polls to trigger and 3 to recover on 1 s polls, 0/0 for the immediate conditions. Events may drive the predicates, but the timings stay legacy.
  - PERF-07 fix: a network sub-check counts only when its threshold is above 0 (ping is no longer checked first at 0).
  - The maintainer considered "the strongest action wins" and chose the legacy rule.
  - The FullScreen action scope (affected monitor or all, Phase 2 D-05) gets its UI here and applies to FullScreen only.
  - **Amended 2026-11-29 (maintainer, Round D planning):** each condition counts its polls on its own, so a condition that is still counting does not hold back a later one that has completed (the C# loop did, by up to 5 s); when several complete together the legacy order wins. Record it as a behavior change in `docs/FEATURES.md`.
- **D-26:** **The settings for this phase go in their legacy places (Phase 3 D-16 pattern), with only this phase's keys**: the Wallpaper and Performance pages in the legacy order (`portal.md` Settings). Volume and developer keys go wherever the legacy Portal had them.
  - Engine choice rows show installed/missing with the hint (D-11).
  - New items sit under the row they belong to: the argument editors (D-17), the certificate switch (D-12), "Open DevTools" (D-13) and the fullscreen scope (D-25).
  - `CommunicationType` is not shown.
- **D-27:** **The tray shows rule state**: the icon turns grey while a rule pauses or closes the wallpaper, and the tooltip names the condition and the action (for example "Paused: Processor usage"). The Portal's Use suffix " (Paused)" / " (Closed)" (Phase 3 D-23) extends to every condition.

### Application wallpapers (TYPE-06)
- **D-28:** **The number of processes follows the mode**: one per assigned monitor in Per display, one per monitor in Duplicate, one over the union rectangle in Span.
  - Each is embedded on its own target with real window handles, an `HWND`, never the process handle (legacy bug).
  - Update the TYPE-06 wording ("one process per screen in every mode") in `.planning/REQUIREMENTS.md` and `docs/FEATURES.md`.
- **D-29:** **Window selection is generic, with legacy compatibility.**
  - The embedded window is the first visible top-level main window of the app's process tree. It is waited for through window-creation events with a timeout instead of the fixed 3 s, and the class `Engine` is preferred when present.
  - **The legacy "Play!" `BM_CLICK` is kept for compatibility** when that launcher dialog appears.
  - If no window appears before the timeout, the process is closed and the reason goes to the log and the tray.
  - As in the legacy app, `Info.Source` must be a local exe inside the theme folder.
- **D-30:** **`Arguments` stays one quoted argument, as in the legacy app**, on purpose for existing themes. Record it as a kept legacy quirk in `docs/FEATURES.md`.

### Delivery order (Mode: mvp)
- **D-31:** **The phase is delivered in vertical slices.** Each slice ends with a working wallpaper and a maintainer checkpoint on their machine:
  1. Engine abstraction (`sucrose-engine` trait), detection and per-type choice with fallback (ENG-06/07), CEF bundled through `cargo xtask fetch-engines`, the virtual origin (D-14) and the JS API (`PropertyListener`, `SucroseCompatible.json`, system data). Proven with the maintainer's 8 Web themes and fixture pages.
  2. WebView2.
  3. Built-in GIF/APNG/WebP and the generated pages (WAPI-08), URL, YouTube.
  4. Display modes and per-monitor wallpapers (DESK-02..05) with Display Preferences.
  5. Properties editor (PROP-*).
  6. Performance rules and sound rules (PERF-*, PLAY-*).
  7. libVLC and Media Foundation.
  8. Application wallpapers.

  The Phase 3 D-17 rule ("Use disabled for non-Video themes") is lifted per type as each slice lands.
  - **Planning rounds (maintainer decision on 2026-11-26).** The first planner run returned PHASE SPLIT RECOMMENDED (about 55–65 plans, and slices 2–8 depend on what slice 1 builds and on the D-32 spike). Decimal phases are ruled out (ROADMAP/STATE), so Phase 4 is planned in five rounds that keep the D-31 order. Each round is a separate `/gsd-plan-phase 4` run:

    | Round | D-31 slices |
    |---|---|
    | A | 1 |
    | B | 2 and 3 |
    | C | 4 and 5 |
    | D | 6 |
    | E | 7 and 8 |

    - Round A is planned now. Each later round is planned after the previous round has executed.
    - Plan numbers and `T-04-NN` threat IDs continue across rounds.
    - A requirement that spans rounds is marked Complete only in the round that lands its last part.
    - Requirements and decisions that belong to later rounds are not gaps of an earlier round. The requirement and decision coverage gates of each round report them as deferred to their round.
    - Phase verification (`human_verify_mode` end-of-phase) runs only after Round E has executed.
    - **Round B scope (maintainer decision on 2026-11-26, at the Round B /gsd-plan-phase run).** Round B adds plans from 04-22 on and leaves the Round A plans unchanged. Its final maintainer checkpoint also reruns the 04-20 slice-1 steps that failed or were skipped (1, 3, 5, 6 and 8) for the 8 Web themes and the fixture pages on both CEF and WebView2. When they pass, it marks the Round A requirements that 04-20 left Pending (TYPE-03, ENG-07, WAPI-01, WAPI-02, WAPI-04, FMT-07). The open defects from 04-20 (Web themes that fail inside the page, for example the CORS-like error of "Test Sucrose API" and "SucrosePropertyListener is not defined" on Critter Crossing, and the CEF GPU process crash) are fixed in separate /gsd-debug sessions, not in Round B plans. The checkpoint plan names those fixes as its precondition; if they have not landed, its Complete rule applies as written.
    - **Round B re-check (maintainer decision on 2026-11-28, at the `/gsd-plan-phase 4` "Add more plans" run).** The 04-37 steps that failed or were not checked are re-run in a new checkpoint plan, 04-39, after the 04-37 debug batch (cef-web-themes-stuck-loading, webview2-certs-video-input, web-loading-white-border, youtube-player-ui-visible, keyboard-input-doubled, cef-start-steals-focus, audio-bars-silent, webview2-browser-exit-slow) and the quick batch 261127-uor. 04-01..04-38 stay unchanged.
      - Order: the maintainer runs 04-38 (the measurement, DISPLAY9 off) first and 04-39 next in the same sitting, with DISPLAY9 attached.
      - Steps: A1 and A3 (the 8 Web themes on CEF and on WebView2), A5 on CEF (the seek video), B2, B3, B4 with one of the two public playlists the maintainer gave on 2026-11-28 (`PLATNX_t55hdpWZS7sShzhjQIw5q6WEG5w`, `PLk6n5YKD7kakme_X3SjKHTl9AlKYrd78z`; the one that plays embedded), and B5 with Ray Music Visualizer or the audio fixture for the bars and Music Tunnel or Neomorphic Music Player for now playing (audio-bars-silent: Music Tunnel draws no bars by design).
      - Two eye checks deferred from quick 261127-uos and the webview2-browser-exit-slow debug session are added: the D-040 storage counter (1, 2, 3 on DISPLAY1, 1 on DISPLAY9, on WebView2) and fast WebView2 Web theme switching with DISPLAY9 attached (about 1 s per switch on both monitors).
      - 04-39 marks TYPE-03, TYPE-04, TYPE-05, ENG-02, ENG-03, WAPI-05, WAPI-06 and WAPI-08 under the Round B Complete rule when their steps pass. The run is kept short: a glance per theme, one sample per engine.
    - **Round C scope (maintainer decision on 2026-11-28, at the Round C `/gsd-plan-phase 4` "Add more plans" run).** Round C adds plans from 04-40 on for D-31 slices 4 (display modes and per-monitor wallpapers with Display Preferences) and 5 (the properties editor). 04-01..04-39 stay unchanged.
      - Requirements: DESK-02, DESK-03, DESK-04, DESK-05, PROP-01, PROP-02, PROP-03, PROP-04 and PROP-05. A part of one of them that needs an engine landing in Round E (libVLC, Media Foundation, Application) is deferred to Round E under the rule above, and that requirement is marked Complete only there (for example "duplicate works for every engine" in DESK-02, the libVLC and Media Foundation stretch mapping in DESK-05, the VLC set in PROP-05).
      - Decisions in scope: D-01..D-09 and D-18..D-21, the editor half of D-06 (the per-wallpaper volume slider is shown and applied live), and the slice-4 rows of D-26 (Screen Layout and Stretch Mode, 04-UI-SPEC delivery table). D-22..D-25, the rest of D-26, D-27..D-30 and D-36 belong to Rounds D and E; the other decisions are built.
      - Measurement (maintainer choice): unattended, run by the orchestrator with `cargo xtask measure` on a release build inside the final Round C checkpoint plan: the Portal with the properties editor open and closed, and Per display against Duplicate and Span on DISPLAY1 + DISPLAY9. There is no separate maintainer measurement plan and no C# comparison run in Round C; notable numbers go to `docs/MEASUREMENTS.md`.
    - **Round D scope (maintainer decisions on 2026-11-29, at the Round D `/gsd-plan-phase 4` "Add more plans" run).** Round D adds plans from 04-57 on for D-31 slice 6 (performance rules and sound rules). 04-01..04-56 stay unchanged.
      - Requirements: PERF-01, PERF-02, PERF-03, PERF-04, PERF-06, PERF-07, PERF-08, PERF-09 and WAPI-03 (its Graphic, Network, Storage and Battery groups) can be marked Complete in Round D. PLAY-01..PLAY-05 are partial in Round D: success criterion 5 asks for volume, loop, shuffle and the two sound rules on every engine (and PLAY-05 for engine-level pause everywhere), so the libVLC and Media Foundation parts complete them in Round E.
      - Decisions in scope: D-22..D-27 and D-36, with the slice-6 rows of D-26 (the General Sound group, the Performance page, the Full Screen scope row, the rule banner, the tray rule state and the Use suffix; 04-UI-SPEC delivery table). D-28..D-30 belong to Round E; the other decisions are built.
      - Sound mute (closes the open 04-51 decision): on web engines every mute (the two sound rules, a Duplicate follower, the Sucrose set's muted, level 0) uses the engine's own per-page mute (CEF `SetAudioMuted`, WebView2 `IsMuted`), so nothing outlives a killed renderer; the 0..100 level stays on the renderer's audio sessions as in 04-51. Record it in `docs/DECISIONS.md`.
      - The WebView2 software decode of the 4K60 VP9 clip (04-37 D5 re-check) is not part of Round D; it is a separate `/gsd-debug` item.
      - Measurement (maintainer choice): unattended, run by the orchestrator with `cargo xtask measure` on a release build inside the final Round D checkpoint plan: Light against Heavy pause per engine, and the performance governor off against armed. No separate measurement plan and no C# comparison run in Round D; notable numbers go to `docs/MEASUREMENTS.md`.
      - Manual checks the maintainer agreed to run on their machine, besides lock and the screen saver: sleep and resume, a user switch (or log off and on), unplugging the charger and battery saver, and opening a remote-control tool or a VM/emulator app.
      - Confirmed by the maintainer on 2026-11-29, after the plans were written: (1) the D-25 amendment above; (2) the legacy Virtual list stays whole, `vmms.exe` and `vmwp.exe` included, so a running WSL2 or Docker host counts as a virtual machine when the Virtual rule is not `Resume` (record it in `docs/FEATURES.md`); (3) when no frame of a wallpaper can be captured, a Heavy pause keeps the engine at Light and logs it, so the desktop never turns black (record it in the Heavy-pause DECISIONS entry).
    - **Round E scope (maintainer decisions on 2026-11-30, at the Round E `/gsd-plan-phase 4` "Add more plans" run).** Round E adds plans from 04-72 on for D-31 slices 7 (libVLC and Media Foundation) and 8 (Application wallpapers). 04-01..04-71 stay unchanged.
      - Requirements: ENG-04, ENG-05 and TYPE-06 land in Round E. The partial requirements of Rounds C and D complete here: DESK-02 (duplicate works for every engine), DESK-05 (the libVLC and Media Foundation stretch mapping), PLAY-01..PLAY-05 (volume, loop, shuffle, the two sound rules and engine-level pause on libVLC and Media Foundation, and what of them applies to Application wallpapers), PROP-05 (the VLC set) and WAPI-07 (input forwarding to Application wallpapers). PERF-03 and PERF-02 are re-checked from Round D as below.
      - Decisions in scope: D-28, D-29 and D-30 (D-28 also updates the TYPE-06 wording), the slice-7 and slice-8 rows of the 04-UI-SPEC delivery table (libVLC and Built-in choices in the Video and Gif selects; the Application Engine row and Use enabled for Application), and the libVLC, built-in OS video and Application parts of the decisions already built (for example the Light and Heavy levels of D-22 for VLC and OS video, the D-006 mapping of `NebulaLive` to built-in OS video, the D-10 defaults).
      - S5 (screen saver, open from 04-71) is re-run in the final Round E checkpoint: the screen saver selected in the maintainer's Windows settings is started through Windows itself (`WM_SYSCOMMAND` with `SC_SCREENSAVE`; no mouse or keyboard input is synthesized), after an unattended probe has shown that this start sets the same running state that Sucrose reads for an idle start. If the probe shows it does not, the checkpoint asks the maintainer to find the blocker with `powercfg /requests` in an elevated terminal and to wait for the idle start instead. When S5 passes, PERF-03 is marked Complete.
      - S7 (sleep and resume) and S8 (user switch and back, open from 04-71) are real runs, done by the maintainer separately while no AI agent is running, because a sleep or a user switch can stop or end the Claude Code session. The final Round E checkpoint plan writes the runbook for them (native PowerShell commands against the release build with a scratch `SUCROSE_DATA_DIR`, the steps, and the log lines that prove each rule) and does not wait for that run; PERF-02 stays out of its `requirements-completed`. A later session reads the logs of the maintainer's run and marks PERF-02 through a SUMMARY addendum, as 04-71 did for PERF-08 after S4.
      - Measurement (maintainer choice): unattended, run by the orchestrator with `cargo xtask measure` on a release build inside the final Round E checkpoint plan: the same video on mpv, libVLC and Media Foundation, and an Application wallpaper. No separate measurement plan and no C# comparison run in Round E; notable numbers go to `docs/MEASUREMENTS.md`.
      - Phase verification and the code review run after Round E has executed.
      - Confirmed by the maintainer on 2026-11-30, after the Round E plans were written: (1) Application wallpapers pause without suspending the process: Light mutes the app's sound and the app keeps running (as the legacy Aurora Light), Heavy also hides the window behind the held last frame (D-044); (2) the 04-81 Task 1 S5 probe may start a non-secure selected screen saver with `SC_SCREENSAVE` for a short time and close its `.scr` process with `taskkill`, announced to the maintainer first; when none is selected or it is secure, the ready gate asks for "Blank" with "On resume, display logon screen" off; (3) libVLC ships in a `vlc\` folder next to `sucrose.exe` (`libvlc.dll`, `libvlccore.dll`, `plugins\`; D-047); (4) the residual risk T-04-172 is accepted: a renderer killed with the service can leave the Windows mixer level of the app's exe low, as the legacy app could; a normal stop restores it and no session is muted.
    - **04-82 scope (maintainer decisions on 2026-12-01, at the `/gsd-plan-phase 4` "Add more plans" run after Round E).** New plans start at 04-82 (one plan, or two if the context budget puts the maintainer checkpoint in its own plan) and close DESK-05 on the built-in video player. 04-01..04-81 stay unchanged.
      - The built-in video player (Media Foundation, `sucrose-engine-mf`) moves from HWND mode to the frame-server mode (`MF_MEDIA_ENGINE_DXGI_MANAGER`, `OnVideoStreamTick`, `TransferVideoFrame`; Sucrose draws the frames itself), so Fill stretches the picture over the whole fit destination as libVLC and mpv do, and None, Uniform and Uniform to Fill keep the placement that commit 81c5f300 made right. This is the D-048 amendment of 2026-12-01 (debug mf-stretch-placement-wrong, 04-81 F1); 04-82 records the result in D-048. D-048 is rated reversible (behind the `sucrose-engine-mf` crate, no stored format, no protocol field).
      - What already works on the built-in player must keep working in the frame-server mode and is re-proven by the existing automated tests: the first frame, loop (no `SetLoop`, replay on `MF_MEDIA_ENGINE_EVENT_ENDED`), volume on the session level (D-047/D-048), the Duplicate follower in step on two monitors, the Heavy pause held frame read with `PrintWindow` (D-044), and `crates/sucrose-engine-mf/tests/stretch.rs`, whose Fill expectation changes from the Uniform box to the whole fit destination.
      - Fallback (maintainer choice): if the frame-server mode cannot keep the Heavy pause held frame (D-044) or the two-monitor sync, the executor stops at a `checkpoint:decision` with the evidence and asks the maintainer. There is no pre-approved split (HWND mode for three modes and the frame-server mode for Fill only).
      - Maintainer check (maintainer choice): short, on the release build with a scratch `SUCROSE_DATA_DIR`: the stretch-square theme on DISPLAY1, the four Stretch Mode values (about 10 s each) and one Heavy pause and resume. Loop, Duplicate and the held frame are proven by the automated tests. When the check passes, DESK-05 is marked Complete under the shared three-case Complete rule.
      - Measurement (maintainer choice): unattended, run by the orchestrator with `cargo xtask measure` on a release build: the same H.264 4K 60 fps video on the built-in player as the Round E engines row of `docs/MEASUREMENTS.md` (04-81, HWND mode), compared with that row; notable numbers go to `docs/MEASUREMENTS.md`. No C# run.
      - Not in 04-82 (maintainer choice): the items that 04-81 left for /gsd-verify-work (F6, the `embed_application` capability; the 1032 versus 1080 first placement height; the 04-75 Use gap that keeps the previous theme's values). They stay in `deferred-items.md`.
      - Confirmed by the maintainer on 2026-12-01, after the 04-82 and 04-83 plans were written: (1) no new crate; `sucrose-engine-mf` gains the `windows` features for Direct3D 11, DXGI and Direct2D; `media foundation first frame` now means the first frame Sucrose presented (the D-044 held frame may stay a little longer after a Heavy resume), a Heavy pause also releases the output's GPU objects, and three GPU device losses in a row end the renderer as a failed start that counts in the restart budget; the expected cost (about 33 MB more GPU memory for a 4K clip, one Direct2D draw per frame) is measured in 04-83 against the 04-81 HWND-mode row and not tuned; (2) frames are scaled with Direct2D's linear filter, as the built-in GIF does (a higher-quality filter would be a later small change if the maintainer sees a difference); (3) 04-82's estimate of 115k tokens is accepted, the work stays in two plans; (4) the COVERAGE.md Round E row "SetMuted | OPT-OUT", which contradicts `Player::set_muted`, is left for /gsd-verify-work (recorded in `deferred-items.md`).
    - **Gap closure scope (maintainer decisions on 2026-12-01, at the `/gsd-plan-phase 04 --gaps` run after the phase gates; 04-VERIFICATION.md `gaps_found`, 5/7).** New plans start at 04-84 and carry `gap_closure: true`. 04-01..04-83 and their SUMMARY files stay unchanged. Threat IDs continue after T-04-181; new decision entries continue after D-049.
      - In scope (maintainer choice "the gaps plus the decided items"): (1) verification gap 1, T-04-110 / WR-16: `REFUSED_PROPERTIES` in `crates/sucrose-engine-mpv/src/properties.rs` also refuses `vf`, `af`, `lavfi-complex`, `dump-stats`, `screenshot-dir`, `watch-later-dir` and the other options WR-16 names that read files, write files, load code or open a channel (`input-file`, `sub-file`, `audio-file`, `external-file`, `profile`, and any alias spelling the pinned libmpv v0.42.0 accepts for a refused name), one test per name; the deny-list stays (D-017), it is not turned into an allow-list; (2) verification gap 2, the 04-75 Use gap, together with WR-01 (a respawned renderer starts from a stale working-copy path); (3) CR-01 / T-04-105 / T-04-115: the Portal's dropped-request log lines (`apps/sucrose-portal/src/ipc.rs`) carry no request payload, so no passwordbox value reaches a log; (4) T-04-179 / FLAG-04-82: the Media Foundation `WaitForVBlank` wait is bounded, so `Player::shutdown` returns even when the output delivers no vertical blanks; (5) FLAG-04-51: a renderer killed with its service no longer leaves a lowered per-executable session level on `msedgewebview2.exe` (the route is the planner's, inside D-045: no session is ever muted); (6) T-04-152 and the Round B note: the theme title quoted in 04-71-SUMMARY.md and docs/FEATURES.md is replaced by its folder name, the settings values beyond rule and volume keys are dropped from 04-71-SUMMARY.md, and the city value in docs/MEASUREMENTS.md (the 04-21 rows) is removed (git history keeps it); (7) F6: `Capabilities::embed_application` reports what the platform really supports (true on Windows, where the Application embedder works), never a lie (D-002); (8) CR-02, below; (9) the COVERAGE.md Round E row "SetMuted | OPT-OUT" is corrected to match `Player::set_muted`.
      - Gap 2 route (maintainer choice): `ToRenderer::LoadSource` carries the new theme's working-copy path (or none) and `PROTOCOL_VERSION` is bumped; the running libVLC or mpv renderer applies the new theme's values, or the theme's defaults when it has no working copy, without a restart, so the D-26 seamless switch stays. A test proves that a second theme's values are applied. Reversibility: reversible (service and renderer ship together; the protocol is internal and versioned).
      - CR-02 (maintainer decision, in their words: the C# app had an interaction mode choice, all off, mouse only, keyboard only, keyboard and mouse, plus an option to process input only while the desktop is focused, and it can stay that way): keep the legacy interaction model and its defaults. The user chooses the mode in the Portal (`InputType`: Closed, Mouse Only, Keyboard Only, Mouse & Keyboard) and "Process interaction only when desktop is focused" (`InputDesktop`), as in the C# app; the defaults stay `MouseKeyboard` and `false` (docs/legacy/formats.md). No forwarding default changes. Tests prove that `Close` and `OnlyMouse` keep keys from a page and that `InputDesktop = true` keeps keys from a page while another window is in front; docs/FEATURES.md records that the legacy default forwards keys typed in other apps to Web and URL pages and names the two settings that restrict it; 04-REVIEW-DISPOSITION.md records CR-02 as accepted for legacy parity.
      - Not in scope (maintainer choice): the other code review warnings (WR-02..WR-15, WR-17..WR-26) stay open in 04-REVIEW-DISPOSITION.md for a later round; the `human_verification` items of 04-VERIFICATION.md (the 1032 versus 1080 first placement, the bare K1/K2 replies, the carried 04-39/04-56/04-71 findings) stay for /gsd-verify-work 4.
      - Maintainer check (maintainer choice): short, about 10 minutes, at the end, on the release build with a scratch `SUCROSE_DATA_DIR`: a Use between two mpv themes and between two libVLC themes whose values differ, and the second theme's values show. The typing step offered at the question is dropped because CR-02 keeps the legacy behaviour; its logic is proven by unit tests. The orchestrator runs the unattended parts itself (the Media Foundation stop on the real monitor, the F6 startup line, the killed-renderer level check, the mpv deny-list against the real libmpv).
      - Confirmed by the maintainer on 2026-12-01, after the gap closure plans 04-84..04-91 were written: (1) FLAG-04-51 takes the page-script route of 04-89: on WebView2, Web and URL theme pages get their 0..100 level from a Sucrose page script (media elements and Web Audio, all frames), and their `msedgewebview2.exe` sessions stay at full level, because Windows keeps that level per executable for every WebView2 app and a killed renderer cannot restore it; CEF, the generated pages and the other engines are unchanged; this amends D-045's level clause for WebView2 theme pages, and the residuals (audio outside media elements and Web Audio is not scaled; a page could undo its own scaling) are accepted in 04-89's threat model; (2) 04-84 also refuses every option the pinned libmpv marks as taking a file path (option-info expects-file), beyond the named list; this legacy parity change is recorded in docs/FEATURES.md; (3) the T-04-152 scrub (04-90) extends to every planning and docs mention: 04-81-SUMMARY.md, the resolved debug session web-video-loop-on-after-end.md, the two other theme titles in 04-71-SUMMARY.md, the city lines in 04-21-SUMMARY.md and the theme title in the 04-21 rows of docs/MEASUREMENTS.md; the test fixture crates/sucrose-core/tests/fixtures/properties/7.real.json stays as it is (the theme author's own default); (4) WAPI-07 is added to 04-87 and PROP-05 to 04-89, and CR-02 is recorded in 04-REVIEW-DISPOSITION.md as `skipped` with the reason "accepted for legacy parity".

### Research resolutions (confirmed by the maintainer on 2026-11-26)
The research (`04-RESEARCH.md`, Open Questions for the Maintainer) raised five questions. The maintainer chose the recommended option for each:
- **D-32:** **CEF keeps the `cef` crate (D-013) and delay-loads `libcef.dll`.**
  - `.claude/rules/cargo.md` gains an explicit exception for `cef` and `webview2-com`.
  - Every build sets `CEF_PATH` to the `cargo xtask fetch-engines` result, so the crate never downloads CEF itself (D-028 stays true).
  - `libcef.dll` is delay-loaded, so the service and the mpv renderers never load it.
  - If the slice-1 spike shows that delay-load does not work, the fallback is a second executable, `sucrose-cef.exe`, as the CEF renderer and subprocess; record that outcome in `docs/DECISIONS.md`.
  - If the `cef` crate has no working Windows x86 build, CEF is reported as missing on x86 (D-027, D-002).
  - **Reversibility:** costly — the build setup and the renderer process model depend on it.
- **D-33:** **Concurrent web wallpapers: the first running web instance per engine uses the persistent profile**, guarded by a lock file. Every other concurrent instance on that engine gets its own ephemeral profile.
  - localStorage, IndexedDB and cookies therefore persist only for the first instance; volumes stay independent (D-06).
  - Record it in `docs/FEATURES.md`.
  - **Reversibility:** costly — which instance keeps its web data is user-visible.
  - **Amended 2026-11-27 (04-37 D9, maintainer):** with several monitors the persistent profile goes to the primary monitor's instance, not to the first one that locks; see `docs/DECISIONS.md` D-040.
- **D-34:** **`sucrose-sysinfo` becomes an unsafe-allowed platform-provider crate.**
  - A new `docs/DECISIONS.md` entry adds it to the D-011 list, with per-OS `cfg` inside it (PDH, WASAPI, GSMTC, ICMP) and a `// SAFETY:` comment on each block.
  - `sucrose-core` stays free of OS code.
  - Update the places that list the unsafe-allowed crates (CLAUDE.md non-negotiable 5, `.claude/rules/platform-ffi.md`, `docs/ARCHITECTURE.md`) in the same change.
- **D-35:** **Persistent web data lives outside `Cache`**: `<data_dir>\Web\WebView2` and `<data_dir>\Web\Cef` (the maintainer's: `%APPDATA%\Sucrose\Web\...`), so the Phase 5 cache cleaning never deletes a wallpaper's localStorage.
  - The D-33 ephemeral profiles are not kept across runs; where they live is the planner's choice.
  - **Reversibility:** one-way — every later version reads this folder; moving it needs a migration. **Confirmed by the maintainer on 2026-11-26.**
- **D-36:** **Remote and Virtual rules (D-23): a spike in slice 6 tries `Win32_ProcessStartTrace` on the maintainer's non-elevated session.**
  - If the subscription is denied, the fallback is a bounded ToolHelp snapshot every 2 s, taken only while the Remote or Virtual rule is not `Resume` (the legacy cadence at native cost).
  - Record the outcome in `docs/FEATURES.md`.
  - This relaxes D-23's "not the legacy 2 s full process scan" only for that fallback.

### Claude's Discretion
- Crate layout under `docs/ARCHITECTURE.md`: the `sucrose-engine` trait and one crate per engine (for example `sucrose-engine-web` with WebView2 and CEF backends, `-vlc`, `-gif`, `-mf`), `sucrose-sysinfo` for data collection. Where the performance governor lives (a service module that does not start when off, D-008).
- IPC messages for engine choice, placement, properties, compatible data and rule state (append-only, `PROTOCOL_VERSION` / `PORTAL_PROTOCOL_VERSION`). Which process writes the property working copy: the service as single writer (Phase 3 D-11 spirit) or the Portal.
- CEF version pin and `xtask/engines.toml` entries for CEF and libVLC per architecture (x86, x64, ARM64; D-027), `bindgen` for libVLC (as `bindgen_mpv.rs`), the `cef` crate and `webview2-com` (D-013). License texts and source offers follow D-028.
- Built-in GIF/APNG/WebP renderer technique (GPU or CPU presentation, frame decoding and memory bound) and the Media Foundation player, within the low-resource rule.
- The best-effort web/URL sync technique (D-04) and the sync tolerance for each time-based engine.
- The stable monitor id source (D-08) and the settings shape of per-monitor assignments.
- Fallback order for each type (D-11) and how "chosen engine is back" is detected.
- Live-apply cadence in the editor (for example throttled updates while a slider drags, debounced file write), the colour picker control, `filedropdown` copy and delete rules (legacy access and lock checks), Restore Default / Refresh / Delete Copy semantics as in the legacy app.
- Input forwarding (WAPI-07) through the legacy `InputType`, `InputModuleType` (RawInput) and `InputDesktop` semantics.
- PLAY-04 "others silent" detection: audio session notifications or the legacy poll at `VolumeSilentSensitivity` seconds (the maintainer's is 10).
- Generated pages (`GifContent.html`, `VideoContent.html`, `YouTubeContent.html`) reproduced from the legacy ones for FMT-07 compatibility; fixture pages for the JS API.
- Test themes for URL, YouTube (3 in Showcase) and Application (none locally; a small test app or Unity build). They are prepared under `SUCROSE_DATA_DIR`, never in the maintainer's library.
- Per-engine RAM/CPU measurements from release builds against the C# engines (`cargo xtask measure`), recorded in `docs/MEASUREMENTS.md`.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Legacy behavior (read-only reference for parity)
- `docs/legacy/engines.md`
  - §1: wallpaper type × engine matrix, generated pages, `Host` per engine.
  - §3: display modes, stretch per engine, DPI.
  - §4: pause, volume, loop, shuffle, sound rules.
  - §5: input forwarding.
  - §6: JavaScript API, §6a properties, §6b compatible API, §6c generated-page functions.
  - §7: property system and built-in sets.
  - §8: YouTube, URL, Application.
  - §9: CEF server, engine settings, Chromium switches, prerequisite checks.
  - §10: lifecycle.
  - Porting notes.
- `docs/legacy/services.md`
  - §1.1: performance conditions, order, debounce, defaults.
  - §1.2: collected data, payload keys, audio visualizer algorithm.
  - §1.3: how data reaches engines.
  - §6: `Sucrose.Property` editor behavior.
- `docs/legacy/formats.md`
  - §1.3: Engine.json, Backgroundog.json and Warehouse.json keys.
  - §3: `SucroseInfo.json`, `SucroseProperties.json`, `SucroseCompatible.json`.
  - §5: legacy IPC payloads.
  - §6: enums.
- `docs/legacy/portal.md`: Settings → Performance and Wallpaper pages, DisplayPreferences dialog, LibraryCard Customize enable rule.

### Decisions and parity
- `docs/DECISIONS.md`
  - D-002 (capabilities, never faked), D-006 (built-in engines), D-007 (compatibility).
  - D-008 (process model, optional modules), D-009 (one IPC), D-011 (unsafe isolation), D-012 (threading).
  - D-013 (bindgen + libloading, `webview2-com`, `cef` crate).
  - D-017 (secure by default), D-019 (verified installers), D-021 (user-editable browser switches).
  - D-024 (defaults stay), D-027 (architectures), D-028 (bundled engines, `fetch-engines`).
  - D-030 (master clock), D-032 (settings file, service as single writer), D-033 (Portal IPC).
- `docs/FEATURES.md`: parity rows for every type, engine, display mode, JS API, property and performance item; behavior changes from this phase are recorded here.
- `docs/ARCHITECTURE.md` (Engines, Processes, Workspace layout): the `Engine` trait sketch and crate rules.
- `docs/PORTING.md`: porting procedure and NuGet → crate mapping.
- `docs/GPUI.md`: UI lessons for the Portal, the editor window and Display Preferences.
- `docs/MEASUREMENTS.md`: where per-engine RAM/CPU numbers go.

### Planning
- `.planning/ROADMAP.md` Phase 4: goal, five success criteria, notes (legacy bugs fixed, not ported).
- `.planning/REQUIREMENTS.md`: TYPE-02..06, ENG-02..07, DESK-02..05, PLAY-01..05, PERF-01..04 and PERF-06..09, WAPI-01..10, PROP-01..05, FMT-03, FMT-07, SEC-02.
- `.planning/phases/02-m1-video-wallpaper-on-the-desktop-windows/02-CONTEXT.md`: renderer per monitor, sync, fullscreen rule and scope, restart budget.
- `.planning/phases/03-m2-service-ipc-and-portal-connected/03-CONTEXT.md`: settings file, service as single writer, Portal scope rules (D-15..D-18), Use transition (D-26).

### Rules
- `CLAUDE.md`, `.claude/rules/platform-ffi.md`, `.claude/rules/cargo.md`, `.claude/rules/rust.md`, `.claude/rules/docs.md`.

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/sucrose-engine-mpv`: `loader.rs` (search next to the exe, then absolute `PATH` entries, D-028), `sync.rs` (follower correction toward the master clock), `player.rs`, `config.rs`. The model for the libVLC loader and for clock-following in other engines.
- `apps/sucrose/src`
  - `service.rs`: renderer orchestration, master election (D-030).
  - `supervisor.rs`: restart with backoff and bound (Phase 2 D-22).
  - `topology.rs`: monitors and hot-plug.
  - `fullscreen.rs`: the 5/3 debounced rule with scope; the starting point of the performance governor.
  - `render.rs`: the renderer process.
  - `modules.rs`: optional modules that do not start when off.
  - `settings_host.rs`: the single settings writer.
  - `portal_link.rs`: Portal protocol with `RuleState` / `RuntimeState`.
- `crates/sucrose-ipc` (`protocol.rs`: `ToService`, `ToRenderer`, `Assignment`, `PlaybackSettings`, `ClockTick`; `portal.rs`): extend append-only.
- `crates/sucrose-config/src/model.rs`: typed `Engine` and `Backgroundog` sections already migrated (engine per type with allowed lists, `cef_arguments` / `web_arguments`, `DisplayScreenType`, `ScreenDevice`, `FullScreenScope`, `PauseKind`, `InputType`, volume rules, developer keys, thresholds) and `Warehouse` time flags.
- `crates/sucrose-core/src/theme.rs` (`WallpaperType` with legacy ordinals, `SucroseInfo.json` parsing) and `library.rs`.
- `crates/sucrose-platform`: `layout.rs` / `geometry.rs` (desktop attach, monitor rectangles), `os_windows`.
- `xtask/src`: `fetch_engines.rs` + `xtask/engines.toml` (pinned, SHA256-verified engines), `bindgen_mpv.rs` (model for libVLC bindings), `measure.rs` (per-process RAM/CPU/GPU rows), `synth_library.rs`.
- `apps/sucrose-portal/src`
  - `settings/row.rs` with `general.rs` / `personal.rs`: the settings-page pattern for the Wallpaper and Performance pages.
  - `dialogs/`: the dialog pattern for Display Preferences.
  - `toast.rs`: fallback and hint toasts.
  - `library/card.rs`: Use-disabled reasons and hover, where the Customize icon goes.
  - `i18n.rs`: rust-i18n keys named after the legacy keys.

### Established Patterns
- IPC messages are appended, never inserted; the protocol has version constants.
- The service is the only settings writer. The Portal gets snapshots and sends changes (Phase 3 D-11).
- Legacy enums are stored by name; a missing or invalid key falls back to the legacy default.
- Format compatibility is proven with fixtures from real files under each crate's `tests/fixtures/`.
- One renderer process per monitor; crash isolation with a restart budget; reasons go to the log and the tray tooltip.
- `unsafe` only in `sucrose-platform` and engine/FFI crates, each block with `// SAFETY:`.
- Maintainer checkpoints run release builds on their machine with `SUCROSE_DATA_DIR` scratch folders; GUI checks never synthesize input.

### Integration Points
- The Use flow: the LoadSource path without a restart for the same engine; a restart when the engine changes (Phase 3 D-26).
- The card Use-disabled rule for non-Video types (Phase 3 D-17), lifted per slice.
- The header action slot for Display Preferences (Phase 3 D-15).
- The settings pages for the Wallpaper and Performance keys.
- The tray tooltip and icon state for rule status.

</code_context>

<specifics>
## Specific Ideas

- The maintainer's legacy `Engine.json` (read-only):
  - engine choices: `Web` / `Url` / `YouTube` = `CefSharpLive`, `Gif` / `Video` = `MpvPlayerLive`;
  - placement: `DisplayScreenType` `PerDisplay`, `ScreenDevice` `\\.\DISPLAY1`, `ScreenType` `DisplayBound`, `StretchType` `UniformToFill`;
  - developer: `DeveloperMode` true, `DeveloperPort` 0;
  - sound and input: `VolumeSilentSensitivity` 10, `InputDesktop` true, `WallpaperVolume` 100;
  - other: `StayAwake` true, `HardwareAcceleration` true;
  - `CefArguments` / `WebArguments` equal to the legacy defaults.
- The maintainer's `Backgroundog.json`:
  - `PausePerformanceType` `Light`;
  - Lock / Sleep / Console / Session = `Close`, ScreenSaver = `Pause`, every other rule = `Resume`;
  - `GraphicAdapter` "NVIDIA GeForce RTX 3050 Laptop GPU", `NetworkAdapter` "Intel[R] Wi-Fi 6 AX201 160MHz".
- With the real data, the first Phase 4 run therefore:
  - plays the selected theme on DISPLAY1 only;
  - opens no DevTools and no debugging port;
  - starts the performance governor, because Lock, Sleep, Console, Session and ScreenSaver are not `Resume`, and reads only their signals; the CPU, GPU, memory and network rules are all `Resume`, so no counters are sampled for them.
- Library `H:\Sucrose`: 80 Video, 8 Web, 2 GIF themes. 7 have `SucroseProperties.json`, only 1 has `SucroseCompatible.json`. There are no URL, YouTube or Application themes in the library. Showcase: 17 Web, 3 YouTube.
- 34 C# property copies in `%APPDATA%\Sucrose\Cache\Properties` (for example `<theme>MpvPlayer`, `<theme>VlcPlayer`) to carry over once (D-20).
- The maintainer's words on Duplicate: "like the video engines, a separate instance on every screen; if YouTube, video or GIF run as wallpapers, syncing them is not hard; for YouTube, video and GIF the time can be set forward or back from JS", and Web/URL "too, if we can".
- The maintainer's words on sound: every wallpaper may play; there is already a global volume; add a volume setting to the customization options of video and YouTube wallpapers, and give Web/URL wallpapers a customization option where sound can be turned down or off. Web themes with their own `SucroseProperties.json` keep it.

</specifics>

<deferred>
## Deferred Ideas

- Decoding once and sharing frames across monitors instead of one decode per renderer (raised in Phase 2): still deferred. The maintainer chose one instance per monitor for Duplicate on every engine (D-04).
- Considered and not chosen, kept for the record:
  - mirroring one web instance across monitors;
  - per-monitor volume levels;
  - per-theme web origins;
  - "strongest action wins" for overlapping performance conditions;
  - a separate Engines settings page.

</deferred>

---

*Phase: 04-m3-engines-and-the-wallpaper-api*
*Context gathered: 2026-11-25*

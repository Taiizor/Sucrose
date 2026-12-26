# Roadmap: Sucrose (Rust rewrite)

## Overview

Sucrose is rewritten from scratch in Rust on `develop-rust`, Windows first, then macOS and Linux (D-002). The phases follow the maintainer's milestones M0–M7 (formerly kept in `docs/ROADMAP.md`), one phase per milestone: a green cross-platform foundation, one video wallpaper on the Windows desktop, the service and the Portal connected over IPC, every engine with the compatible web wallpaper API, the remaining product features with an own installer and updater, then macOS, Linux and the parity sign-off. Each phase is a usable vertical slice; existing users keep their themes, store, web wallpapers and settings, and the new app uses less memory and CPU than the C# one.

## Phases

**Phase Numbering:**
- Integer phases (1–8): Phase N is milestone M(N-1)
- No decimal phases are planned

- [x] **Phase 1: M0 — Foundation** - CI is green on Windows, macOS and Linux with stub platform implementations (completed 2026-11-22)
- [x] **Phase 2: M1 — Video wallpaper on the desktop (Windows)** - The selected video theme plays behind the desktop icons on every monitor on Windows through libmpv (completed 2026-11-23)
- [x] **Phase 3: M2 — Service, IPC and Portal connected** - The Portal shows the library and applies wallpapers through a single-instance service; settings migrate and persist (completed 2026-11-25)
- [x] **Phase 4: M3 — Engines and the wallpaper API** - Every wallpaper type and engine on Windows, the compatible web wallpaper API, display modes, property editing and all performance rules (completed 2026-12-02)
- [x] **Phase 5: M4 — Product features** - Store, theme authoring, cycling, lock screen, 25 languages, integrations and an own signed installer and updater (completed 2026-12-17)
- [ ] **Phase 6: M5 — macOS** - Every feature macOS allows; the rest reported through platform capabilities, never faked
- [ ] **Phase 7: M6 — Linux (X11, then Wayland compositors)** - Every feature Linux allows, X11 first and then Wayland compositors, under the same rule
- [ ] **Phase 8: M7 — Parity sign-off** - Every FEATURES.md row ported or covered by a decision, lower RAM/CPU than the C# app, C# code removed

## Phase Details

### Phase 1: M0 — Foundation
**Goal**: The workspace builds, lints and tests in CI on Windows, macOS and Linux, so every later phase stays cross-platform from its first commit.
**Mode:** mvp
**Depends on**: Nothing (first phase)
**Requirements**: FND-01, FND-02
**Success Criteria** (what must be TRUE):
  1. CI is green on all three OSes with stub platform implementations for macOS and Linux.
  2. A push to `develop-rust` runs `.github/workflows/rust.yml`, and fmt, clippy `-D warnings` and the tests pass on Windows, Ubuntu and macOS, and cargo-deny passes.
  3. `cargo xtask ci` on the maintainer's Windows machine runs the same checks as CI and passes.
  4. CI builds and tests natively on Windows ARM64 (`windows-11-arm`) and Linux ARM64 (`ubuntu-24.04-arm`), the Windows x64 job runs clippy and the tests for `i686-pc-windows-msvc`, and the macOS job checks the `x86_64-apple-darwin` target.
**Plans**: TBD
**Notes**: Closed 2026-11-22 without plans: every other M0 item was already done (PROJECT.md → Validated), and CI runs 44968506512 (FND-01) and 44978158638 (FND-02) are the evidence (`phases/01-m0-foundation/01-VERIFICATION.md`).

### Phase 2: M1 — Video wallpaper on the desktop (Windows)
**Goal**: An existing user's selected video theme plays behind the desktop icons on every monitor on Windows through libmpv, survives shell and monitor changes, and pauses for fullscreen apps.
**Mode:** mvp
**Depends on**: Phase 1
**Requirements**: TYPE-01, ENG-01, DESK-01, DESK-06, DESK-07, PERF-05, TRAY-01, FMT-02, FMT-08, MEAS-01, DESK-12
**Success Criteria** (what must be TRUE):
  1. The selected video plays behind the desktop icons on every monitor.
  2. It survives an explorer.exe restart and monitors being plugged/unplugged.
  3. While a fullscreen game runs it applies the configured action (Pause: pauses and resumes).
  4. CPU and RAM are measured against the C# MpvPlayer engine + Backgroundog and recorded in `docs/MEASUREMENTS.md`.
  5. On a machine with the C# app installed, Sucrose plays the theme selected there (read from the legacy `Library.json` and `General.json`, which stay unchanged), sharp at each monitor's DPI, and the tray icon's Quit stops it.
**Plans**: 29/29 plans complete (02-16 to 02-26: gap closure from UAT; 02-27 to 02-29: gap closure from verification)
Plans:
**Wave 1**
- [x] 02-01-PLAN.md — libmpv delivered: `cargo xtask fetch-engines` (pinned, SHA256-verified), committed bindgen bindings, D-18 loader; apps/sucrose tracked by git

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 02-02-PLAN.md — D-028 recorded across the docs after the maintainer decides the libmpv pin source and signs off the GPL build

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 02-03-PLAN.md — tracer: the service names the theme selected in the C# install (`sucrose-config` legacy reader core, read-only)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 02-04-PLAN.md — all D-09 legacy settings with legacy defaults and clamps, fixtures from the real files

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 02-05-PLAN.md — `sucrose-ipc`: single instance and the service ↔ renderer channel, per-user pipe ACL

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 02-06-PLAN.md — tracer: the renderer surface sits behind the icons on the primary monitor (24H2-aware attach, PMv2, layout classifier)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 02-07-PLAN.md — tracer: the selected video plays on that surface (bundled libmpv via wid, hardening, D-20 exit path)

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 02-08-PLAN.md — SucroseInfo.json round-trip, D-13 gate, date-based version scheme (maintainer decision, D-029)

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 02-09-PLAN.md — tray icon with Quit, failure reasons in the tooltip, AppVisible honored

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 02-10-PLAN.md — renderer supervision: job object, bounded crash restarts (D-22)

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 02-11-PLAN.md — Engine.json settings to mpv (volume, loop, stretch, hwdec, screen area), user mpv config, pause/volume controls

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 02-12-PLAN.md — one renderer per monitor; hot-plug/DPI diffs; explorer.exe restart recovery via TaskbarCreated

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 02-13-PLAN.md — fullscreen rule with the configured action (Pause/Close/Resume), both scopes

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 02-14-PLAN.md — cross-monitor sync: master clock, follower drift correction, audio only on the master

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 02-15-PLAN.md — `cargo xtask measure`, MEAS-01 rows vs the C# app, M1 docs close-out, verification scope

**Gap closure from UAT** *(gap_closure plans; 02-16 to 02-22 in their own waves 1–7, 02-23 to 02-26 in waves 1–4, and the plan for the behavior chosen at the 02-26 checkpoint is written after that decision; run with `/gsd-execute-phase 2 --gaps-only`)*
- [x] 02-16-PLAN.md — gap wave 1: sent display and shell messages reach the service at once; WorkerW-aware attach and an order guard after explorer.exe restarts (G-02-2d, G-02-2a)
- [x] 02-17-PLAN.md — gap wave 2: GPU preference, platform part (DESK-12): GpuPreference setting, UserGpuPreferences write with the legacy merge rules, DXGI adapter list, gpu_preference capability (G-02-2b)
- [x] 02-18-PLAN.md — gap wave 3: GPU preference wired (DESK-12): Engine.json GraphicPreference applied to sucrose.exe before the renderers start, adapter logged, docs (G-02-2b)
- [x] 02-19-PLAN.md — gap wave 4: renderers count once their first frame shows; master policy chosen by the maintainer and recorded in DECISIONS.md (G-02-2c)
- [x] 02-20-PLAN.md — gap wave 5: follower controller converges to the same frame, drift summary (G-02-2c)
- [x] 02-21-PLAN.md — gap wave 6: measure records each process's GPU adapter and refuses cross-GPU rows; C# re-measured (G-02-6)
- [x] 02-22-PLAN.md — gap wave 7: Rust re-measured on the same GPU, MEAS-01 rows replaced, mpv options kept unless measured otherwise (DECISIONS.md entry if changed) (G-02-6)
- [x] 02-23-PLAN.md — gap round 2, wave 1: every surface placement (move and attach) is checked against its target and the shell's desktop window and logged with a verdict (G-02-7)
- [x] 02-24-PLAN.md — gap round 2, wave 2: the surface follows the shell's desktop window when explorer moves it (WinEvent location watch, no polling); FEATURES note (G-02-7)
- [x] 02-25-PLAN.md — gap round 2, wave 3: every surface is re-placed after every applied display change, as the legacy app does (G-02-7)
- [x] 02-26-PLAN.md — gap round 2, wave 4: maintainer runs the instrumented build through UAT 7(c) and an origin-only change; decision on what a monitor shows while explorer leaves it outside its desktop window (G-02-7 stays open until the plan written after this decision)
**Gap closure from verification** *(gap_closure plans 02-27 to 02-29 in waves 1–2; 02-29 is maintainer-run; run with `/gsd-execute-phase 2 --gaps-only`)*
- [x] 02-27-PLAN.md — verification round, wave 1: a late report of a removed monitor's renderer or of a renderer the fullscreen rule closed no longer changes the tray status (WR-19); FEATURES Video row and service doc comments follow (IN-25, IN-28)
- [x] 02-28-PLAN.md — verification round, wave 2: the maintainer's 'wait' on G-02-7 recorded as an accepted limitation in docs/FEATURES.md and docs/DECISIONS.md D-031 (WR-20); G-02-7 stays open
- [x] 02-29-PLAN.md — verification round, wave 2: RAM/CPU of the final M1 build (checked placement, location watch, re-place-all) measured on a release build and recorded in docs/MEASUREMENTS.md (MEAS-01)
**Notes**: Criteria 1–4 are the "Done when" list of M1 from the former `docs/ROADMAP.md`. The desktop surface must handle the Windows 11 24H2 Progman/WorkerW hierarchy. libmpv ships inside the Sucrose package — `cargo xtask fetch-engines` places the pinned, hash-verified build next to the exe — and is loaded at runtime (D-028, D-013); detection with hints for the WebView2 Runtime and VC++ Redist is ENG-06 in Phase 4. `SucroseInfo.json` fixtures come from real themes with personal data removed. Measure in a release build. DESK-12 (GPU preference) was pulled in from Phase 5 by the UAT decision (test 6): on hybrid-GPU laptops the video engine needs it.

### Phase 3: M2 — Service, IPC and Portal connected
**Goal**: The service and the Portal work as one app: the user picks a theme in the Portal's library, "Use" applies it through the service, settings migrate from the C# install and persist, and Sucrose can start with the OS.
**Mode:** mvp
**Depends on**: Phase 2
**Requirements**: ARCH-01, ARCH-02, ARCH-03, ARCH-04, ARCH-05, FMT-01, FMT-06, TRAY-03, TRAY-05, LIB-01, LIB-02, LIB-03, LIB-04, LIB-06, LIB-08, LIB-09, UI-01, UI-02, UI-03, UI-05, UI-07
**Success Criteria** (what must be TRUE):
  1. On first run the Portal shows the library with the showcase themes copied in and corrupt or incompatible themes handled as in the legacy app; the user can sort, search and page through it, see hover previews and move it to another folder, and "Use" on a video theme makes it play on the desktop through the service.
  2. With an existing C# install, every legacy `Setting/*.json` value except `Donate.json` and the documented exclusions (runtime state, write-only system information, the removed GitHub token and store server; listed in `docs/FEATURES.md`) is in the new settings after first run, the data folder keeps its legacy layout, a setting changed in the Portal survives a restart, and killing Sucrose during a write never leaves a corrupt settings file. Legacy `Setting/*.json` files are only read during migration; they are never modified or deleted, so the C# app keeps working side by side.
  3. Starting the service or the Portal a second time reuses the running instance, Exit closes every Sucrose process, and a renderer that keeps crashing is restarted a bounded number of times and then stopped, never in a loop.
  4. An optional module the user turns off starts no thread and does no polling, and with "start with the OS" on, Sucrose starts after sign-in and resumes the wallpaper.
  5. The Portal follows light, dark or the OS theme with its Mica/Acrylic backdrop and optional background image, has header actions, search, a status bar and Help/About, and scrolling through a large library keeps its memory bounded (release build, recorded in `docs/MEASUREMENTS.md`).
**Plans**: 50/50 plans complete
Plans:
**Wave 1**
- [x] 03-01-PLAN.md — Settings tracer: Setting/Sucrose.json migrated once, atomic store with .bak and kill test, service reads it (D-032)
- [x] 03-02-PLAN.md — Library scan core: legacy validity rules, path containment, case-insensitive Type, sort, search, URL check
- [x] 03-03-PLAN.md — Localization: cargo xtask localize, legacy-keyed English strings, new keys, rust-i18n in the Portal, deny.toml

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 03-04-PLAN.md — General, Portal, Library and Warehouse keys typed and migrated, D-21 theme/backdrop split, LIB-01 and FEATURES wording
- [x] 03-05-PLAN.md — cargo xtask synth-library: synthetic libraries with prepared settings for Portal runs and D-25

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 03-06-PLAN.md — Portal protocol on the one endpoint: PortalHello routing, registry, AlreadyOpen, endpoint per data folder, test harness (D-033)
- [x] 03-26-PLAN.md — Engine, Backgroundog, Cycling, Hook and Update keys typed and migrated, D-05 exclusions and stale names, ROADMAP/FMT-01/FEATURES wording (split from 03-04)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 03-07-PLAN.md — Settings host: validated, atomic, broadcast changes that persist across restarts

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 03-08-PLAN.md — Portal connects: starts the service with --no-portal, banners, reconnect, single instance, strict arguments

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 03-09-PLAN.md — Use through the service: LoadSource into running renderers, refusals, budget reset, runtime state
- [x] 03-10-PLAN.md — Library grid with card-size thumbnails and the bounded, released thumbnail cache

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 03-11-PLAN.md — Checkpoint: maintainer verifies the no-black-frame Use transition (D-26)

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 03-12-PLAN.md — Use from a card: spinner, Selected pill, disabled reasons, keyboard, toasts
- [x] 03-13-PLAN.md — Optional modules start nothing when off; live tray toggle; memory report while the Portal is connected

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 03-14-PLAN.md — Header search, pagination with the legacy scheme, sort and layout live, empty and error states

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 03-15-PLAN.md — Lifecycle: second launch opens or focuses the Portal, legacy Launcher start rule, D-13 exit, foreground handoff

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 03-16-PLAN.md — Tray menu Open Sucrose and Close Applications/Exit; Close Applications ends every Sucrose process

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 03-17-PLAN.md — Theme mode with toggle and OS following, backdrop by capability, background image layer

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 03-18-PLAN.md — Status bar with memory total and quotes, Premium, Help and About, tray hint dialog

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 03-19-PLAN.md — Hover previews: capped card-size GIF, one at a time, released on leave

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 03-20-PLAN.md — Settings mode: General and Personal pages with the Phase 3 keys

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 03-21-PLAN.md — Showcase copy tracked in the new settings; corrupt themes to the recycle bin

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 03-22-PLAN.md — Library move: verified rename or copy, rollback, nested refusal, wallpaper restart

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 03-23-PLAN.md — Start with the OS: own Run value, LaunchAgent, XDG autostart; legacy entry detection (D-034)

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 03-24-PLAN.md — Checkpoint: Portal memory sampled while the maintainer pages the real and the 500-theme library (D-25)

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 03-25-PLAN.md — UI-07 judged and recorded in MEASUREMENTS.md; ARCHITECTURE, FEATURES and GPUI updated for M2

**Cross-cutting constraints:** <!-- gsd:generated -->
- The clock starts only after the maintainer replied 'start' to the ready checkpoint; the continuation starts the Portal and the sampler about 30 s later at most and returns the exact local start time at once, so no time runs while a checkpoint is in transit
- Rounds, first page and final value come from the Portal's own page log (03-36 --portal-log), not from fixed windows; the maintainer pages at their own pace and ends the run by closing the Portal after at least 30 s idle on page 1
- Hover previews animate during the run (the Portal log has 'preview playing' lines; the maintainer confirms)
- The 'page shown' lines carry 03-40's heap_allocated_mb, heap_committed_mb, gpu_local_mb and gpu_non_local_mb, and the summary's attribution line (growth of video memory, held heap and allocator retention against the private growth, with its verdict) goes into the SUMMARY with the numbers, so 03-39 can confirm the atlas cause or pick a named follow-up
- The run uses a scratch data folder; the real settings and library are only read; the preview switch is edited only in the scratch Sucrose.json
- Afterwards no sucrose.exe or sucrose-portal.exe is left running (taskkill, confirmed with tasklist)
- The result is judged by the D-25 rule as recorded for rows 16-17 of docs/MEASUREMENTS.md (final at most first page + 48 MiB and round 3 end at most round 1 end x 1.05, on working set and private bytes) and recorded there as a new row with a reading paragraph, pass or FAIL; no cap or code is changed after the run
- The maintainer reports whether thumbnails appeared without a visible stall while paging and scrolling, and whether the previews animated ('preview playing' count in the SUMMARY and the row)

**Gap closure (2026-11-24, from 03-VERIFICATION.md gaps and 03-REVIEW.md CR-01, CR-02, WR-01..WR-08)**

**Gap wave 1**
- [x] 03-27-PLAN.md — Images released inside a window update leave GPUI's atlas (paging-memory leading cause, atlas::release_image, GPUI tests)
- [x] 03-30-PLAN.md — CR-02: an unreadable Sucrose.json is retried and never restored or migrated over
- [x] 03-31-PLAN.md — WR-01, WR-03, WR-07: library move exclusive with maintenance, quiet fleet, printable status text
- [x] 03-34-PLAN.md — WR-08: the new source starts only after its own file loaded
- [x] 03-35-PLAN.md — WR-05: turning startup off never leaves setting and Run value disagreeing

**Gap wave 2** *(blocked on gap wave 1)*
- [x] 03-28-PLAN.md — Hover previews animate (card element id, frame test, diagnostics, maintainer hover run)
- [x] 03-29-PLAN.md — CR-01: one pixel-area limit for thumbnails, background image and preview GIF
- [x] 03-32-PLAN.md — WR-02: no Portal request acts while quitting; exit waits for a library move
- [x] 03-36-PLAN.md — D-25 rounds from the Portal's page log; WR-06 canonical synth-library guard

**Gap wave 3** *(blocked on gap wave 2)*
- [x] 03-33-PLAN.md — WR-04: a Portal dropped for a full queue is disconnected; every Portal end re-checks the exit rule

**Gap wave 4** *(blocked on gap wave 3)*
- [x] 03-40-PLAN.md — SC5 growth-source attribution: heap and video memory on the page log, attribution verdict in the D-25 summary

**Gap wave 5** *(blocked on gap wave 4)*
- [x] 03-37-PLAN.md — Checkpoint: D-25 scenario 1 rerun on the real library (ready gate, page-log rounds, attribution)

**Gap wave 6** *(blocked on gap wave 5)*
- [x] 03-38-PLAN.md — Checkpoint: D-25 scenario 2 rerun on the 500-theme library (attribution)

**Gap wave 7** *(blocked on gap wave 6)*
- [x] 03-39-PLAN.md — Record and judge the reruns and their attribution (cause confirmed or named follow-up), close the review ledger, mark LIB-06 and UI-07 on evidence

**Gap closure round 2 (2026-11-25, from 03-UAT.md gaps G-03-5, G-03-6, G-03-8 and the blocked test 10)**

**Gap round 2, wave 1**
- [x] 03-41-PLAN.md — G-03-5: clear gpui-component's opaque base Root fill while a backdrop is active, deferred until the Root exists; real-screen None/Acrylic check; GPUI.md lesson

**Gap round 2, wave 2** *(blocked on wave 1)*
- [x] 03-42-PLAN.md — G-03-6, G-03-8: thumbnails for the rows in view plus one row ahead (no first-64 cap), wanted thumbnails kept in the bounded cache, grid scrollbar, static placeholder for cards that are not loading

**Gap round 2, wave 3** *(blocked on wave 2)*
- [x] 03-43-PLAN.md — Checkpoint: the maintainer checks the backdrop (Acrylic, Mica, Tabbed, None; Light and Dark), the 100-per-page library while scrolling, and hover previews with Library Preview on

**Gap round 2, wave 4** *(blocked on wave 3)*
- [x] 03-44-PLAN.md — Checkpoint: D-25 scenario 2 rerun on the in-view thumbnail path (UAT test 10, ready gate, page-log rounds), recorded in MEASUREMENTS.md

**Gap closure round 3 (2026-11-25, from 03-VERIFICATION.md gaps "SC5 backdrop" and "grid scrollbar", the behavior-unverified SC5 memory item, and 03-REVIEW.md WR-14, WR-15, WR-16)**

**Gap round 3, wave 1**
- [x] 03-45-PLAN.md — WR-14: Opaque before a changed backdrop, DWM system backdrop type set and reset through sucrose-platform (Platform::set_window_backdrop) with the HRESULT logged as dwm_result

**Gap round 3, wave 2** *(blocked on wave 1)*
- [x] 03-46-PLAN.md — WR-15: grid scrollbar mounted beside the scroll area (GPUI layout tests), docs say it is unconfirmed until 03-47; WR-16: rows in view from an offset clamped to the content, settled on the next frame after a shrink or resize (layout and GPUI tests), before the D-25 rerun

**Gap round 3, wave 3** *(blocked on wave 2)*
- [x] 03-47-PLAN.md — Checkpoint: the maintainer judges Mica, Tabbed, Acrylic and None (both directions, Dark and Light, active window), the grid scrollbar with "Always show scrollbars" off and on, and the thumbnails after a resize (WR-16); frame-extension verdict by rule with a next step for every verdict (backdrop_next: closed, 03-48 or replan); docs corrected

**Gap round 3, wave 4** *(blocked on wave 3)*
- [x] 03-48-PLAN.md — Only when 03-47 records frame_extension: needed: extend the DWM frame into the client area for Mica and Tabbed

**Gap round 3, wave 5** *(blocked on wave 4)*
- [x] 03-49-PLAN.md — Checkpoint, only after a frame extension: the maintainer judges the four backdrops again

**Gap round 3, wave 6** *(blocked on wave 5)*
- [x] 03-50-PLAN.md — Checkpoint: D-25 scenario 2 rerun on the final thumbnail and scrollbar path (UAT test 10, ready gate, page-log rounds), recorded in MEASUREMENTS.md
**UI hint**: yes
**Notes**: `apps/sucrose-portal` is built from scratch; `exp/GPUI/Sucrose.Portal` is not its base. Runtime state (pause/close flags, ports) travels over IPC and is never stored in settings. Only Video themes can play until Phase 4 adds the other engines. The bounded thumbnail cache built here (UI-07) is reused by the store in Phase 5. Normal startup only; the priority and scheduled-task modes are TRAY-04 in Phase 5 (the M2 checklist said "Task Scheduler option later").

### Phase 4: M3 — Engines and the wallpaper API
**Goal**: Every wallpaper type plays on Windows on every engine that supports it, existing web wallpapers work unchanged with the C#-compatible JavaScript API, and display modes, property editing and the performance rules match or improve on the C# app.
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: TYPE-02, TYPE-03, TYPE-04, TYPE-05, TYPE-06, ENG-02, ENG-03, ENG-04, ENG-05, ENG-06, ENG-07, DESK-02, DESK-03, DESK-04, DESK-05, PLAY-01, PLAY-02, PLAY-03, PLAY-04, PLAY-05, PERF-01, PERF-02, PERF-03, PERF-04, PERF-06, PERF-07, PERF-08, PERF-09, WAPI-01, WAPI-02, WAPI-03, WAPI-04, WAPI-05, WAPI-06, WAPI-07, WAPI-08, WAPI-09, WAPI-10, PROP-01, PROP-02, PROP-03, PROP-04, PROP-05, FMT-03, FMT-07, SEC-02
**Success Criteria** (what must be TRUE):
  1. User can set GIF (also APNG and WebP), Web, URL, YouTube and Application themes besides Video; with no engine installed, GIF and Video still play through the built-in renderers; installed WebView2, CEF, libmpv and libVLC are detected, missing ones show install hints, and the user picks the engine per wallpaper type with a reported fallback.
  2. Existing web wallpapers and the fixture pages work unchanged on WebView2 and CEF: they receive property calls, `SucroseCompatible.json` templates, system, BIOS and motherboard data, the audio spectrum, now-playing data and forwarded mouse and keyboard input with the legacy payloads, and a page cannot read files outside its theme folder.
  3. User can show a wallpaper per display, spanned or duplicated, put a different wallpaper on each monitor, and choose the working area or the full display bounds and a stretch mode, with every engine.
  4. Changing a value in the properties editor (all ten control types, texts in the user's language) changes the running wallpaper immediately; the user can restore defaults, turn on developer mode with a remote debugging port, and add, remove or reset web engine arguments.
  5. Each performance condition (lock, sleep, user switch, screen saver, focus, fullscreen, CPU/memory/GPU, network, battery, remote desktop/VM) runs its configured Close, Pause or Resume with the legacy timings; pausing goes through the engine and never suspends processes; volume, loop, shuffle and the two sound rules apply to every engine.
**Plans**: 91/91 plans complete (Round A = D-31 slice 1, 04-01..04-21, executed; Round B = D-31 slices 2 and 3, 04-22..04-38, planned, plus 04-39, the re-check of the failed 04-37 steps after the debug batch, planned 2026-11-28; Round C = D-31 slices 4 and 5, 04-40..04-56, planned 2026-11-28; Round D = D-31 slice 6, performance and sound rules, 04-57..04-71, planned 2026-11-29; Round E = D-31 slices 7 and 8, libVLC, Media Foundation and Application wallpapers, 04-72..04-81, planned 2026-11-30; the 04-82 scope = the built-in player's frame-server mode for DESK-05, 04-82..04-83, planned 2026-12-01, 04-CONTEXT D-31 "Planning rounds"; gap closure = 04-84..04-91 from 04-VERIFICATION.md gaps 1 and 2 and the decided items, planned 2026-12-01, 04-CONTEXT D-31 "Gap closure scope")
Plans:
**Wave 1**
- [x] 04-01-PLAN.md — D-32 CEF delay-load spike, part 1: pinned CEF via fetch-engines and CEF_PATH, delay-loaded libcef.dll, CEF subprocess routing, fixture Web library
- [x] 04-03-PLAN.md — SucroseProperties.json and SucroseCompatible.json models with real and showcase fixtures (FMT-03)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 04-02-PLAN.md — D-32 gate verdict: a Web theme plays in a windowed CEF browser on the desktop surface; D-036 and the rule exceptions

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 04-04-PLAN.md — sucrose-engine: engine identities (D-10), availability, choose_engine with the D-11 fallback order, shared clock follower

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 04-05-PLAN.md — Engine trait: mpv and CEF behind one renderer host, Assignment names the engine

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 04-06-PLAN.md — Virtual origin https://sucrose.wallpaper.engine/ with one tested resolver, Range, traversal refused (D-14, SEC-02)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 04-07-PLAN.md — Web profiles in <data_dir>/Web/Cef (D-33, D-35), TLS validation by default (D-12), D-037 and D-038

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 04-08-PLAN.md — Chromium switches (CefArguments model, Sucrose switches, merge) and developer mode/port/OpenDevTools on CEF (D-17, D-13)

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 04-09-PLAN.md — JS API on CEF: PropertyListener calls, filedropdown, non-data compatible keys, Light pause inside the page

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 04-10-PLAN.md — On-demand data hub and sucrose-sysinfo (Date), D-24 decoupling, D-039 (D-34)

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 04-11-PLAN.md — Memory, Processor, Bios and Motherboard data groups with legacy payloads

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 04-12-PLAN.md — Engine detection (files, VC++ Redist), run-only fallback with log, tray and Portal report (ENG-06, ENG-07)

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 04-13-PLAN.md — Portal: Web cards usable from the service report; Wallpaper page with engine choice

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 04-14-PLAN.md — Portal: Wallpaper group rows (interaction, loop, shuffle, hardware acceleration), live loop/shuffle

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 04-15-PLAN.md — Portal: fallback toast with the one-day snooze, row alert, CEF status line, warning colours (D-11, D-16)

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 04-16-PLAN.md — Portal: certificate switch, CEF arguments editor with service-owned rules, shared Restart prompt (D-12, D-17)

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 04-17-PLAN.md — Portal: Other page Developer group, Open DevTools, developer switch and port (D-13)

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 04-18-PLAN.md — Verified prerequisite install: Authenticode, install worker, install dialog (D-15)

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 04-19-PLAN.md — Input forwarding to CEF: raw input, legacy messages, cursor and InputType/InputDesktop filters (WAPI-07)

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 04-20-PLAN.md — Maintainer checkpoint: 8 Web themes and fixture pages on a release build; marks the Round A completions

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 04-21-PLAN.md — Maintainer measurement: CEF against C# CefSharp RAM/CPU into MEASUREMENTS.md

**Wave 21** *(blocked on Wave 20 completion)*
- [x] 04-22-PLAN.md — WebView2 plays a Web theme from the virtual origin: engine crate, runtime detection, shared reply planner (ENG-02, D-14)

**Wave 22** *(blocked on Wave 21 completion)*
- [x] 04-23-PLAN.md — WebView2 serves the origin like CEF: range replies, traversal and seek fixtures, synth-library --engine (SEC-02 kept)

**Wave 23** *(blocked on Wave 22 completion)*
- [x] 04-24-PLAN.md — The JavaScript API on WebView2 from a shared page module; storage and concurrent profiles (WAPI-01..04, FMT-07, D-33)

**Wave 24** *(blocked on Wave 23 completion)*
- [x] 04-25-PLAN.md — WebView2 switches, debugging port, developer mode, certificates and input (WAPI-09, WAPI-10, WAPI-07, D-12, D-13, D-17)

**Wave 25** *(blocked on Wave 24 completion)*
- [x] 04-26-PLAN.md — Portal: WebView2 row, status line and Arguments editor, SettingChange::WebArguments (WAPI-10)

**Wave 26** *(blocked on Wave 25 completion)*
- [x] 04-27-PLAN.md — Verified WebView2 Runtime install path; marks ENG-06

**Wave 27** *(blocked on Wave 26 completion)*
- [x] 04-28-PLAN.md — Audio spectrum: WASAPI loopback and the legacy visualizer, only while a page wants it (WAPI-05)

**Wave 28** *(blocked on Wave 27 completion)*
- [x] 04-29-PLAN.md — Now playing from the Windows media session, album art over chunked IPC (WAPI-06)

**Wave 29** *(blocked on Wave 28 completion)*
- [x] 04-30-PLAN.md — Built-in GIF renderer: lazy decode, Direct2D, loop, Light pause, resize; Gif cards usable (TYPE-02)

**Wave 30** *(blocked on Wave 29 completion)*
- [x] 04-31-PLAN.md — Built-in GIF renderer: the four stretch modes and the GDI fallback presenter (DESK-05 part)

**Wave 31** *(blocked on Wave 30 completion)*
- [x] 04-32-PLAN.md — APNG and WebP on the built-in renderer, generated fixtures, TYPE-02 edges and memory bound

**Wave 32** *(blocked on Wave 31 completion)*
- [x] 04-33-PLAN.md — Generated GifContent and VideoContent pages on both web engines, built-in sets with the D-06 volume (WAPI-08, PROP-05 part)

**Wave 33** *(blocked on Wave 32 completion)*
- [x] 04-34-PLAN.md — URL wallpapers on both web engines: ThemeSource, the address gate with the YouTube ids, input (TYPE-04)

**Wave 34** *(blocked on Wave 33 completion)*
- [x] 04-35-PLAN.md — YouTube wallpapers: the legacy IFrame API page, Referer hook (TYPE-05, WAPI-08)

**Wave 35** *(blocked on Wave 34 completion)*
- [x] 04-36-PLAN.md — Portal: Gif Player, Url Engine and YouTube Engine rows, Built-in choice and fallback (ENG-07)

**Wave 36** *(blocked on Wave 35 completion)*
- [x] 04-37-PLAN.md — Maintainer checkpoint: 04-20 reruns on CEF and WebView2 plus the slice 2 and 3 checks; marks the Round B completions

**Wave 37** *(blocked on Wave 36 completion)*
- [x] 04-38-PLAN.md — Maintainer measurement: WebView2 against C# WebView, built-in GIF against mpv and C# mpv, into MEASUREMENTS.md

**Wave 38** *(blocked on Wave 37 completion)*
- [x] 04-39-PLAN.md — Maintainer checkpoint: re-check of the failed 04-37 steps after the debug batch on CEF and WebView2 (DISPLAY9 attached), the D-040 storage check and fast WebView2 switching; marks the open Round B requirements

**Wave 39** *(blocked on Wave 38 completion)*
- [x] 04-40-PLAN.md — Slice-4 spike: monitors carry a stable id (QueryDisplayConfig device path, GDI fallback); DISPLAY9 off/on replug check (D-08, research question 3)

**Wave 40** *(blocked on Wave 39 completion)*
- [x] 04-41-PLAN.md — Slice-4 tracer: two monitors play two themes from Engine.DisplayAssignments; per-theme clock groups; migrated Per display + ScreenDevice keep their meaning; Use on the target monitor; D-042

**Wave 41** *(blocked on Wave 40 completion)*
- [x] 04-42-PLAN.md — Per-monitor state for the Portal: RuntimeState.displays, the target monitor setting, Remove Wallpaper, not-connected assignments and their return (D-02, D-07, D-08)

**Wave 42** *(blocked on Wave 41 completion)*
- [x] 04-43-PLAN.md — Duplicate and Span in the service, the Display Mode setting, the shared time base with the built-in GIF renderer following it; D-043

**Wave 43** *(blocked on Wave 42 completion)*
- [x] 04-44-PLAN.md — Web engines follow the time base: generated Video, GIF and YouTube pages in step, best-effort Web/URL sync shim (D-04)

**Wave 44** *(blocked on Wave 43 completion)*
- [x] 04-45-PLAN.md — Screen Layout and Stretch Mode rows, applied live (DESK-04, DESK-05 part)

**Wave 45** *(blocked on Wave 44 completion)*
- [x] 04-46-PLAN.md — Portal: Display Preferences dialog and header action (canvas, Placement Mode, target, Remove, Not connected)

**Wave 46** *(blocked on Wave 45 completion)*
- [x] 04-47-PLAN.md — Portal: monitor badges on cards and the Display Preferences FEATURES row

**Wave 47** *(blocked on Wave 46 completion)*
- [x] 04-48-PLAN.md — Slice-5 spike and tracer: the properties editor as a second Portal window by the taskbar; one slider change through the service (D-20 import, working copy) to a CEF wallpaper

**Wave 48** *(blocked on Wave 47 completion)*
- [x] 04-49-PLAN.md — Working copies of every web wallpaper (Base, WebView, CefSharp), start from the copy, live changes on WebView2 and generated pages

**Wave 49** *(blocked on Wave 48 completion)*
- [x] 04-50-PLAN.md — The mpv property set with the D-06 volume, legacy apply rules, refused unsafe mpv properties

**Wave 50** *(blocked on Wave 49 completion)*
- [x] 04-51-PLAN.md — The Sucrose mute and volume set for URL and Web themes without a file, through the renderer's audio sessions; silent web followers

**Wave 51** *(blocked on Wave 50 completion)*
- [x] 04-52-PLAN.md — Editor: the ten control types, live cadence, theme texts in the user's language (D-21), Property.* strings

**Wave 52** *(blocked on Wave 51 completion)*
- [x] 04-53-PLAN.md — Editor: Restore Default, Refresh, Delete Copy, filedropdown add and delete; the all-controls fixture theme

**Wave 53** *(blocked on Wave 52 completion)*
- [x] 04-54-PLAN.md — Editor entry points: the Customize enable rule on cards, Customize in Display Preferences; FEATURES, GPUI and ARCHITECTURE docs

**Wave 54** *(blocked on Wave 53 completion)*
- [x] 04-55-PLAN.md — cargo xtask measure: Rust-only rows for several runs and steady-state Portal rows (measurement-only)

**Wave 55** *(blocked on Wave 54 completion)*
- [x] 04-56-PLAN.md — Final Round C maintainer checkpoint (DISPLAY9 attached) and the unattended display-mode and editor measurement; marks DESK-03, DESK-04, PROP-01..04

**Wave 56** *(blocked on Wave 55 completion)*
- [x] 04-57-PLAN.md — Slice-6 tracer: a memory-threshold rule pauses the wallpaper through the performance governor (all 15 conditions, the fullscreen rule moved in), grey tray icon and tooltip

**Wave 57** *(blocked on Wave 56 completion)*
- [x] 04-58-PLAN.md — Live performance settings over IPC: rule changes apply at once, PerformanceCounter off releases, the Pause Rule reaches renderers, RuntimeState names the condition

**Wave 58** *(blocked on Wave 57 completion)*
- [x] 04-59-PLAN.md — Session lock, user switch, log out, sleep, screen saver and focus rules from Windows notifications and polls

**Wave 59** *(blocked on Wave 58 completion)*
- [x] 04-60-PLAN.md — D-36 spike (Win32_ProcessStartTrace) and the Remote and Virtual rules with the legacy lists

**Wave 60** *(blocked on Wave 59 completion)*
- [x] 04-61-PLAN.md — Processor and graphics (per adapter) rules and the Graphic data group

**Wave 61** *(blocked on Wave 60 completion)*
- [x] 04-62-PLAN.md — Battery and battery saver rules and the Battery data group

**Wave 62** *(blocked on Wave 61 completion)*
- [x] 04-63-PLAN.md — Network rule without the ping-first bug, the Network data group and the adapter lists

**Wave 63** *(blocked on Wave 62 completion)*
- [x] 04-64-PLAN.md — Storage data group, oversized data batches, all four Round D groups proven on CEF and WebView2

**Wave 64** *(blocked on Wave 63 completion)*
- [x] 04-65-PLAN.md — Heavy pause for mpv and the built-in GIF renderer with the last picture held on the desktop; tone-video fixture; D-044

**Wave 65** *(blocked on Wave 64 completion)*
- [x] 04-66-PLAN.md — Heavy pause for CEF (hide, lifecycle freeze) and WebView2 (TrySuspend); no data while paused

**Wave 66** *(blocked on Wave 65 completion)*
- [x] 04-67-PLAN.md — Global volume on web pages and per-page mute for every web mute; VolumeLevel follows; D-045

**Wave 67** *(blocked on Wave 66 completion)*
- [x] 04-68-PLAN.md — Live global volume and the two sound rules in the service

**Wave 68** *(blocked on Wave 67 completion)*
- [x] 04-69-PLAN.md — Portal: the Performance page

**Wave 69** *(blocked on Wave 68 completion)*
- [x] 04-70-PLAN.md — Portal: rule banner, Use suffix with the condition and the Sound group on General

**Wave 70** *(blocked on Wave 69 completion)*
- [x] 04-71-PLAN.md — Final Round D maintainer checkpoint and the unattended pause-level and governor measurement; marks PERF-01..04, PERF-06..09, WAPI-03

**Wave 71** *(blocked on Wave 70 completion)*
- [x] 04-72-PLAN.md — Slice-7 tracer: libVLC 3.0.24 pinned, fetched and bound (bindgen-vlc), sucrose-engine-vlc; a Video theme plays on libVLC on DISPLAY1 (ENG-04)

**Wave 72** *(blocked on Wave 71 completion)*
- [x] 04-73-PLAN.md — cargo xtask audio-probe (read-only session level and peak) and the application role in cargo xtask measure

**Wave 73** *(blocked on Wave 72 completion)*
- [x] 04-74-PLAN.md — libVLC in step on two monitors with one sound, loop, stretch, volume owner, Light and Heavy pause, Use in place; D-047

**Wave 74** *(blocked on Wave 73 completion)*
- [x] 04-75-PLAN.md — The VLC property set with the D-06 volume, VlcPlayer working copies, Customize on libVLC cards (PROP-05)

**Wave 75** *(blocked on Wave 74 completion)*
- [x] 04-76-PLAN.md — Slice-7 tracer: sucrose-engine-mf; an H.264 theme plays on Media Foundation with no engine installed; codec hint; D-048 (ENG-05)

**Wave 76** *(blocked on Wave 75 completion)*
- [x] 04-77-PLAN.md — Media Foundation in step on two monitors, shared stretch rectangles, loop, volume, Light and Heavy pause, Use in place; docs of both engines

**Wave 77** *(blocked on Wave 76 completion)*
- [x] 04-78-PLAN.md — Slice-8 tracer: the test app embeds on DISPLAY1 (AppEngine, kill-on-close job, window events, Assignment.arguments, synth --app-fixtures) (TYPE-06)

**Wave 78** *(blocked on Wave 77 completion)*
- [x] 04-79-PLAN.md — Application wallpapers per display, Duplicate and Span, Play! launcher, timeout, fighting windows; Application Engine row; D-28 wording, D-049

**Wave 79** *(blocked on Wave 78 completion)*
- [x] 04-80-PLAN.md — Application wallpapers: input forwarding (WAPI-07), global volume and sound rules, pause without suspension

**Wave 80** *(blocked on Wave 79 completion)*
- [x] 04-81-PLAN.md — Final Round E maintainer checkpoint, S5 re-check, the S7/S8 offline runbook, the unattended engine measurement; marks the Round E requirements (PERF-02 by addendum)

**Wave 81** *(blocked on Wave 80 completion)*
- [x] 04-82-PLAN.md — The built-in player in Media Foundation's frame-server mode (Sucrose draws the frames): Fill stretches, held frame and sync kept or a maintainer decision; D-048 amendment (DESK-05)

**Wave 82** *(blocked on Wave 81 completion)*
- [x] 04-83-PLAN.md — Short maintainer check (four Stretch Mode values, one Heavy pause) and the unattended frame-server measurement; marks DESK-05

**Gap closure (2026-12-01, from 04-VERIFICATION.md gaps 1 and 2, 04-REVIEW.md CR-01, CR-02, WR-01 and WR-16, and the open items of 04-SECURITY.md; 04-CONTEXT D-31 "Gap closure scope"; gap_closure plans in their own waves 1–8, run with `/gsd-execute-phase 4 --gaps-only`)**

**Gap wave 1**
- [x] 04-84-PLAN.md — T-04-110 / WR-16: the mpv deny-list also refuses vf, af, lavfi-complex, dump-stats, the current directory names, the file options and profile, one test per name, and an ignored sweep against the pinned libmpv (aliases and file-path options)

**Gap wave 2** *(blocked on gap wave 1)*
- [x] 04-85-PLAN.md — The 04-75 Use gap on mpv: LoadSource carries the working copy and the theme folder (PROTOCOL_VERSION 17), Engine::apply_theme_set, the running player's set replaced and what the old set changed put back

**Gap wave 3** *(blocked on gap wave 2)*
- [x] 04-86-PLAN.md — The 04-75 Use gap on libVLC (picture, speed, volume and mute), every other engine shown by tests, WR-01 (a respawned renderer starts from the current working copy), D-050

**Gap wave 4** *(blocked on gap wave 3)*
- [x] 04-87-PLAN.md — CR-01: no request payload in the Portal's dropped-request log lines; CR-02 kept for legacy parity with tests and a FEATURES note; F6: embed_application true on Windows

**Gap wave 5** *(blocked on gap wave 4)*
- [x] 04-88-PLAN.md — T-04-179 / FLAG-04-82: the built-in player's vertical-blank wait bounded at 100 ms, so Player::shutdown always returns; real-monitor stop and start test

**Gap wave 6** *(blocked on gap wave 5)*
- [x] 04-89-PLAN.md — FLAG-04-51: WebView2 theme pages get the volume from a page script and keep their shared msedgewebview2.exe sessions at full level (D-045 amendment confirmed by the maintainer on 2026-12-01)

**Gap wave 7** *(blocked on gap wave 6)*
- [x] 04-90-PLAN.md — T-04-152 and the Round B note: theme titles, settings values and the city value scrubbed from the committed planning and docs files (04-71, 04-81 and 04-21 SUMMARYs, the resolved debug session, FEATURES, MEASUREMENTS, deferred-items; scope confirmed by the maintainer on 2026-12-01); the COVERAGE.md SetMuted row corrected

**Gap wave 8** *(blocked on gap wave 7)*
- [x] 04-91-PLAN.md — Checkpoint: ready gate (screen saver off), the orchestrator's unattended checks U1..U5, then the maintainer's short Use check on mpv and libVLC; marks PROP-02, PROP-05, PLAY-02, ENG-05, DESK-05 and TYPE-06 by the shared rule

**UI hint**: yes
**Notes**: Engine binaries ship inside the package (D-028); own `bindgen` bindings loaded with `libloading` (D-013). Legacy bugs are fixed, not ported: CEF path traversal (SEC-02), ping checked first even at threshold 0 (PERF-07), Application wallpapers with fake handles or one process for all screens (TYPE-06), debugger-attach and `NtSuspendProcess` pausing (PLAY-05). Record per-engine RAM/CPU from release builds in `docs/MEASUREMENTS.md`.

### Phase 5: M4 — Product features
**Goal**: A C# user can switch to the Rust app for daily use: store, theme authoring, cycling, lock screen, 25 languages, integrations and an own signed installer and updater that migrates the C# install.
**Mode:** mvp
**Depends on**: Phase 4
**Requirements**: STOR-01, STOR-02, STOR-03, STOR-04, STOR-05, THEM-01, THEM-02, THEM-03, THEM-04, THEM-05, LIB-05, LIB-07, SVC-01, SVC-02, SVC-03, SVC-04, SVC-05, SVC-06, SVC-07, SVC-08, DESK-08, DESK-09, DESK-10, DESK-11, UI-04, UI-06, TRAY-02, TRAY-04, FMT-04, FMT-05, SEC-01
**Success Criteria** (what must be TRUE):
  1. User can browse store categories with the adult filter, search, page, preview and install store themes from the Soferity server, sees offline, broken and unknown states from the legacy-compatible cache, and can report a theme through the Soferity API.
  2. User can create themes of all six types, edit them with per-language title and description, review, delete, import a `.zip` validated with the legacy `CompatibilityType` codes, export and publish them, drop files, `.url` files, archives and URLs onto the library, and use every theme-card action.
  3. User can cycle wallpapers on an interval in random or sequential order with exclusions, set a Video or GIF theme as the live lock and sign-in screen wallpaper, hide the desktop icons, set the OS wallpaper from the theme thumbnail and keep the computer awake.
  4. The Portal is available in all 25 languages with RTL for Arabic and Hebrew and a live switch, its settings pages cover every key in `portal.md` §4, the full tray menu works with a grayscale icon while paused, Discord Rich Presence shows Sucrose, and the user can bundle logs, back up, restore or reset settings and clear caches.
  5. A signed installer installs over an existing C# install and migrates it, updates are verified before they install, every connection Sucrose makes validates TLS, opting out of crash reports and telemetry means nothing is written or sent, the user can pick the priority or scheduled-task startup mode, and a quiet uninstall removes every startup entry and GPU-preference value.
**Plans**: 122/122 plans complete; Round F = lock screen, 05-109..05-122, planned 2026-12-16: DESK-10 completes in 05-122; gap closure 05-100..05-108 from the Round E UAT planned 2026-12-16 (G-05-11a, G-05-11b, G-05-12, G-05-14) (Round E = packaging, 05-76..05-99, planned 2026-12-15: SVC-06 and UI-04 complete in 05-98, SVC-03, SVC-04 and TRAY-02 in 05-99 after the Windows Sandbox trials, TRAY-04's sign-in start recorded there; Round D = services, 05-55..05-75, planned 2026-12-09: SVC-01, SVC-02, SVC-07, SVC-08 and LIB-05 complete in Round D, SVC-05 and SVC-06 wait for their real-server acceptance (a later /gsd-verify-work), TRAY-02 and UI-04 partial until Round E; Round A = foundation, 05-01..05-20, planned 2026-12-03: UI-06, SEC-01, TRAY-04, DESK-08, DESK-09 and DESK-11 complete in Round A; UI-04 and TRAY-02 partial until Round E; DESK-10 spike only until Round F; Round B = store, 05-21..05-33, planned 2026-12-06: STOR-01..05, FMT-05 and UI-06 complete in Round B, SVC-06 and UI-04 partial; gap closure 05-34..05-37 from the Round B UAT, executed; Round C = themes, 05-38..05-54, planned 2026-12-08, executed 2026-12-09: THEM-01..04, FMT-04 and LIB-07 Complete by 05-54, THEM-05 open (case 2, for /gsd-verify-work), LIB-05 partial until Round D, UI-04 partial; Rounds D..F are planned after Round C executes, 05-CONTEXT D-01)
Plans:
**Wave 1**
- [x] 05-01-PLAN.md — Language model, all 25 legacy locale sets, the Portal starts in the OS language (UI-06)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 05-02-PLAN.md — The stored language at start (PortalSettings.culture, the one Round A protocol bump) and the live switch: the Application Language row, SettingChange::Culture, no stale labels (UI-06, UI-04)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 05-03-PLAN.md — RTL foundation: one direction source, mirrored chrome, library and dialogs, GPUI limits (UI-06, D-23)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 05-04-PLAN.md — RTL for the settings pages and the properties editor; pseudo-locale and clipping captures (UI-06)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 05-05-PLAN.md — sucrose-http: one shared HTTP client with TLS validation, install.rs and xtask on it (SEC-01, D-40)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 05-06-PLAN.md — The service locale set and the tray menu items whose features exist, rebuilt from state (TRAY-02 partial, UI-06)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 05-07-PLAN.md — Tray Customize for one or several monitors, the RTL tray menu, the FEATURES row (TRAY-02 partial, D-33)

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 05-08-PLAN.md — Scheduler startup through the task \Sucrose\Sucrose.Service (TRAY-04, D-35)

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 05-09-PLAN.md — Priority startup: typed elevated verbs and the hardened Userinit write (TRAY-04, D-36)

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 05-10-PLAN.md — Priority startup in the Portal: confirmation, note and failure copy (TRAY-04, UI-04)

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 05-11-PLAN.md — Stay Awake as an optional module and the live Hide desktop icons toggle (DESK-11, DESK-08)

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 05-12-PLAN.md — The Windows picture from the theme thumbnail per monitor and the slideshow rows (DESK-09)

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 05-13-PLAN.md — SETTING_ROWS completeness table and the Internet Agent row (UI-04 partial)

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 05-14-PLAN.md — Machine translations of the Rust-only strings: AR, HE, CS, DA, DE, EL (UI-06, D-22)

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 05-15-PLAN.md — Machine translations: ES, FR, HI, ID, IT, JA (UI-06, D-22)

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 05-16-PLAN.md — Machine translations: KO, MS, NB, NL, PL, PT (UI-06, D-22)

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 05-17-PLAN.md — Machine translations: RO, RU, SV, TR, UK, ZH (UI-06, D-22)

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 05-18-PLAN.md — Round A maintainer checkpoint: unattended proofs, the short run, measurements, requirement marks (D-02)

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 05-19-PLAN.md — Lock-screen spike build: S0 and S1 in exp/LockScreen, the recovery runbook (DESK-10 spike, D-16)

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 05-20-PLAN.md — Lock-screen spike checkpoint: S0 on the PC, S1 in a VM, the outcome in DECISIONS (DESK-10 spike)

**Wave 21** *(blocked on Wave 20 completion)*
- [x] 05-21-PLAN.md — Rust 1.100.1 and gpui-kit 0.13 behind a release gate (Zed #67281 RTL glyph order, #67847 window teardown), re-checks, D-056 (UI-06)

**Wave 22** *(blocked on Wave 21 completion)*
- [x] 05-22-PLAN.md — The service reads the store into the legacy Cache/Store: index, Pattern, per-card details, TTL, Broken/Unknown (STOR-01, STOR-02, FMT-05)

**Wave 23** *(blocked on Wave 22 completion)*
- [x] 05-23-PLAN.md — The Store tab and page: categories with the adult filter, the card grid with paging, the stage states, the store strings (STOR-02, STOR-03, UI-06)

**Wave 24** *(blocked on Wave 23 completion)*
- [x] 05-24-PLAN.md — Store search, hover previews, the browsing state across tabs, the sidebar keyboard (STOR-03)

**Wave 25** *(blocked on Wave 24 completion)*
- [x] 05-25-PLAN.md — Install a store theme: listing checks, Temporary and .tmp staging, the D-39 marker, the library refresh (STOR-04, FMT-05)

**Wave 26** *(blocked on Wave 25 completion)*
- [x] 05-26-PLAN.md — Install behaviour: auto-start where Use would put it (D-38), three at a time, failure toasts, the card menu, leftovers (STOR-04)

**Wave 27** *(blocked on Wave 26 completion)*
- [x] 05-27-PLAN.md — The Download post with the legacy MD5-GUID identity (pure Rust md-5, no SHA-256 fallback), only with TelemetryData on (SVC-06 partial)

**Wave 28** *(blocked on Wave 27 completion)*
- [x] 05-28-PLAN.md — The Search post from the library and store searches, only with TelemetryData on (SVC-06 partial)

**Wave 29** *(blocked on Wave 28 completion)*
- [x] 05-29-PLAN.md — Report a theme through the Soferity API: the dialog, the check and the post (STOR-05)

**Wave 30** *(blocked on Wave 29 completion)*
- [x] 05-30-PLAN.md — The Personal page store rows, live on the store page; CURRENT_ROUND = Round B (UI-04 partial)

**Wave 31** *(blocked on Wave 30 completion)*
- [x] 05-31-PLAN.md — Machine translations of the Round B store strings: AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT, JA (UI-06, D-22)

**Wave 32** *(blocked on Wave 31 completion)*
- [x] 05-32-PLAN.md — Machine translations of the Round B store strings: KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH (UI-06, D-22)

**Wave 33** *(blocked on Wave 32 completion)*
- [x] 05-33-PLAN.md — Round B maintainer checkpoint: unattended proofs, the real writes, the two-way C# cache proof, RTL eye checks, measurements, requirement marks (D-02)

**Cross-cutting constraints:** <!-- gsd:generated -->
- No translation holds a bidirectional control character or a carriage return; Arabic and Hebrew keep "Windows", "GIF" and "Win + L" as left-to-right runs without added marks
- Every key written here is marked "machine translation, needs review" in the review list of its crate (translation-review.yml next to the locales folder, outside it) with the hash of its text (cargo xtask localize --review-mark), and the mark survives a POEditor round trip because POEditor never sees the review list (D-22)
- Product and technical names stay untranslated (Sucrose, Windows, macOS, Linux, Discord, CEF, WebView2, mpv, libVLC, Media Foundation), the legacy translations of the same language are the glossary for shared terms (wallpaper, theme, library, settings), and no plural rule is needed (label plus number keys, UI-SPEC)
- Each new translation is marked 'machine translation, needs review' in apps/sucrose-portal/translation-review.yml with the hash of its text (cargo xtask localize --review-mark), and the mark survives a POEditor round trip because POEditor never sees the review list (D-22)
- Each new translation is marked "machine translation, needs review" in apps/sucrose-portal/translation-review.yml with the hash of its text (`cargo xtask localize --review-mark`), and the mark survives a POEditor round trip because POEditor never sees the review list (D-22)
- The CompatibilityType texts keep the code meaning of the legacy translation where only the English wording changed: in every language of this plan the `Portal.Enum.CompatibilityType.Access` line equals the language's legacy line at 524e44e4 (only the English apostrophe changed), and `UnforeseenConsequences` is a translation of the new English sentence, so it differs from the legacy line
- No step needs DISPLAY9; whether it is attached does not matter to any proof of this plan
- The eleven legacy keys Round D rewords (`Portal.WallpaperCycling.List.Reset` and `Portal.SystemSettingPage.{LogTemporary.Create, LogTemporary.Delete, CacheTemporary.Start, StoreTemporary.Start, LibraryTemporary.Start, SettingBackup.Export, SettingBackup.Import, SettingReset.Start, Access.Close, Access.Message}`) have in each language of this plan a translation of the new English text, never the language's legacy translation of the old text (the verify compares each with the language's legacy XAML line), and every key whose English text changed since f2762482 has a new translation
- The review marks of each language are re-recorded with `cargo xtask localize --review-mark <xx>`, which writes the hash of every key of that language's Rust-only file (the practice of 05-31/05-32 and 05-52/05-53): every new Round D key is marked "machine translation, needs review"; a key whose mark was cleared before is marked again, and the Turkish marks are cleared again after "Türkçe tamam" in 05-75; the marks survive a POEditor round trip because POEditor never sees the review lists (D-22)
- `cargo xtask localize --check` reports nothing for the six languages of this plan; its only other reports are Round D keys still missing in the languages of the other translation plans of the round
- Counted texts stay label plus number ("Skipped themes: {count}", "Themes in your library: {count}", "Monitors affected: {count}") and the time units stay short unit words (h, min, s), so no plural rule is needed (UI-SPEC Numbers, dates, plurals)
- Every setup text whose English equals a text of the Portal's consent window (the Round D `Portal.Consent.*` keys, and the switch labels Automatic Error Reporting and Share Usage Statistics of the legacy `Portal.OtherSettingPage.ReportData` and `Portal.OtherSettingPage.StatisticsData`) holds exactly the language's Portal text (from `sucrose.<xx>.yml`, or `legacy.<xx>.yml` for the two switch labels), so the installer and the Portal ask the same question in the same words; the verify compares every such pair and finds at least one in each language
- The review marks of each language are re-recorded after its last text edit with `cargo xtask localize --target portal --review-mark <xx>` and `cargo xtask localize --target setup --review-mark <xx>` (without `--target` the command would also re-mark the service's list, which this plan does not touch): each language's section of both review lists names exactly the keys of its file, so every new key is "machine translation, needs review"; the Turkish marks are set in 05-97 and cleared only after "Türkçe tamam" in 05-99 (D-22)
- No translation holds a bidirectional control character or a carriage return; Arabic and Hebrew keep numbers, versions and placeholders as one left-to-right run without added marks (the RTL tests of 05-81, 05-83, 05-88 and 05-90 lay them out)

**Gap closure from the Round B UAT** *(2026-12-08, 05-UAT.md gaps G-05-3a, G-05-3b and G-05-4 and the library card tooltips the maintainer added to the fix; gap_closure plans 05-34..05-37 in their own waves 1–4, each after the one before; not Round C; run with `/gsd-execute-phase 5 --gaps-only`)*
- [x] 05-34-PLAN.md — gap wave 1: text-tooltip helpers (260 px, wraps; a Portal text at the UI's start edge, a theme text in its own direction and aligned by it) on the store card, Display Preferences row, store category and properties editor help tooltips; the editor's labels and texts drawn in their own direction; the plain-tooltip rule changed in the code, docs/GPUI.md and docs/DECISIONS.md (D-060) (G-05-3a, G-05-3b; UI-06)
- [x] 05-35-PLAN.md — gap wave 2: library card title and description tooltips like the legacy card, in their own direction; every remaining text tooltip of the Portal through the helpers (G-05-3a, G-05-3b; UI-06)
- [x] 05-36-PLAN.md — gap wave 3: the tooltip source scan, the component tooltip labels measured in 25 languages, the docs, and the G-05-4 note (CJK ellipsis kept as legacy, no code change) (G-05-3a, G-05-3b, G-05-4; UI-06)
- [x] 05-37-PLAN.md — gap wave 4: the maintainer's short tooltip check (Arabic, then Turkish or English) and the UI-06 mark by the Complete rule (G-05-3a, G-05-3b; UI-06)

**Wave 38** *(after the gap round 05-34..05-37; Round C, 05-CONTEXT D-01)*
- [x] 05-38-PLAN.md — Round C: the library card menu (right click, More, the Menu key) with Review Theme, Use, Customize and Show in Folder; the Theme Review dialog; the package check of the approved zip crate (LIB-05 partial, THEM-03)

**Wave 39** *(blocked on Wave 38 completion)*
- [x] 05-39-PLAN.md — Delete Theme to the recycle bin through the new service theme worker, the confirmation, Properties copies, a playing theme refused; PORTAL_PROTOCOL_VERSION 16 (THEM-03, D-27)

**Wave 40** *(blocked on Wave 39 completion)*
- [x] 05-40-PLAN.md — Import in the service: the zip crate, the legacy CompatibilityType check in the formats.md order, safe extraction into <key>.tmp, ImportThemes (THEM-04, FMT-04)

**Wave 41** *(blocked on Wave 40 completion)*
- [x] 05-41-PLAN.md — The ⋮ item Import Theme, the picker and the Theme Import dialog, the CompatibilityType texts, archives made by the .NET writer (THEM-04, FMT-04)

**Wave 42** *(blocked on Wave 41 completion)*
- [x] 05-42-PLAN.md — Create in the service for Url and YouTube: the shared field rules, the legacy layout and defaults, Auto Start; the Personal rows Deletion Confirmation and Auto Start (THEM-01, UI-04 partial)

**Wave 43** *(blocked on Wave 42 completion)*
- [x] 05-43-PLAN.md — The Create Theme dialog and the header action Create Wallpaper for Url and YouTube (THEM-01)

**Wave 44** *(blocked on Wave 43 completion)*
- [x] 05-44-PLAN.md — Gif themes: the shell-thumbnail cover, the smaller GIF preview (D-26), Stop Creating (THEM-01)

**Wave 45** *(blocked on Wave 44 completion)*
- [x] 05-45-PLAN.md — Video themes with a preview made by the Media Foundation source reader (D-26), the measurement drivers (THEM-01)

**Wave 46** *(blocked on Wave 45 completion)*
- [x] 05-46-PLAN.md — Web and Application themes behind the folder guard (D-25), Arguments (THEM-01)

**Wave 47** *(blocked on Wave 46 completion)*
- [x] 05-47-PLAN.md — Edit Theme: title and description per language, the legacy version step (THEM-02, LIB-05)

**Wave 48** *(blocked on Wave 47 completion)*
- [x] 05-48-PLAN.md — Theme Sharing: export to a legacy .zip, the Share Theme item, the Rust round trip (THEM-05, FMT-04)

**Wave 49** *(blocked on Wave 48 completion)*
- [x] 05-49-PLAN.md — Publish to the store: the daily-limit check, 90 MiB, the archive check, a hand-built multipart upload with Stop Upload; fake server only (THEM-05)

**Wave 50** *(blocked on Wave 49 completion)*
- [x] 05-50-PLAN.md — Drop onto the library: files, .url files and archives, the drop overlay (LIB-07)

**Wave 51** *(blocked on Wave 50 completion)*
- [x] 05-51-PLAN.md — Addresses dragged from a browser through gpui-pre-windows patched as a second crate in the Taiizor/gpui-pre repository of D-059 (proven by a probe outside the tree; push after the maintainer's approval), the guard test, the DECISIONS entry (LIB-07)

**Wave 52** *(blocked on Wave 51 completion)*
- [x] 05-52-PLAN.md — Machine translations of the Round C strings: AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT, JA (D-22)

**Wave 53** *(blocked on Wave 52 completion)*
- [x] 05-53-PLAN.md — Machine translations of the Round C strings: KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH (D-22)

**Wave 54** *(blocked on Wave 53 completion)*
- [x] 05-54-PLAN.md — Round C maintainer checkpoint: unattended proofs, measurements, the two-way C# archive proof, the one real upload, the Turkish review, requirement marks (D-02)

**Cross-cutting constraints:** <!-- gsd:generated -->
- Every key written here is marked "machine translation, needs review" in the review list of its crate (translation-review.yml next to the locales folder, outside it) with the hash of its text (cargo xtask localize --review-mark), and the mark survives a POEditor round trip because POEditor never sees the review list (D-22)
- Product and technical names stay untranslated (Sucrose, Windows, macOS, Linux, Discord, CEF, WebView2, mpv, libVLC, Media Foundation), the legacy translations of the same language are the glossary for shared terms (wallpaper, theme, library, settings), and no plural rule is needed (label plus number keys, UI-SPEC)
- Each new translation is marked 'machine translation, needs review' in apps/sucrose-portal/translation-review.yml with the hash of its text (cargo xtask localize --review-mark), and the mark survives a POEditor round trip because POEditor never sees the review list (D-22)

**Wave 55** *(after Round C; Round D, 05-CONTEXT D-01)*
- [x] 05-55-PLAN.md — Round D: the consent gate and the random installation ID in the service, Library searches kept local (D-42..D-44; SVC-05, SVC-06)

**Wave 56** *(blocked on Wave 55 completion)*
- [x] 05-56-PLAN.md — The consent window, the Other page Data rows and Installation ID row, D-062 and the Rust section of the privacy policy (D-42..D-45; SVC-05, SVC-06, UI-04 partial)

**Wave 57** *(blocked on Wave 56 completion)*
- [x] 05-57-PLAN.md — The telemetry module and the Online post after the consent answer (SVC-06)

**Wave 58** *(blocked on Wave 57 completion)*
- [x] 05-58-PLAN.md — The Analytic post with the D-32 placeholders and a bounded retry; device names from SMBIOS (SVC-06)

**Wave 59** *(blocked on Wave 58 completion)*
- [x] 05-59-PLAN.md — Crash reports of the service and renderers, written only when allowed, uploaded by the telemetry module; md-5 test-only (SVC-05)

**Wave 60** *(blocked on Wave 59 completion)*
- [x] 05-60-PLAN.md — The log bundle, Clear Logs, the system worker and the tray Report Issue submenu with Create Log File (SVC-07, TRAY-02 partial)

**Wave 61** *(blocked on Wave 60 completion)*
- [x] 05-61-PLAN.md — The Portal crash dialog from a separate process, its native fallback and the crash-test feature (SVC-05, D-31)

**Wave 62** *(blocked on Wave 61 completion)*
- [x] 05-62-PLAN.md — The service crash notice and the renderer budget notice in the Portal and the tray; the crash-test service address (SVC-05)

**Wave 63** *(blocked on Wave 62 completion)*
- [x] 05-63-PLAN.md — Cycling in the service: interval, Random or Sequential in the library order, exclusions, Cycling.MonitorType (SVC-01, D-20)

**Wave 64** *(blocked on Wave 63 completion)*
- [x] 05-64-PLAN.md — The cycling clock under the rules (D-21), the tray Change Wallpaper, cycling over IPC (SVC-01, TRAY-02 partial)

**Wave 65** *(blocked on Wave 64 completion)*
- [x] 05-65-PLAN.md — The Wallpaper Cycling header action and dialog, the card items Add to Cycle and Remove from Cycle (SVC-01, LIB-05)

**Wave 66** *(blocked on Wave 65 completion)*
- [x] 05-66-PLAN.md — Discord Rich Presence through the discord-ipc pipes with Canary, the Hook rows (SVC-02, UI-04 partial)

**Wave 67** *(blocked on Wave 66 completion)*
- [x] 05-67-PLAN.md — Back up, restore (zip and classic folder) and reset the settings in the service (SVC-08, D-28, D-29)

**Wave 68** *(blocked on Wave 67 completion)*
- [x] 05-68-PLAN.md — Clear Cache, Clear Store, Clear Library and the folder sizes in the service (SVC-08, D-30)

**Wave 69** *(blocked on Wave 68 completion)*
- [x] 05-69-PLAN.md — The System tab and page: Log Files, Clear Cache, Clear Store, Clear Library (SVC-07, SVC-08, UI-04 partial)

**Wave 70** *(blocked on Wave 69 completion)*
- [x] 05-70-PLAN.md — The Backup and Reset rows, the whole-settings reload, CURRENT_ROUND = Round D (SVC-08, UI-04 partial)

**Wave 71** *(blocked on Wave 70 completion)*
- [x] 05-71-PLAN.md — Machine translations of the Round D strings: AR, HE, CS, DA, DE, EL (D-22)

**Wave 72** *(blocked on Wave 71 completion)*
- [x] 05-72-PLAN.md — Machine translations of the Round D strings: ES, FR, HI, ID, IT, JA (D-22)

**Wave 73** *(blocked on Wave 72 completion)*
- [x] 05-73-PLAN.md — Machine translations of the Round D strings: KO, MS, NB, NL, PL, PT (D-22)

**Wave 74** *(blocked on Wave 73 completion)*
- [x] 05-74-PLAN.md — Machine translations of the Round D strings: RO, RU, SV, TR, UK, ZH (D-22)

**Wave 75** *(blocked on Wave 74 completion)*
- [x] 05-75-PLAN.md — Round D maintainer checkpoint: unattended proofs, measurements, the short run with no real Soferity write, the Turkish review, the privacy placeholders, requirement marks (D-02)

**Wave 76** *(blocked on Wave 75 completion)*
- [x] 05-76-PLAN.md — The elevated helper sucrose-elevate.exe with KnownDLL-only imports; D-054 settled (SVC-04 partial)

**Wave 77** *(blocked on Wave 76 completion)*
- [x] 05-77-PLAN.md — The update signature file, its canonical text and the two-key trusted set in sucrose-update (SVC-03 partial)

**Wave 78** *(blocked on Wave 77 completion)*
- [x] 05-78-PLAN.md — Legacy asset names with the C# matching rule, the release choice, xtask update-keys, update-sign, update-verify; D-063 (SVC-03, SVC-04 partial)

**Wave 79** *(blocked on Wave 78 completion)*
- [x] 05-79-PLAN.md — The update check in the service and the Update post; protocol 18 (SVC-03 partial, SVC-06)

**Wave 80** *(blocked on Wave 79 completion)*
- [x] 05-80-PLAN.md — Resumable, rate-limited download and package verification, Authenticode when trusted (SVC-03 partial)

**Wave 81** *(blocked on Wave 80 completion)*
- [x] 05-81-PLAN.md — The Update window (modal and UpdateWindow mode) and the About additions (SVC-03 partial, UI-04 partial)

**Wave 82** *(blocked on Wave 81 completion)*
- [x] 05-82-PLAN.md — Automatic checks and their modes, the hand-over to the installer, tray Check for Updates (SVC-03, TRAY-02 partial)

**Wave 83** *(blocked on Wave 82 completion)*
- [x] 05-83-PLAN.md — The Update group of the Other page with the limit-type fix; CURRENT_ROUND = RoundE (UI-04 partial, SVC-03 partial)

**Wave 84** *(blocked on Wave 83 completion)*
- [x] 05-84-PLAN.md — The Stay Awake override with recorded powercfg overrides; D-065 (05-18 A10)

**Wave 85** *(blocked on Wave 84 completion)*
- [x] 05-85-PLAN.md — The installer and uninstaller OS calls in sucrose-platform (SVC-04 partial)

**Wave 86** *(blocked on Wave 85 completion)*
- [x] 05-86-PLAN.md — The package format and the setup's silent install engine: stage, verify, swap, roll back; D-066 (SVC-04 partial)

**Wave 87** *(blocked on Wave 86 completion)*
- [x] 05-87-PLAN.md — Installing over the C# app: classic folders, startup entry, shortcuts, Uninstall entry, consent answer (SVC-04 partial)

**Wave 88** *(blocked on Wave 87 completion)*
- [x] 05-88-PLAN.md — The setup window: start, consent with the privacy policy, progress, done, error; OS language and RTL (SVC-04 partial)

**Wave 89** *(blocked on Wave 88 completion)*
- [x] 05-89-PLAN.md — The Visual C++ runtime stage of the setup (SVC-04 partial)

**Wave 90** *(blocked on Wave 89 completion)*
- [x] 05-90-PLAN.md — The uninstaller: the legacy question, the quiet form, every entry removed (SVC-04 partial)

**Wave 91** *(blocked on Wave 90 completion)*
- [x] 05-91-PLAN.md — Version resources and the icon of every shipped binary; SUCROSE_BUILD_VERSION (SVC-04 partial)

**Wave 92** *(blocked on Wave 91 completion)*
- [x] 05-92-PLAN.md — Packages for x86, x64 and ARM64 and the SignPath release workflow; D-064, README code signing policy (SVC-04, SVC-03 partial)

**Wave 93** *(blocked on Wave 92 completion)*
- [x] 05-93-PLAN.md — The Windows Sandbox trials as generated files, the update-trial build and its fixture server (SVC-04, SVC-03 partial)

**Wave 94** *(blocked on Wave 93 completion)*
- [x] 05-94-PLAN.md — Machine translations of the Round E strings: AR, HE, CS, DA, DE, EL (D-22)

**Wave 95** *(blocked on Wave 94 completion)*
- [x] 05-95-PLAN.md — Machine translations of the Round E strings: ES, FR, HI, ID, IT, JA (D-22)

**Wave 96** *(blocked on Wave 95 completion)*
- [x] 05-96-PLAN.md — Machine translations of the Round E strings: KO, MS, NB, NL, PL, PT (D-22)

**Wave 97** *(blocked on Wave 96 completion)*
- [x] 05-97-PLAN.md — Machine translations of the Round E strings: RO, RU, SV, TR, UK, ZH (D-22)

**Wave 98** *(blocked on Wave 97 completion)*
- [x] 05-98-PLAN.md — Round E checkpoint 1: proofs, privacy texts, update keys, SignPath test-signing run, .sig files, Stay Awake override, the real Update post, the update rows (SVC-06, UI-04)

**Wave 99** *(blocked on Wave 98 completion)*
- [x] 05-99-PLAN.md — Round E checkpoint 2: the Windows Sandbox trials, measurements, the Turkish review (SVC-03, SVC-04, TRAY-02)

**Gap closure from the Round E UAT** *(2026-12-16, 05-UAT.md gaps G-05-11a, G-05-11b, G-05-12 and G-05-14 with the maintainer's decisions of 2026-12-15; gap_closure plans 05-100..05-108 in their own waves 1–9, each after the one before; not Round F; SVC-03, SVC-04, TRAY-02 and UI-04 stay Complete; run with `/gsd-execute-phase 5 --gaps-only`)*
- [x] 05-100-PLAN.md — gap wave 1: a tray relabel that only moves the update percent is logged at DEBUG, every other relabel keeps its INFO line (G-05-14; TRAY-02)
- [x] 05-101-PLAN.md — gap wave 2: the compact Update window draws Minimize and Close and no Maximize, minimizes and stays not resizable, as the legacy window (G-05-12; SVC-03, UI-04)
- [x] 05-102-PLAN.md — gap wave 3: an --update run of the setup starts the intact Sucrose again on every end before its swap, installs silently when its window cannot open, exits 1 when nothing was installed; D-066 amended (G-05-11a; SVC-03, SVC-04)
- [x] 05-103-PLAN.md — gap wave 4: the service stays after it starts the installer, watches it, and closes through Close Applications on Launch::CloseForUpdate (G-05-11a; SVC-03, SVC-04)
- [x] 05-104-PLAN.md — gap wave 5: the setup asks the running Sucrose to close at its Closing stage before its stop; D-066 amended with the legacy order (G-05-11a; SVC-03, SVC-04)
- [x] 05-105-PLAN.md — gap wave 6: the six window-open sites log the whole error chain, the update-path windows log their adapter (G-05-11b; SVC-03, SVC-04, UI-04)
- [x] 05-106-PLAN.md — gap wave 7: gpui-pre-d3d11 as a third crate of the Taiizor/gpui-pre fork (next adapter and WARP) plus the gpui-pre-windows open_window retry, proven by a probe; push only with the maintainer's recorded approval (G-05-11b; SVC-03, SVC-04, UI-04)
- [x] 05-107-PLAN.md — gap wave 8: the third [patch.crates-io] line with guard tests and the new decision entry, or the documented limit when the push was declined (G-05-11b; SVC-03, SVC-04, UI-04)
- [x] 05-108-PLAN.md — gap wave 9: the Windows Sandbox trial packages rebuilt from the fixed code and checked, a fresh .wsb and the runbook for the re-run of UAT tests 11 and 12 (G-05-11a, G-05-11b, G-05-12; SVC-03, SVC-04, TRAY-02, UI-04)

**Round F — lock screen** *(planned 2026-12-16, 05-CONTEXT D-01 "Round F scope"; DESK-10 only, completes in 05-122; plans 05-109..05-122 in waves 109..122, each after the one before)*
- [x] 05-109-PLAN.md — wave 109: D-068 (the S1 outcome) and the production credential-provider crate: new CLSID, protected-folder check, the shared contract, the clean end at the unlock as a tested state machine (DESK-10)
- [x] 05-110-PLAN.md — wave 110: the production hook with real GIF frames, the legacy canvas and fit, the status, crash guard and log records (DESK-10)
- [x] 05-111-PLAN.md — wave 111: Video playback in the DLL (Media Foundation, hardware with software fallback), sound with Mute, the idle hold, the first-frame cache (DESK-10)
- [x] 05-112-PLAN.md — wave 112: lock-apply, lock-remove and lock-refresh in sucrose-elevate, the medium over a one-shot pipe, signature parity; D-069 (DESK-10)
- [x] 05-113-PLAN.md — wave 113: the uninstaller's lock-screen cleanup, the DLL in every package and the CI import check, xtask lockscreen, the early Sandbox trial files (DESK-10)
- [x] 05-114-PLAN.md — wave 114: early maintainer checkpoint in Windows Sandbox: decoded Video and GIF frames and the clean unlock (DESK-10, nothing marked)
- [x] 05-115-PLAN.md — wave 115: Apply to Lock Screen in the service: protocol 19, the installed state, Sync on Apply, the elevated call with its progress (DESK-10)
- [x] 05-116-PLAN.md — wave 116: the still-image fallback with the previous picture kept, the capability rule end to end (DESK-10)
- [x] 05-117-PLAN.md — wave 117: the Lock Screen card item and dialog with every UI-SPEC state, the legacy strings from 112de37f, the new English strings (DESK-10)
- [x] 05-118-PLAN.md — wave 118: the updater's lock-refresh step, the DLL in the SignPath binaries and verify-package (DESK-10)
- [x] 05-119-PLAN.md — wave 119: machine translations of the Round F strings: AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT, JA (DESK-10)
- [x] 05-120-PLAN.md — wave 120: machine translations: KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH; the awaited-translation filter removed (DESK-10)
- [x] 05-121-PLAN.md — wave 121: the final Sandbox trial files and the docs of the feature (FEATURES, ARCHITECTURE, the legacy port note) (DESK-10)
- [x] 05-122-PLAN.md — wave 122: final maintainer checkpoint: Windows Sandbox flow, measurement, Turkish review, then the maintainer's PC with consent; DESK-10 by the Complete rule

**UI hint**: yes
**Notes**: DESK-10 (lock screen) needs a `docs/DECISIONS.md` entry on the mechanism before it is built (D-026; reference: `docs/legacy/lock-screen.md`, branch `lock-screen-native` 112de37f). STOR-01 and FMT-05 use the existing v8 endpoints until the API rewrite (D-022, deferred). The update signing key scheme (Ed25519 proposed, D-019) is settled before the updater ships. signtool reads the certificate location from environment variables (D-025). Legacy defaults stay (`StoreAdult`, `TelemetryData`, `ExceptionData` = true, D-024).

### Phase 6: M5 — macOS
**Goal**: macOS users get every feature macOS allows, and the Portal shows clearly what macOS cannot do instead of faking it.
**Mode:** mvp
**Depends on**: Phase 5
**Requirements**: MAC-01, MAC-02, MAC-03, MAC-04, MAC-05, MAC-06
**Success Criteria** (what must be TRUE):
  1. On macOS, Video, GIF, Web, URL and YouTube themes play at desktop level on every monitor, sharp on Retina displays, and the performance rules react to fullscreen apps and power events.
  2. WKWebView, CEF, libmpv, libVLC and the built-in AVFoundation engine are detected and play wallpapers; web wallpapers receive system data, the audio spectrum once the user grants permission, and the media session data macOS allows.
  3. The tray menu works, Sucrose starts at login through a LaunchAgent, and its data lives under the macOS config directory.
  4. An unsigned package installs Sucrose and later updates it.
  5. Every `?` in the macOS column of `docs/FEATURES.md` (including the lock screen) is investigated and set, and features macOS cannot do, such as Application wallpapers, are hidden or explained in the Portal through platform capabilities.
**Plans**: 54/75 plans executed (06-CONTEXT D-38: Rounds A 06-01..06-08, B 06-09..06-29 and C 06-30..06-51 executed; Round D = system data, audio, media session, input, focus, capture devices and permission notes, 06-52..06-75, planned 2026-12-26; Rounds E and F are planned one at a time)
Plans:
**Wave 1**
- [x] 06-01-PLAN.md — the macOS probe job and its verdict (06-PROBE.md); rust.yml: deployment target 14.2, the macos-15-intel and macos-26-intel legs, --no-fail-fast; D-09 in DECISIONS (push 1)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 06-02-PLAN.md — engines.toml os dimension; the IINA libmpv snapshot mirrored and pinned in three flavors (D-39), uploaded by the orchestrator after the maintainer's approval
- [x] 06-03-PLAN.md — sucrose-platform on macOS: the NSApplication event loop (wake, quit, timers) and the user identity (uid, per-user temp folder)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 06-04-PLAN.md — sucrose-ipc on unix: private 0700 socket folder, 0600 socket, single-instance lock, stale-socket recovery, peer-uid check
- [x] 06-05-PLAN.md — monitors with stable ids and backing scale, one desktop-level DesktopSurface, desktop_wallpaper true
- [x] 06-06-PLAN.md — render API bindings, the macOS libmpv loader and its errors, run paths, vo=libmpv

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 06-07-PLAN.md — the libmpv render-API (OpenGL) player in the desktop surface and its runner test

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 06-08-PLAN.md — the end-to-end tracer on a GitHub macOS runner, the macOS CI steps, pushes 2–4, FEATURES and MEASUREMENTS

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 06-09-PLAN.md — the Round B probe (virtual display, Span over separate Spaces, fullscreen window lists, login item with a throwaway signature, temp folder cleaning) and the real-Mac list 06-REAL-MAC.md (push 1)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 06-10-PLAN.md — display, session, power, screen saver and end-of-session events on macOS; performance_signals true

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 06-11-PLAN.md — the surface puts itself back after display and Space changes, the held frame of a Heavy pause, the macos_fixture test helper

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 06-12-PLAN.md — fullscreen per monitor from the permission-free window list; fullscreen_detection true

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 06-13-PLAN.md — monitors, rules, Heavy pause and orphaned renderers end to end on the hosted Macs (push 2), FEATURES and MEASUREMENTS

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 06-14-PLAN.md — Span as one part per monitor while displays have separate Spaces

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 06-15-PLAN.md — Stay Awake, battery and Low Power Mode, the GPU list and the GPU preference capability

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 06-16-PLAN.md — small OS services: language, addresses, one settings pane, known folders, save panel, thumbnail, device name, shared clock

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 06-17-PLAN.md — the menu bar icon with the shared menu model and the template image (push 3)

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 06-18-PLAN.md — hide desktop icons below the Portal: Finder preference, restart, crash-safe previous value, every way back

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 06-19-PLAN.md — the OS wallpaper on the open Space with a record per changed Space

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 06-20-PLAN.md — the Wallpaper page on macOS: Finder restart dialog, Background Image warning, slideshow capability split; both capabilities true

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 06-21-PLAN.md — General and Performance texts on macOS, the "Allow in the Background" note, the closing hint

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 06-22-PLAN.md — cargo xtask app-bundle (development Sucrose.app) and the reopen event that brings the Portal forward

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 06-23-PLAN.md — start at login: the item inside the app, else a LaunchAgent file (D-50); sucrose --login

**Wave 21** *(blocked on Wave 20 completion)*
- [x] 06-24-PLAN.md — the Unix endpoint renews and repairs its socket and lock

**Wave 22** *(blocked on Wave 21 completion)*
- [x] 06-25-PLAN.md — the app, data folder, login item with two signatures, icons and picture end to end on the hosted Macs (push 4)

**Wave 23** *(blocked on Wave 22 completion)*
- [x] 06-26-PLAN.md — the existing service integration tests switched on for macOS per capability

**Wave 24** *(blocked on Wave 23 completion)*
- [x] 06-27-PLAN.md — the 32 new Portal texts in ar, he, cs, da, de, el, es, fr, hi, id, it, ja

**Wave 25** *(blocked on Wave 24 completion)*
- [x] 06-28-PLAN.md — the 32 new Portal texts in ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh; the awaited-translation filter removed

**Wave 26** *(blocked on Wave 25 completion)*
- [x] 06-29-PLAN.md — the proof table for MAC-01 and MAC-04, the last run (push 5), the docs pass; both requirements wait for the real-Mac session

**Wave 27** *(blocked on Wave 26 completion)*
- [x] 06-30-PLAN.md — the Round C probe, web and video half: the WKWebView origin spike with six store themes, the generated H.264 test videos, covered windows, capture, loops

**Wave 28** *(blocked on Wave 27 completion)*
- [x] 06-31-PLAN.md — the probe's CEF and libVLC half; the verdict keys in 06-PROBE.md; a failed origin spike stops at the maintainer (push 1)

**Wave 29** *(blocked on Wave 28 completion)*
- [x] 06-32-PLAN.md — WebViewLive means the OS web view on every OS; an engine file without code for this Mac is reported as such; no Windows lines in the macOS log

**Wave 30** *(blocked on Wave 29 completion)*
- [x] 06-33-PLAN.md — CEF and libVLC pinned for macOS, checked by hash, laid out beside the programs; the dmg opened on a Mac only

**Wave 31** *(blocked on Wave 30 completion)*
- [x] 06-34-PLAN.md — rust.yml: the two open entries of Round B, the engine caches, CMake and Ninja, the time and disk budget of the legs

**Wave 32** *(blocked on Wave 31 completion)*
- [x] 06-35-PLAN.md — sucrose-engine-cef builds on macOS, its helper process runs, the framework loads at run time, one application object CEF accepts

**Wave 33** *(blocked on Wave 32 completion)*
- [x] 06-36-PLAN.md — a CEF page in the desktop surface: view, pump, switches with the mock keychain, permissions refused, volume, both pauses

**Wave 34** *(blocked on Wave 33 completion)*
- [x] 06-37-PLAN.md — CEF through the service and in Sucrose.app: every type, two displays, a killed renderer, missing files (push 2)

**Wave 35** *(blocked on Wave 34 completion)*
- [x] 06-38-PLAN.md — the new WKWebView crate: pages from sucrose-wallpaper://, every page type, the call order of the other engines

**Wave 36** *(blocked on Wave 35 completion)*
- [x] 06-39-PLAN.md — WKWebView: store per data folder, certificates, refusals, crash and reload, mute and volume in the page, both pauses

**Wave 37** *(blocked on Wave 36 completion)*
- [x] 06-40-PLAN.md — the Portal names, notes and alerts of a Mac's engines and its developer tools (11 new texts)

**Wave 38** *(blocked on Wave 37 completion)*
- [x] 06-41-PLAN.md — WebViewLive plays with WKWebView through the service and in Sucrose.app; the Portal pictures (push 3)

**Wave 39** *(blocked on Wave 38 completion)*
- [x] 06-42-PLAN.md — the new AVFoundation player crate: play, stretch, loop, pauses, clock, and which files it cannot play

**Wave 40** *(blocked on Wave 39 completion)*
- [x] 06-43-PLAN.md — NebulaLive on macOS; a WebM falls back by its bytes and the Portal names the codec (5 new texts, portal protocol 20)

**Wave 41** *(blocked on Wave 40 completion)*
- [x] 06-44-PLAN.md — libVLC on macOS: search, NSView, plugins, volume, a safe end, the bundle

**Wave 42** *(blocked on Wave 41 completion)*
- [x] 06-45-PLAN.md — the built-in GIF renderer on macOS: a Core Animation layer over the shared decoder and pump

**Wave 43** *(blocked on Wave 42 completion)*
- [x] 06-46-PLAN.md — libVLC, mpv, the built-in player and the GIF renderer through the service, their numbers and docs (push 4)

**Wave 44** *(blocked on Wave 43 completion)*
- [x] 06-47-PLAN.md — covered wallpapers decided from the probe; every engine in step on two displays and in both pauses

**Wave 45** *(blocked on Wave 44 completion)*
- [x] 06-48-PLAN.md — the 22 waiting service tests on CEF, WKWebView, libVLC and the GIF renderer; mpv closes without an error line (push 5)

**Wave 46** *(blocked on Wave 45 completion)*
- [x] 06-49-PLAN.md — the 16 new Portal texts in ar, he, cs, da, de, el, es, fr, hi, id, it, ja

**Wave 47** *(blocked on Wave 46 completion)*
- [x] 06-50-PLAN.md — the 16 new Portal texts in ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh; the awaited-translation filter removed

**Wave 48** *(blocked on Wave 47 completion)*
- [x] 06-51-PLAN.md — the proof table for MAC-02 per engine, the last run (push 6), the docs pass, the material for the maintainer

**Wave 49** *(blocked on Wave 48 completion)*
- [x] 06-52-PLAN.md — the Round D probe, part 1: permission rows on the hosted Macs, the audio tap, other programs' sound, now playing

**Wave 50** *(blocked on Wave 49 completion)*
- [x] 06-53-PLAN.md — the Round D probe, part 2: mouse, keys, desktop focus, capture in WKWebView and CEF, the settings panes

**Wave 51** *(blocked on Wave 50 completion)*
- [x] 06-54-PLAN.md — the Round D probe, part 3: system data; the run on the four images and its verdict (push 1)

**Wave 52** *(blocked on Wave 51 completion)*
- [ ] 06-55-PLAN.md — memory, date and processor on macOS; the tests that waited for them, Heavy pause included

**Wave 53** *(blocked on Wave 52 completion)*
- [ ] 06-56-PLAN.md — graphics load, storage, battery, firmware and board on macOS

**Wave 54** *(blocked on Wave 53 completion)*
- [ ] 06-57-PLAN.md — network, ping and device lists on macOS; every data group in a page of both web engines

**Wave 55** *(blocked on Wave 54 completion)*
- [ ] 06-58-PLAN.md — the Remote and Virtual rules on macOS with the corrected lists and an incoming Screen Sharing session (push 2)

**Wave 56** *(blocked on Wave 55 completion)*
- [ ] 06-59-PLAN.md — "Sound only when other apps are silent" on macOS, Sucrose's own sound never counted

**Wave 57** *(blocked on Wave 56 completion)*
- [ ] 06-60-PLAN.md — the system audio tap behind AudioCapture and the instrument the audio tests measure with

**Wave 58** *(blocked on Wave 57 completion)*
- [ ] 06-61-PLAN.md — the permission route: macOS asks once, silent data after a refusal, the message to the Portal, the usage texts

**Wave 59** *(blocked on Wave 58 completion)*
- [ ] 06-62-PLAN.md — the permission note and banner in the Portal; the app refused and allowed (push 3)

**Wave 60** *(blocked on Wave 59 completion)*
- [ ] 06-63-PLAN.md — mediaremote-adapter pinned, built, bundled and licensed

**Wave 61** *(blocked on Wave 60 completion)*
- [ ] 06-64-PLAN.md — the media session on macOS through that reader

**Wave 62** *(blocked on Wave 61 completion)*
- [ ] 06-65-PLAN.md — the mouse reaches a CEF page behind the desktop

**Wave 63** *(blocked on Wave 62 completion)*
- [ ] 06-66-PLAN.md — the mouse reaches a WKWebView page; Mouse Only as the default of a new macOS installation (push 4)

**Wave 64** *(blocked on Wave 63 completion)*
- [ ] 06-67-PLAN.md — keys reach a page on both engines where macOS allows it

**Wave 65** *(blocked on Wave 64 completion)*
- [ ] 06-68-PLAN.md — the service asks for Input Monitoring and Accessibility; precise desktop focus

**Wave 66** *(blocked on Wave 65 completion)*
- [ ] 06-69-PLAN.md — the notes of input and focus on three Portal pages (push 5)

**Wave 67** *(blocked on Wave 66 completion)*
- [ ] 06-70-PLAN.md — microphone and camera for every page of the web engines, the screen refused in both

**Wave 68** *(blocked on Wave 67 completion)*
- [ ] 06-71-PLAN.md — a blocked local network and a protected folder are told

**Wave 69** *(blocked on Wave 68 completion)*
- [ ] 06-72-PLAN.md — the ten texts of macOS's questions in 25 languages, the corrected VP9 note (push 6)

**Wave 70** *(blocked on Wave 69 completion)*
- [ ] 06-73-PLAN.md — the Portal texts of the round in ar, he, cs, da, de, el, es, fr, hi, id, it, ja

**Wave 71** *(blocked on Wave 70 completion)*
- [ ] 06-74-PLAN.md — the Portal texts of the round in ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh; the awaited-translation filter removed

**Wave 72** *(blocked on Wave 71 completion)*
- [ ] 06-75-PLAN.md — the proof table for MAC-03, the docs pass, the last run (push 7), the material for the maintainer

**Cross-cutting constraints:** <!-- gsd:generated -->
- Complete rule (verbatim): (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`. MAC-01 and MAC-02 stay out of requirements-completed in Round A whatever the result
- Complete rule (verbatim): (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`. MAC-01 and MAC-04 stay out of requirements-completed in this plan: only 06-29 decides them, from its table
- The review marks of each language are recorded after its last text edit (`cargo xtask localize --target portal --review-mark <xx>`), so every new text is "machine translation, needs review"
- The wording is a machine translation that a speaker has not read; the review list says so for every key
- No translation holds a bidirectional control character or a carriage return
- Complete rule (verbatim): (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`. MAC-02 stays out of requirements-completed in this plan: only 06-51 decides it, from its table
- The pictures of this push are looked at by the maintainer at the end of the round
- The player test puts windows on the desktop, so it does nothing on a Mac without `--ignored`, and it ends itself after 300 s; the CI step that runs it is 06-46's
- Pushes follow D-53
- The names of Safari's and macOS's own menus are the ones Apple's guide of that language uses, read from Apple's pages and named in the SUMMARY; WKWebView, CEF, mpv and Intel stay names
- Complete rule (verbatim): (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`. MAC-03 stays out of requirements-completed in this plan: only the round's last plan decides it, from its table
- The Windows readers are unchanged and no expectation of a Windows test changes
- The names of macOS's own switches are the ones Apple's guide of that language uses, read from Apple's pages and named in the SUMMARY
- The wording is a machine translation that a speaker has not read; the review list says so for every key, and the maintainer reads the Turkish texts at the end of the round

**UI hint**: yes
**Notes**: No Apple Developer ID exists yet, so packages stay unsigned until one does (D-025). macOS builds run in CI; manual checks need a real Mac.

### Phase 7: M6 — Linux (X11, then Wayland compositors)
**Goal**: Linux users get every feature their session allows, X11 first and then Wayland compositors, with what a session cannot do reported through platform capabilities, never faked.
**Mode:** mvp
**Depends on**: Phase 6
**Requirements**: LNX-01, LNX-02, LNX-03, LNX-04, LNX-05, LNX-06, LNX-07
**Success Criteria** (what must be TRUE):
  1. On X11, themes (including Application wallpapers) play on a desktop-type surface on every monitor at the right DPI, and the performance rules react to fullscreen apps and power events.
  2. On wlr-layer-shell compositors, and on KDE and GNOME through a plugin or extension where needed, wallpapers play on a background surface, and features a compositor cannot support (such as input forwarding or Application wallpapers) are reported per compositor.
  3. WebKitGTK, CEF, libmpv, libVLC and the built-in GStreamer engine play wallpapers; web wallpapers receive system data, the PipeWire/PulseAudio audio spectrum and MPRIS now-playing data.
  4. The tray works (AppIndicator on GNOME), XDG autostart starts Sucrose at login, data lives under the platform config directory, and the chosen package formats install and update Sucrose.
  5. Every `?` in the Linux column of `docs/FEATURES.md` (including the lock screen) is investigated and set.
**Plans**: TBD
**UI hint**: yes
**Notes**: Package formats are decided at the start of this phase and recorded in `docs/DECISIONS.md`. Linux builds run in Docker (official `rust` image) or CI; no Linux Rust toolchain is installed in WSL.

### Phase 8: M7 — Parity sign-off
**Goal**: Parity is proven and signed off: every legacy feature is ported or covered by an accepted decision, the Rust app uses less RAM and CPU than the C# one, and the C# code is gone.
**Mode:** mvp
**Depends on**: Phase 7
**Requirements**: SIGN-01, SIGN-02, MEAS-02
**Success Criteria** (what must be TRUE):
  1. Every row in `docs/FEATURES.md` is ported (✅) or covered by an accepted decision (➖), with correct Windows, macOS and Linux cells, and none of the "Legacy problems not to carry over" remains.
  2. In every scenario recorded in `docs/MEASUREMENTS.md` the release build uses less RAM and CPU than the C# app, and the always-on service is close to idle cost.
  3. `src/` is removed, and `CLAUDE.md` and `docs/` describe the finished project.
**Plans**: TBD
**Notes**: Removing `src/` ends its read-only reference role (D-016); do it only after SIGN-01 and MEAS-02 hold.

## Progress

**Execution Order:**
Phases execute in numeric order: 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. M0 — Foundation | 0/0 | Complete    | 2026-11-22 |
| 2. M1 — Video wallpaper on the desktop (Windows) | 29/29 | Complete    | 2026-11-23 |
| 3. M2 — Service, IPC and Portal connected | 50/50 | Complete    | 2026-11-25 |
| 4. M3 — Engines and the wallpaper API | 91/91 | Complete    | 2026-12-02 |
| 5. M4 — Product features | 122/122 | Complete    | 2026-12-17 |
| 6. M5 — macOS | 54/75 | In Progress | - |
| 7. M6 — Linux (X11, then Wayland compositors) | 0/TBD | Not started | - |
| 8. M7 — Parity sign-off | 0/TBD | Not started | - |

**Coverage:** 127/127 v1 requirements mapped; traceability in `.planning/REQUIREMENTS.md`.

## Backlog

### Phase 999.1: Follow-up — Phase 05 deferred UAT follow-up: Test 22 (BACKLOG)

**Goal:** Resolve the UAT checkpoint deferred during Phase 05 verification
**Source phase:** 05
**Deferred at:** 2026-12-17 during /gsd-verify-work 5 session completion
**Follow-ups:**
- [ ] Test 22: İkisini de ertele (Önerilen): fill the retention period and deletion procedure in .github/PRIVACY_POLICY.md lines 42-43 before the first signed release (the installer's consent page embeds the file; SignPath Foundation rule) (deferred 2026-12-17)

### Phase 999.2: Follow-up — Phase 05 deferred UAT follow-up: Test 23 (BACKLOG)

**Goal:** Resolve the UAT checkpoint deferred during Phase 05 verification
**Source phase:** 05
**Deferred at:** 2026-12-17 during /gsd-verify-work 5 session completion
**Follow-ups:**
- [ ] Test 23: İkisini de ertele (Önerilen): first tag run of release.yml with --require-signed once the SignPath release certificate exists; record the signature check and the lock screen DLL key parity (T-05-331, WR-14) (deferred 2026-12-17)

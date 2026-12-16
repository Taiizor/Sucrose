# Phase 5: M4 — Product features - Context

**Gathered:** 2026-12-03
**Status:** Ready for planning

<domain>
## Phase Boundary

A C# user can switch to the Rust app for daily use. Phase 5 delivers, on Windows:
- the store (Soferity v8) with the legacy-compatible cache and the theme report;
- theme authoring: create all six types, edit with per-language title and description, review, delete, import `.zip` with the `CompatibilityType` codes, export, publish; the card context menu (LIB-05) and drag and drop onto the library (LIB-07);
- wallpaper cycling, the live lock and sign-in screen wallpaper (DESK-10), hiding the desktop icons, the OS wallpaper from the theme thumbnail, keeping the computer awake;
- the 25 languages with RTL and a live switch, every settings key of `portal.md` §4, the full tray menu, Priority and Scheduler startup;
- Discord Rich Presence, crash reports and telemetry with the legacy opt-outs, logs and the log bundle, backup/restore/reset and clearing;
- an own signed installer, updater and uninstaller that installs over and migrates the C# install; TLS validation on every connection.

Requirements: STOR-01..05, THEM-01..05, LIB-05, LIB-07, SVC-01..08, DESK-08..11, UI-04, UI-06, TRAY-02, TRAY-04, FMT-04, FMT-05, SEC-01 (31).

macOS and Linux follow in Phases 6–7; anything those OSes cannot do is reported through platform capabilities, never faked (D-002). Platform-neutral crates (store protocol, update verification, i18n) stay cross-platform.

</domain>

<decisions>
## Implementation Decisions

### Planning rounds and process
- **D-01:** **Phase 5 is planned in six rounds, each planned only after the previous one has executed** (the Phase 4 D-31 pattern; later rounds cite real symbols, source grounding is on). Plan numbers and threat IDs continue across rounds.
  - **Round A — foundation:** UI-06 (25 languages, RTL, live switch), UI-04 (settings pages), TRAY-02, TRAY-04, DESK-08, DESK-09, DESK-11, SEC-01 (one shared HTTP client with TLS validation), plus the DESK-10 lock screen spike (D-16).
  - **Round B — store:** STOR-01..05, FMT-05.
  - **Round C — themes:** THEM-01..05, FMT-04, LIB-05, LIB-07.
  - **Round D — services:** SVC-01, SVC-02, SVC-05, SVC-06, SVC-07, SVC-08.
  - **Round E — packaging:** SVC-03, SVC-04 (installer, updater, uninstaller, C# migration).
  - **Round F — lock screen:** DESK-10, built on the Round A spike outcome.
  - UI-04 and TRAY-02 cover keys and menu items whose features arrive in later rounds. Round A builds the pages and the menu with what exists; each later round adds its own keys and items in their legacy places (Phase 3 D-16 pattern). A requirement completed across rounds follows the Phase 4 convention ("partial in Round X, completes in Round Y"; `requirements-completed` marks completion).
  - **Round A plans (05-01..05-20) — confirmed by the maintainer on 2026-12-03 before the plan check** (every recommendation taken):
    - Priority (D-36) is proven on the maintainer's PC in 05-18 steps S3–S5: consent at the start of 05-18, the write goes through the maintainer's own UAC prompt, the previous `Userinit` value is saved first and must read back exactly the same after S5; the backup key `HKLM\Software\Sucrose\UserinitBackup` stays until the Round E uninstaller removes it.
    - TRAY-04 is marked when the startup entries are written, read back and removed correctly; that Windows starts Sucrose from them at sign-in is proven in the Round E Sandbox trials (signing in here would also start the installed C# app and read the real data folder).
    - Deviation from the UI-SPEC: when the startup mode changes, the new entry is written and read back first, then the old one is removed, so a failure or a refused UAC prompt never leaves the PC without an entry for the stored mode.
    - DESK-09 steps W1 (the Windows picture set per monitor from the theme thumbnail, then restored and compared; needs DISPLAY9) and W2 (the maintainer turns a Windows slideshow on briefly, then restores their own background by hand) run in 05-18.
    - The +40% text-length captures use a Portal build feature `pseudo-locale` (off by default, built only into `target/pseudo`, never in CI or a release); it is not an app flag.
    - New `docs/DECISIONS.md` entries: the startup modes, D-35 and D-36 (05-09), and the lock-screen spike outcome (05-20, shown to the maintainer before it is written); the numbers are the next free ones at execution time (planned D-053, D-054). D-40 and D-41 go into `docs/FEATURES.md` only.
    - No new settings keys in Round A; new IPC messages and fields are appended under protocol version 14.
    - The xtask engine downloads also move to `sucrose-http` (one HTTP client); the only new crate in `Cargo.lock` is `rustls-platform-verifier`.
    - 20 plans instead of the research's 9 steps (no plan above 14 files; translations in four plans of six languages; the spike has its own checkpoint).
    - The spike needs a Hyper-V VM with Windows 11, a local account with a password, a checkpoint taken before the install and a way to copy files in and out. Without a VM, S0 and the stale-registration cleanup still run, S1 is recorded as pending and Round F starts with the S1 run.
    - The Turkish review (D-22) is 05-18 step TR1; the Turkish review marks are removed only after the maintainer says "Türkçe tamam".
    - The Phase 5 goal is not written as a user story (MVP mode); the plans say so and do not invent one.
  - **Round B scope (store, plans from 05-21) — confirmed by the maintainer on 2026-12-06 before the planner ran** (every recommendation taken):
    - **05-21 is the toolchain and gpui-kit upgrade at the Round A/B boundary**, the first plan of Round B; the store plans follow it. The maintainer chose the upgrade path over a pinned fork on 2026-12-06 (this closes the open UI-06 decision in STATE.md) and skipped gpui-kit 0.12.0, whose gpui-pre 0.3.15 (2026-11-30) predates both fixes Sucrose waits for.
      - Task 1 is a gate: gpui-kit 0.13 and the gpui-pre / gpui-pre-windows it pins are published (expected Monday 2026-12-07; crates.io showed gpui-kit 0.12.0 and gpui-pre 0.3.15 on 2026-12-06), and Zed PR #67281 (RTL glyph order in DirectWrite runs, merged 2026-12-03) and PR #67847 (native window teardown order, merged 2026-12-04; zed issue #66369) are in the published gpui-pre-windows source itself. The crate description's `zed@<sha>` was not found in zed-industries/zed, so release dates alone do not prove it. If either is missing: a checkpoint:decision (wait for the next weekly release, or continue Round B on gpui-kit 0.10 with UI-06 left open).
      - Then Rust 1.99.0 -> 1.100.1 (`rust-toolchain.toml`) first, then gpui-kit `=0.13` with the test-only `gpui` (gpui-pre) pin in lockstep.
      - No compile break is expected in the Portal (read from the 0.11/0.12 notes on 2026-12-06: no Calendar, WebView, custom IntoElement or PopupMenuItem literals). Re-check dialog focus (the first control focused on open; the priority.rs and restart.rs workarounds), the title bar and the RTL title padding, and the scrollbar; re-measure editor closes (the accepted vsync "invalid window handle" residual in STATE.md Blockers, Phase 3).
    - **UI-06 completes in Round B:** the A2 isolate capture and the Arabic and Hebrew eye checks (docs/GPUI.md "Right-to-left (D-23)" limit 1) run in Round B's final maintainer checkpoint, on a build with 05-21.
    - **Real Soferity writes (D-03) in Round B's final checkpoint**, each with the maintainer's approval at that step: one theme report clearly marked as a test (STOR-05); the install of the smallest store theme sends the Download post and one store search sends the Search post, with `TelemetryData` on (SVC-06 partial). Proof is the server accepting the real call (no HTTP 422). Automated tests use the local fake server only.
    - **FMT-05 two-way proof** in the same checkpoint: the real `%AppData%\Sucrose\Cache\Store` is backed up, the store cache the Rust app wrote (scratch data folder) is copied there, the maintainer opens the C# store page, and the copied files' modification times must not change (the C# app used them without downloading again); then the backup is restored. Only `Cache\Store` is touched, never the settings or the library.
    - **Planner confirmations (asked on 2026-12-06 before the plan check):**
      1. **Offline with a fresh cache: the legacy behavior stays** (the maintainer declined the planner's proposal). When Soferity cannot be reached the store shows Broken (D-37), even when the cached index is younger than `StoreDuration`; no behavior change is recorded.
      2. **`StoreStart` auto-starts every theme type, Application included, as the legacy app does** (the maintainer declined the proposed type check); D-38 is unchanged.
      3. **Identity GUID: pure Rust MD5, `md-5` 0.10.6 (RustCrypto, already in Cargo.lock) approved as a direct dependency.** The legacy `Space/Helper/Unique.Generate` tries MD5 first and falls back to the first 16 bytes of SHA-256 only when MD5 throws (FIPS policy; C# commits ab1d4794 and 71c4787d, 2026-06-30); the Manager's SHA-256 hash names a settings mutex and is not an identity. The pure Rust `md-5` does not use the OS crypto API, so a FIPS policy cannot block it and no SHA fallback is ported: the GUID equals the C# one wherever the C# MD5 ran. No other MD5 use exists in the Rust code; Round D's telemetry ids (Sid, AppId) follow the same rule. **Superseded by D-43 on 2026-12-09: the identity becomes a random per-installation ID.** The package check at the start of 05-27 rests on this record and does not stop the run.
      4. **All store network work runs in the service; the Portal reads the cache files and makes no network request.** The maintainer's condition: no memory growth, because the C# Portal did this work itself and its RAM kept growing. Store preview GIFs load on hover only and are released when the hover ends or the page changes (docs/GPUI.md atlas rule), the service's store caches are bounded, and 05-33 measures the Portal's and the service's memory over repeated store browsing (page changes and previews); memory that does not come back to its starting level is a FAIL of that step.
      5. **The Search post is also sent for library searches** (page "Library" or "Store", as the legacy app), with `TelemetryData` on; this closes the Phase 3 D-15 deferral, and the FEATURES sentence that says the search sends no telemetry is replaced. **Reversed for the Library page by D-44 on 2026-12-09.**
      6. **05-33 runs in two parts:** Part 1 with `TelemetryData` off (store browsing, the Turkish review of the new store strings in B1 per D-22, the Arabic and Hebrew checks, the C# app reading the Rust cache in B5 with the C# app closed during the copy, only `Cache\Store` touched); Part 2 with `TelemetryData` on in the scratch settings (the three real writes, each asked for again at its step).
      7. **Privacy notice for the first writes (asked on 2026-12-06 after the content pass):** Round B's Download and Search posts (with `TelemetryData` on; the Search post carries the raw query text, D-32) are the first points where user data leaves the machine. The in-app privacy text arrives with the Data rows of the Other page in Round D; the maintainer accepted the deferral because no user gets a Rust build before the Round E installer. Until then docs/FEATURES.md states what is sent.
  - **Round C scope (themes, plans from 05-38) — confirmed by the maintainer on 2026-12-08 before the planner ran** (every recommendation taken):
    - Requirements: THEM-01..05, FMT-04, LIB-05, LIB-07, with D-25, D-26 and D-27. LIB-05 is partial in Round C: the card items Add to Cycle and Remove from Cycle land in Round D with cycling (05-UI-SPEC delivery slices), so LIB-05 completes in Round D; the Lock Screen item is Round F and not part of LIB-05.
    - **Text and URL drops (LIB-07) keep the legacy behavior through a fork patch.** The drop target of gpui-pre-windows 0.3.16 (`src/window.rs`, `DragEnter`) asks only for `CF_HDROP` and answers `DROPEFFECT_NONE` otherwise, so a link dragged from a browser never reaches the Portal (files, `.zip` archives and `.url` files do). The maintainer chose to patch GPUI's Windows drop handling in a Taiizor fork the D-059 way (a new `docs/DECISIONS.md` entry, `[patch.crates-io]`, the `deny.toml` `allow-git` entry, a guard test that fails when the patch is unused, re-applied on every gpui-kit upgrade) over recording the gap. Pushing to the public fork is an outward step taken only with the maintainer's approval at that time; commit messages pushed there carry no `owner/repo#N` or PR URL.
    - **One real Soferity upload (THEM-05, D-03)** in Round C's final checkpoint: a small theme whose title marks it clearly as a test, uploaded once, with the maintainer's approval asked again at that step. Proof is HTTP 200 from `POST /v8/Optional/Upload/Theme/{guid}/{category}/{appVersion}` (not 422). The server stores the file in its upload folder with an `IsChecked=false` record, so it is not shown in the store, and allows 3 uploads per identity per day (`UploadOptionalController.cs`); the maintainer deletes the file and the record on the server afterwards. Automated tests use the local fake server only.
    - **Two-way C# archive proof (D-007; FMT-04, THEM-04 and the THEM-05 export)** in the same checkpoint: a theme created and exported by the Rust Portal is imported by the installed C# app (result Pass) and then deleted with the C# app's Delete; a theme exported by the C# app is imported by the Rust Portal in the scratch data folder. Nothing else in the real data is touched. The C#→Rust direction is also covered by automated tests on real store and Showcase archives.
    - **Planner confirmations (asked on 2026-12-08 before the plan check):**
      1. **`zip` 9.9.0 approved as a new workspace dependency** (MIT, zip-rs/zip2), `default-features = false` with only `deflate-flate2`; it adds `constant_time_eq` and `typed-path` to Cargo.lock. **Addendum (2026-12-09, at the 05-40 checkpoint):** Cargo.lock also gains `nix` 0.32.0 (MIT, nix-rust/nix), which `zip` 9.9.0 declares only for macOS and the BSDs (`default-features = false`, feature `fs`); it is compiled only on the macOS CI job, never on Windows or Linux, and no `zip` feature removes it. The maintainer approved it ("nix onaylandı"), so the new lock packages of 05-40 are `zip`, `constant_time_eq`, `typed-path` and `nix`. The package check of 05-38 rests on this record and does not stop the run (as md-5 in Round B).
      2. **The browser link drop goes through gpui-pre-windows only**: a one-line http(s) address read from `CF_UNICODETEXT` arrives as the single entry of GPUI's `ExternalPaths`, and the Portal treats it as an address, never as a file (one patched crate, one file; no new event in gpui-pre). **The patched gpui-pre-windows 0.3.16 lives in the existing Taiizor/gpui-pre repository as a second crate** (the maintainer's choice: the drop code is in gpui-pre-windows, not in gpui-pre, so it cannot go into the D-059 patch itself); `deny.toml` already allows that git source. The planner proves with a cargo check outside the Sucrose tree that cargo resolves both packages from that repository; only if it cannot, a new public repository Taiizor/gpui-pre-windows is used (also approved). The push still waits for the maintainer's "push onaylandı" at 05-51.
      3. **Every proposed deviation and every legacy-kept item of the planner's list is accepted as recommended**: safe extraction into `<key>.tmp` (zip-slip, link, count, size and ratio refusals shown as InvalidFile), no half-made folder after a failed or stopped Create, the atomic `SucroseInfo.json` write on Edit, a refusal text for too many files, no picker file filter (GPUI limit), the UI-SPEC menu labels and order and the two CompatibilityType rewordings, the `-2`/`-3` suffix and no 1 s/3 s waits on publish, the default preview for a video Media Foundation cannot scale; kept as legacy: Author/Contact prefill (the random `<user>@example.com`), YouTube addresses `IsYouTubeAll` accepts, the import details (numeric extension, case-sensitive `.zip`, the empty-tag rules, `Versionly.Increment`), EXE and MSI for Application, Auto Start through the D-38 path. The [ASSUMED] numbers are accepted (D-25 512 MiB / 2,000 files warn, 2 GiB / 20,000 files refuse; D-26 320 px, 1.5 MB, 3 s from 20 % at 10 fps; extraction 20,000 entries, 4 GiB, 1000:1).
      4. **05-39's verify may move one scratch test theme folder from `target/` into the real Recycle Bin** (a running service's bin cannot be faked); nothing else of the real data is touched.
      5. **05-54 adds one short RTL eye check**: in the Arabic UI the maintainer looks at the Create and Edit dialogs (about 3 minutes). The other unchecked items (caret and selection, long-text and font captures, Narrator, the 900 px header, DPI) stay machine-proven backstops.
  - **Round D scope (services, plans from 05-55) — confirmed by the maintainer on 2026-12-09 before the planner ran** (questions asked up front; the privacy decisions D-42..D-45 were asked first, because Round D builds the telemetry):
    - Requirements: SVC-01, SVC-02, SVC-05, SVC-06, SVC-07, SVC-08, and LIB-05 (the card items Add to Cycle and Remove from Cycle complete it), with D-20, D-21, D-28..D-34 and D-42..D-45. Round D's UI slice is the 05-UI-SPEC "Delivery slices" row D: the Wallpaper Cycling header action and dialog, the card items, tray Change Wallpaper, the Discord rows, the Data rows, the crash dialog and the service and renderer notices, the System tab and page, and tray Report Issue as a submenu with Create Log File. TRAY-02 and UI-04 stay partial until Round E (the update items); a requirement completed across rounds follows the convention above.
    - **No real Soferity write in Round D** (the maintainer chose "none"). Every Online, Analytic, Exception, Download and Search post is proven against the local fake server only (D-03). In every app run of the checkpoint the consent (D-42) is answered with both switches off, so nothing reaches the real server. If a step needs reporting on (to see the "report saved" line and the report file), that build sends its writes to a closed local address compiled into the crash-test feature below only; otherwise the step runs with reporting off. The real-server acceptance of the Online, Analytic and Exception payloads is not checked in Round D: SVC-05 and SVC-06 stay case 2 for that part and are left for a later `/gsd-verify-work`, as the maintainer accepted.
    - **Discord (SVC-02):** the eye check uses the maintainer's installed Discord (stable); Discord Canary is not installed. Detection goes through the `discord-ipc-0..9` pipes that every Discord build creates (05-RESEARCH T10), and Canary detection is proven by an automated test with a fake `discord-ipc` pipe server. During the check the "Wallpaper Engine" activity shows on the maintainer's Discord profile for a few minutes (never a theme name, D-34).
    - **Crash dialog check (SVC-05, D-31):** a Cargo feature, off by default and built only into `target/crash-test` (never in CI or a release, like the Round A `pseudo-locale` feature), lets that build's Portal panic once when an environment variable is set; the maintainer looks at the dialog (and the report file when reporting is on), about 3 minutes. It is not an app flag. The service crash notice is checked without any hook by ending the service process (`taskkill`).
    - New strings (the consent window, the ID row, the System page, the cycling dialog, the crash texts) follow D-22: machine translations into the other 24 languages and the Turkish review in the Round D checkpoint. The consent window and the ID row are not in 05-UI-SPEC: the planner writes their copy by the UI-SPEC rules and records the deviation.
    - Measurements stay unattended (D-02).
    - **Planner confirmations (asked on 2026-12-09 before the plan check; plans 05-55..05-75, every recommendation taken):**
      1. **Consent flow (D-42):** the window opens at the first Portal start in any mode except `--editor-only` and the crash mode; a user who never opens the Portal gets no separate notice (nothing is sent meanwhile); a migrated C# setting with both switches off counts as answered (the C# defaults were on, `src/Library/Sucrose.Manager/Manage/General.cs`), any other combination is asked once; while there is no answer the Data switches show off and toggling either one stores the answer with the values shown.
      2. **Identity (D-43):** a random version 4 GUID ("D" form, lower case) in `General.InstallationId` from std's `RandomState` (no new crate); the answer in `General.ConsentAnswered`. Reset Settings and Restore keep the ID; the answer follows the settings (a reset clears it, a zip restore takes the backup's, a C# folder has none, so the window asks again). `md-5` becomes a dev-dependency only (the crash-report AppIds are the legacy MD5-GUIDs of fixed app names, stored as constants and proven by a test); `sucrose_sysinfo::identity` (user name and SID reads) is removed.
      3. **Copy (UI-SPEC deviation):** the consent window "Choose what Sucrose may send" with the body, the two switches and their Other page hints, "A store search sends the text you typed.", the random-ID note, "Read the Privacy Policy", buttons Ask Me Later and Save My Choice; the ID row "Installation ID" with Copy ID and Make New ID and the question "Make a new installation ID?" (Make New ID / Keep Current ID); cycling times written "= 1 h 30 min".
      4. **Discord:** an own client of about 200 lines over std instead of `discord-rich-presence` (its pipe names cannot be redirected, so its tests would reach the real Discord); no new Cargo.lock package; `zip` (approved in Round C) added to `apps/sucrose`, `interprocess` (already in the workspace) a dev-dependency of `apps/sucrose` for the fake pipe.
      5. **Two non-legacy items accepted:** `BackgroundImage` is sent empty in the Analytic post (a file path holding the user name, D-32's reason; the server does not require it, `AnalyticTelemetryController.cs`), and the Analytic post stops after 3 HTTP 4xx answers in one run (legacy retried every 10 minutes forever, looping on a 422).
      6. **Rust-structure differences accepted:** restore, reset and the clears run live (no kill and relaunch); Clear Logs keeps the files of the Sucrose processes running now (the UI-SPEC "Logs of the current run are kept"; corrected from "today's files" during the 2026-12-09 plan check, one function gives the size shown and the size deleted); Clear Library also deletes the themes' Properties copies (as D-27); the crash dialog (`sucrose-portal.exe --crash`) gets the language, theme and reporting state on stdin from the crashed Portal; Discord is found by its pipes (Canary included); the service crash notice uses a start marker; new AppNames `Sucrose.Service` and `Sucrose.Renderer` (the Portal keeps `Sucrose.Portal`) and AppFramework `Rust`; model and manufacturer from the SMBIOS registry values instead of WMI; the D-20 key is `Cycling.MonitorType` with `Own` (default), `Same`, `Target`. Kept as legacy: the log bundle is not redacted (`src/Shared/Sucrose.Shared.Launcher/Helper/Create.cs`).
      7. **[ASSUMED] numbers accepted:** Discord retries every 5 s, then every 30 s after 60 s of failures, 64 KiB frame cap; crash reports scanned every 60 s; the crash-test panic 5 s after the window opens; crash payload cap 256 KiB; Analytic stops after 3 rejections.
  - **Round E scope (packaging, plans from 05-76) — confirmed by the maintainer on 2026-12-15 before the planner ran** (questions asked up front; every recommendation taken, except that the planner proposes the update signature format):
    - Requirements: SVC-03 and SVC-04, with D-04..D-14. SVC-06 completes with the Update post (the maintainer's decision of 2026-12-10), TRAY-02 with tray Check for Updates, UI-04 with the Update group on the Other page; Round E's UI slice is the 05-UI-SPEC "Delivery slices" row E (the Update group on Other, the About additions Check for Updates and Last Checked, the Update window, tray Check for Updates, the installer window, the uninstaller dialog). TRAY-04 is already Complete; its sign-in start (Windows starts Sucrose from the startup entry at sign-in) is proven in the Sandbox trials (Round A note above). The uninstaller removes `HKLM\Software\Sucrose\UserinitBackup` (Round A note above). Round F (DESK-10) is not part of Round E. The two small STATE items (the `notice dismissed` log line writing `kind` twice, `apps/sucrose/src/notices.rs:187`, and 05-UI-SPEC's layout text near line 615) stay for `/gsd-quick`.
    - **D-14 SignPath in Round E:** the `docs/DECISIONS.md` entry that supersedes D-025's "existing certificate", a GitHub Actions release workflow that builds the packages on GitHub-hosted runners and submits them to SignPath, the code-signing policy in the README, and a version resource (product name and version) in every signed binary. The SignPath Foundation conditions (signpath.org/terms) apply: the installer shows the privacy policy and offers the Automatic Error Reporting and Share Usage Statistics choices (D-42; an answer given there is stored and the Portal does not ask again); upstream DLLs (libmpv, libVLC, CEF) ship unsigned inside the package and are never signed with the Foundation certificate; every release is approved by hand in SignPath. Release-signing does not work yet (the "Release certificate 2026" CSR is pending); test-signing works.
    - **One real SignPath run with the test-signing policy** in the final checkpoint: the maintainer creates the API token of the SignPath submitter user "CI builds", adds it as the GitHub secret `SIGNPATH_API_TOKEN` and approves the push of the commit that holds the workflow; the workflow runs once, the signed packages are downloaded and their signatures checked. Nothing is published (publishing stays the maintainer's release decision, D-06). Release-signing uses the same workflow once the certificate is issued.
    - **Update keys (D-12): the real key pairs are made in Round E, locally.** In the final checkpoint the maintainer runs the `cargo xtask` key command, which writes the active and the backup key pair to a folder outside the repository (for example `../Certificate`); the maintainer keeps the backup private key offline; both public keys go into the code. The `.sig` is made on the maintainer's machine by xtask from the SignPath-signed packages downloaded from CI, so it covers the final signed bytes. A private key never goes to GitHub or into the repository and is never logged. Sandbox trials and automated tests use test keys.
    - **One real Update post (SVC-06)** in the final checkpoint: a release build with a scratch data folder, the consent answered with Share Usage Statistics on, runs one update check, which sends the Update post (legacy: at every check while `TelemetryData` is on, `src/Update/Sucrose.Update/View/MainWindow.xaml.cs` `StepNetwork`). Proof: status=200 and the maintainer finds the record on the server (and deletes it). Automated tests use the local fake server only (D-03).
    - **Stay Awake override: ported** (closes the pending 05-18 A10 decision). Legacy (`Power.cs`): while Stay Awake is off, an elevated `powercfg /requestsoverride PROCESS <WebView2/CefSharp exe> DISPLAY SYSTEM` stops the web engines from keeping the display on while a video plays. The 05-18 A10 measurement showed both Rust web engines keep the display on with Stay Awake off. The Rust port writes the override through a typed elevated verb (UAC, as legacy), records every override it wrote under `HKLM\Software\Sucrose\PowerOverride`, and the uninstaller removes exactly those (05-RESEARCH, DESK-11 note). The `docs/FEATURES.md` Stay awake row leaves 🟨 when this is proven.
    - **Privacy policy placeholders (D-45):** the maintainer writes the retention period and the deletion procedure at a step of the final checkpoint; the plan asks there, writes them into `.github/PRIVACY_POLICY.md`, and the installer check reads the final text.
    - **Install layout (D-04): the program files live in one subfolder, `%LocalAppData%\Sucrose\App\`** (`sucrose.exe`, `sucrose-portal.exe`, the engines). An update swaps the whole version by renaming that one folder (D-09). Startup entries, shortcuts, the Uninstall key and the GPU-preference values point into `App\`.
    - **Update signature format (D-11): the planner proposes it** (05-RESEARCH T11 has a proposal: one `Sucrose_Bundle_<arch>_<version>.sig` per architecture and version covering both assets), and the maintainer confirms it before the plan check, so no checkpoint:decision is needed during execution.
    - The push of `develop-rust` that STATE listed before Round E is done (`develop-rust` equals `origin/develop-rust` on 2026-12-15).
    - **Planner confirmations (asked on 2026-12-15 before the plan check; plans 05-76..05-99, every recommendation taken):**
      1. **Update signature format (D-11, recorded as D-063):** one `Sucrose_Bundle_<arch>_<YY.M.D.R>.sig` per architecture and release, JSON with `format`, `version` 1, `release`, `arch`, `key` (first 8 bytes of the SHA-256 of the public key), `assets` (name, size, sha256 of the `.exe` and the `.7z`) and `signature`. Ed25519 signs a fixed text, not the JSON bytes: `sucrose-update-signature v1`, `release <version>`, `arch <arch>`, `key <id>`, then one `asset <name> <size> <sha256>` line per asset sorted by name, each line ending in LF. Checks in order: size at most 1 GiB and equal to the signed size; SHA-256; the Ed25519 signature with the key named by its id; the release equals the tag and is newer than the running version; the architecture equals the build's; for the `.7z` the 7z magic and the inner `.exe` matching the signed `.exe` digest; Authenticode only when Windows trusts the signer, and then it must be "SignPath Foundation". `cargo xtask update-keys --out <folder outside the repository> --embed` writes the two public keys into the code itself; the embedded key set stays empty until 05-98, so product builds refuse every update until then. The difference from 05-RESEARCH T11 (architecture and key id inside the signed text) was accepted.
      2. **D-054 is settled with option (a):** a separate helper `sucrose-elevate.exe` with a static VC++ runtime whose import table holds only KnownDLLs, checked by `cargo xtask ci` and CI (05-76).
      3. **SVC-04 wording:** REQUIREMENTS.md changes "signed with signtool" to "signed through SignPath in GitHub Actions (D-14; development builds with local signtool)", and the 05-98 test-signing run counts as the signing proof while the release certificate is pending (the maintainer's acceptance of the reworded proof).
      4. **VC++ runtime (05-89 runs):** the setup, built with a static runtime, installs the VC++ Redistributable the way the Portal's prerequisite dialog does (same address, Microsoft signature check, the OS's own prompt), because `sucrose.exe` and the Portal cannot start without it. This narrows D-028's "user-installed prerequisite with download hints" for the VC++ runtime; 05-89 records it. The option the maintainer chose also said that CLAUDE.md and FEATURES are updated to this behavior; 05-92 Task 3 rewords the closing clause of CLAUDE.md non-negotiable 3.
      5. **Sandbox proofs:** the TRAY-04 sign-in start is shown by a restart started inside the Sandbox (its data survives, Windows 11 22H2 and later), recording `sucrose.exe` starting from `App\`; D-06 is proven by step S2 starting the Rust installer exactly as the C# updater does plus 05-78's port of the C# matching rule tested against the live release list; installer and updater RAM/CPU are measured inside the Sandbox (D-08).
      6. **Accepted behavior and UI-SPEC deviations:** the compact Update window talks to the service (the service owns the update state; the Portal makes no network request); a first install opens on a consent page that shows the privacy policy (SignPath Foundation terms, D-42); the Stay Awake override as legacy (`StayAwakeStateChecked` in `src/Portal/Sucrose.Portal/ViewModels/Pages/Setting/WallpaperSettingViewModel.cs`: written only when the user toggles Stay Awake, one UAC prompt each time, for `sucrose.exe` and `msedgewebview2.exe`, an override Sucrose did not record is never touched, the WebView2 override is machine-wide as before); a refused UAC prompt for a C# Priority entry rolls the whole install back; six elevated verbs; the uninstaller acts only on a Rust install; the temporary uninstaller copy deletes itself with `cmd /c`; processes are stopped by file path; shortcuts point at `App\sucrose.exe`; the C# Priority conversion and a profile path with a space are tested with simulated OS calls only (the Sandbox trial uses Scheduler).
      7. **Real posts in 05-98:** turning Share Usage Statistics on also sends one Online and one Analytic post next to the Update post; all three carry the scratch installation ID and the maintainer deletes them on the server.
      8. **Release workflow and the rest:** a push to `develop-rust` that changes `release.yml` runs test-signing and a `v<YY.M.D.R>` tag runs release-signing (`workflow_dispatch` only works on the default branch `develop`); each run makes two SignPath requests (binaries, then the installers that hold them), so a release needs two manual approvals; the maintainer adds the repository variable `SIGNPATH_ORGANIZATION_ID` and pastes the two artifact configurations of `docs/RELEASE.md` into SignPath; the README "Code signing policy" goes to `develop-rust` and must be copied to `develop` before release-signing; no new Cargo.lock package (`ring`, `embed-resource`, `sevenz-rust2` are already locked), three new workspace members `sucrose-update`, `sucrose-setup`, `sucrose-elevate`; the [ASSUMED] numbers of the planner (1 GiB cap, 5 s stall, 4 MiB release list cap, 5 s run before old folders are deleted, 10 s process stop, 3 s self-delete wait, logon record 60 s after sign-in, 20 MB/s trial limit); `SUCROSE_BUILD_VERSION` is a packaging-only build variable and the `update-trial` Cargo feature is built only into `target/update-trial`, never in CI or a release.
  - **Round F scope (lock screen, plans from 05-109) — confirmed by the maintainer on 2026-12-16 before the planner ran** (every recommendation taken):
    - Requirement: DESK-10, with D-15..D-19 and the consequences of `docs/DECISIONS.md` D-055. Round F's UI slice is the 05-UI-SPEC "Delivery slices" row F: the library card item Lock Screen (Video and Gif themes, "(Selected)" suffix) and the Lock Screen dialog, with its unsupported state. Round F is the last round: phase verification, code review and phase completion follow it.
    - **The full S1 run ran before the planner** (the maintainer's choice "S1'i şimdi koş"), with the same Round A spike package (SHA-256 matched on the host and inside the Sandbox) in Windows Sandbox with a known password on the Sandbox account. Record: `05-ROUND-F-S1-RECORD.md` in this folder. Results: the unlock works with the hook installed (a U0 lock without the spike unlocked too); live synthetic frames at 30.1 fps, both XAML elements swapped; at the unlock the next tick failed with `0x80004003` (E_POINTER, the elements were already gone), the fail-safe's restore of both elements failed and the session stopped with `error`; no `the LogonUI window is gone` or `worker finished` line; no crash (no Application Error or WER entry, LogonUI.exe gone after the unlock). The Sandbox reports Windows 10.0.26100.9974 (24H2) while the host reports 10.0.26300.9974, so D-055's "the Sandbox runs the host's build" does not hold for the build number.
    - **Branch: live playback through the credential-provider DLL** (the maintainer's choice "Canlı oynatma"; the D-16 branch "it works"), with the official still-image API (`LockScreen.SetImageFileAsync`) as the fallback where the hook finds no element (D-055 capability rule: never faked; macOS and Linux report unsupported). The production DLL must detect the end of the lock session (the unlock) and stop sending frames without an error and without restore attempts on elements that are gone; an error line at the unlock is a FAIL in the final checkpoint. The first Round F plan writes a new `docs/DECISIONS.md` entry (the next free number at execution time, planned D-068) that records the S1 outcome, selects the branch, corrects D-055's Sandbox-build statement and names the teardown defect; D-055 itself stays as written (append-only).
    - **Final maintainer checkpoint: Windows Sandbox first, then the maintainer's PC** (the maintainer's choice "Sandbox, sonra bilgisayarım"). In the Sandbox, with a Round F install package (the Round E setup), the whole flow: a Video and a GIF theme on the lock screen, Fit Mode, Mute, Sync with Desktop (on Apply, D-18), turning the feature off unregisters the provider, the uninstaller's cleanup, and the unlock with a known password. Only if the Sandbox run is clean: the same flow on the maintainer's PC after a restore point and the maintainer's explicit consent at that step (05-19 runbook section 5); a declined or skipped PC step leaves DESK-10's PC part under case 2.
    - **Measurement unattended inside the final checkpoint** (the maintainer's choice): LogonUI.exe memory and CPU sampled while the screen is locked, live playback on and off, and the Portal's Apply step; release build; results in `docs/MEASUREMENTS.md`. No extra maintainer step.
    - Open items the planner resolves (the plans list its proposals for the maintainer's confirmation before the plan check): the production CLSID (new; never the spike's `{5C5047F6-…}` or the legacy `{7C4B13B8-…}`); the DLL's admin-only folder and the protected medium copy (05-RESEARCH "D-18 — the route with the fewest UAC prompts"); the signature check of the copied DLL before registration (D-17) while the SignPath release certificate is pending and development builds are unsigned; the elevated verbs in `sucrose-elevate` (D-054 option a); the matching uninstaller and updater steps (Round E code); real Video and GIF decoding inside LogonUI (S2, not proven by the spike); the D-055 `OriginalImageFile` read defect (the still-image fallback needs the user's picture to restore it); the attribution of ported code (D-19, D-055).
    - **Planner confirmations (asked on 2026-12-16 before the plan check; plans 05-109..05-122, every recommendation taken):**
      1. **Production CLSID `{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}`**, provider name "Sucrose Lock Screen", DLL `sucrose_lockscreen.dll` (one-way: every later registration, uninstaller and updater finds the provider by them). Never the spike's `{5C5047F6-…}` or the legacy `{7C4B13B8-…}`.
      2. **One folder `%ProgramFiles%\Sucrose\LockScreen\`** for the DLL, the protected medium copy, the config, the status and the logs (one-way), not `%ProgramData%`: on the maintainer's PC `C:\ProgramData\Sucrose\LockScreen` already exists from the legacy branch (2026-11-15) with the maintainer's account at full control and Users allowed to add files (icacls read by the orchestrator on 2026-12-16), which D-17/D-18 forbid for a folder the SYSTEM side reads.
      3. **Signature parity and a machine check:** the copied DLL must have the same Authenticode state as the `sucrose-elevate.exe` that copies it (both signed by SignPath Foundation in a release, both unsigned in development and trial builds) and the OS's machine type (an x86 package on 64-bit Windows reports live playback unsupported). Maintainer follow-ups: the next push that changes `release.yml` starts a real SignPath test-signing request; the binaries artifact configuration is pasted into SignPath again before release-signing.
      4. **The medium reaches the elevated helper over a one-shot pipe**, not by the helper reading the user's library (a deviation from 05-RESEARCH Pattern 4 / "D-18 — the route"): the command line stays `--elevated lock-apply` with no path, the helper opens the pipe at the identification level only. Reason: an elevated process sees neither `SUCROSE_DATA_DIR` nor, when another administrator's password is typed, the user's profile.
      5. **No new Cargo.lock package:** `windows-core` 0.62.2, `image` 0.25.10 and `sha2` are already locked (checked by the orchestrator); the only new entry is the workspace crate `crates/sucrose-lockscreen`.
      6. **Choices and changes from legacy, all accepted:** any XAML error that is not the end of the lock session restores the original image at once (the D-055 rule; legacy waited for 3 errors in 30 s); the legacy 960 px canvas; GIF decoded in pure Rust (`image`) instead of WIC; Mute on by default (the legacy core's `AudioVolume` default is 0), unmuted sound at the stream's own level with the legacy 0.6 s fade; a crash guard (2 failed starts, then inert until the next Apply; the Windhawk mod's rule) replaces the spike's 30-minute dead-man timer as its production equivalent; the updater asks once, only when the DLL changed, and a refused prompt keeps the old DLL working; an Apply that changes nothing raises no prompt; Sync takes `Library.Selected`; on a Windows build where no element was found the DLL does not search again at every lock (it tries again after a Windows update).
      7. **UI-SPEC additions:** a `Checking` note while the Windows build has not been checked yet (it becomes supported when the first lock finds the elements), a `PreviousUnknown` note in still-image mode when Windows did not give back the user's previous picture, the card item hidden where the platform reports no support (macOS, Linux), and "(Selected)" in still-image mode too.
      8. **The early Sandbox checkpoint 05-114** (about 15 minutes, before the service and Portal work): a video, a GIF, sound and Off, each with a clean-unlock check; a failed check asks the maintainer "Düzelt" or "Devam".
      9. **Final checkpoint 05-122:** the Sandbox flow first; the still-image fallback is run inside the Sandbox by writing a "not found" status by hand (the only way where live playback works); then the measurement and the Turkish review; last the optional PC part with the release build and a scratch data folder after a restore point and the maintainer's consent at that step; declined → DESK-10's PC part is case 2.
      10. **[ASSUMED] numbers accepted** (each named in D-069): 2 GiB medium cap; a 10-minute wait for `lock-apply` (the other verbs keep 60 s); a 30 s pipe timeout; a quiet end after the window is hidden for 2 s or the images are gone for 30 s; crash guard at 2 strikes and 1 s of password screen; the log stops growing at 1 MiB; verified builds {26100}; the Sandbox password "Sucrose-F1!"; the list of HRESULTs that mean the images are gone; the H.264 test clip made with ffmpeg and never committed.
      11. **Crash guard reset (asked again after the content pass, 2026-12-16; "Yeni kural"):** only the password screen visible for 1 s, the lock-screen images going away after they were shown (the unlock, as the S1 log shows), or a quiet end reset the strikes; a first frame resets nothing, so two starts in a row that each crash during playback turn the guard on until the next Apply. Accepted cost: two very quick unlocks in a row (for example Windows Hello) where LogonUI ends before the DLL logs the images going away can turn the guard on; the next Apply clears it.
      12. **Clean-unlock check (asked again after the content pass, 2026-12-16; "Daha sıkı kontrol"):** the 05-114 and 05-122 checks fail a lock whose log has an error-vocabulary line, and also a lock whose log has no end line (neither the quiet end nor the images-went-away line: "end not observed").
- **D-02:** **Each round ends with a short maintainer checkpoint**: at most about 30 minutes, the step-to-requirement table shown up front, only steps that mark a requirement, one sample per engine. RAM/CPU measurements run unattended (release build).
- **D-03:** **The real Soferity server:** reads (store index, `Pattern`, files, `Kernel/Release`) go to the real v8 endpoints. Writes (telemetry, exception, report, upload/publish) go to a local fake server in automated tests. The fake server URL is injected from test code, not through an app flag or setting. A real write happens only in a maintainer checkpoint, with the maintainer's approval.

### Installer, C# migration and uninstaller (SVC-04)
- **D-04:** **Per-user install into `%LocalAppData%\Sucrose`, replacing the C# install.**
  - The installer removes the C# program folders (`Sucrose.Backgroundog` … `Sucrose.Watchdog`, including `Sucrose.Runtime` and `Sucrose.Undo`).
  - It takes over the Desktop and Start Menu shortcuts `Sucrose Wallpaper Engine.lnk` and the `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose` entry.
  - `%AppData%\Sucrose` (settings, library, cache, Showcase, `Properties`, `Web`) stays in place; the existing migration applies (Phase 3 D-01, Phase 4 D-20/D-35).
  - The app itself needs no UAC. Going back to C# means re-running the C# installer.
  - **Install layout (confirmed by the maintainer on 2026-12-15, Round E):** the program files live in `%LocalAppData%\Sucrose\App\`; see D-01 "Round E scope".
  - — **Reversibility:** one-way — once released, every later updater and uninstaller relies on this layout, and C# installs are replaced in place. **Confirmed by the maintainer on 2026-12-03.**
- **D-05:** **The installer converts the C# startup entry** (this resolves the Phase 3 deferred item).
  - It removes the C# entry: the HKCU Run value, the `\Sucrose\Autorun for Sucrose` task, or the C# Launcher path in Winlogon `Userinit` (through UAC).
  - It writes the Rust entry in the same mode; `RunStartup` is already migrated. Normal mode → Run value `Sucrose.Service` (D-034). Scheduler → task `\Sucrose\Sucrose.Service` (D-35). Priority → `Userinit` (D-36).
  - Phase 3 D-08 still holds for the Portal: the Portal never touches a C# entry; only the installer's migration converts it.
- **D-06:** **The Rust package can be picked up by the C# updater.**
  - It is published with the asset names the C# updater looks for in v8 `Kernel/Release`: `Sucrose_Bundle_.NET_11.0_<x64|x86|ARM64>_<version>.exe`, and the `.7z` form with the installer inside.
  - The installer accepts the legacy silent flags `-s`, `/s`, `-silent`, `/silent`.
  - Research confirms the C# matching rules: `ExtensionType`, the `.NET_Framework_4.8` fallback, `Versionly.Compare` against the D-029 version, the 7z magic check.
  - It is proven in Windows Sandbox in this phase. When to publish is the maintainer's release decision, not part of this phase.
  - **Asset names (research answer, confirmed by the maintainer on 2026-12-03; supersedes the `.NET_11.0` name above):** the Rust packages are published as `Sucrose_Bundle_.NET_Framework_4.8_<x64|x86|ARM64>_<version>.<exe|7z>`, the token every C# updater build falls back to (`.NET_11.0` is matched only by net11 updater builds). The release tag has four numeric parts, `v<YY.M.D.R>`, with no digits in any suffix (`Versionly.Clear` keeps every digit and dot). The detached signature asset is named `Sucrose_Bundle_<arch>_<version>.sig`, so the C# `string.Contains` match can never pick it as the installer. The first hop from C# to Rust is verified only by the legacy 7z magic check (05-RESEARCH).
  - — **Reversibility:** one-way — once published, every C# install with auto-update pulls the Rust app. **Confirmed by the maintainer on 2026-12-03.**
- **D-07:** **The installer UI is a small GPUI window** (`apps/sucrose-setup`, planned in `docs/ARCHITECTURE.md`).
  - It uses the system language with the Portal's 25 languages and RTL, and shows a progress bar, an error page and Start at the end.
  - Silent mode shows no window.
  - The legacy Bundle's 60+ languages and random background images are not carried over; record that in `docs/FEATURES.md`.
- **D-08:** **Installer, update, migration and uninstall trials run in Windows Sandbox.** The maintainer's machine runs Windows 11 Education, and `WindowsSandbox.exe` is present.
  - Each trial installs the real C# package first, then runs the Rust installer, an update and the uninstaller.
  - The maintainer's own C# install and `%AppData%\Sucrose` are never touched by these trials.
  - The maintainer opens the Sandbox; the plan ships the configuration and the script (generated by `cargo xtask`, D-014).
- **D-09:** **Stage, verify, then swap.**
  - The package is extracted to a staging folder and its signature and every file hash are verified; only then are the old program folders replaced.
  - Any failure leaves the previous install (C# or Rust) working.
  - The legacy Bundle wiped the install folder on failure; record the fix under "Legacy problems not to carry over".
- **D-10:** **Uninstaller.**
  - The legacy dialog stays: Yes (app and settings), No (app only, keep settings), Cancel.
  - The quiet uninstall (`-s`, `QuietUninstallString`) really runs (it was a no-op) and keeps the data, like No.
  - Every mode removes every startup entry (Run value, task, `Userinit` part) and every GPU-preference value, including the DESK-12 value for sucrose.exe.
  - It unregisters the lock screen provider through its elevated step (D-17).

### Updates and signing (SVC-03, D-019, D-025)
- **D-11:** **Update packages carry an Ed25519 signature plus SHA-256.**
  - The signature is a detached file published as one more asset of the release, so v8 `Kernel/Release` needs no change.
  - Ed25519 is the trust anchor on every OS.
  - Authenticode is required only when the package is signed with a certificate Windows trusts and the publisher name matches. It is skipped while the certificate is self-signed (D-14), so a certificate change never breaks updates.
  - Reuse `crates/sucrose-platform/src/os_windows/trust.rs` for the Authenticode part.
  - On a failed check: delete the file and show the error; Try Again downloads again; manual download opens the release page, never the raw asset URL. The legacy TRY AGAIN opened the unverified asset in the browser.
  - — **Reversibility:** one-way — the public keys and the signature format ship inside every updater, and a released version can only verify what it knows. **Confirmed by the maintainer on 2026-12-03.**
- **D-12:** **Keys.**
  - `cargo xtask` generates the key pair.
  - The private key never enters the repository. xtask reads its location from an environment variable, like signtool (D-025), and never logs it.
  - Two public keys are embedded: the active one and an offline backup. If the active key leaks, an update signed with the backup key rotates to a new pair.
  - — **Reversibility:** one-way — same reason as D-11. **Confirmed by the maintainer on 2026-12-03.**
- **D-13:** **Update settings.**
  - `ExtensionType` (`.exe` / `.7z`) stays visible.
  - `ModuleType` (Native/Downloader) is migrated and kept but not shown: the Rust updater has one downloader, so the choice would do nothing. Record it in `docs/FEATURES.md`.
  - Channels (Release/PreRelease), `Auto`, `AutoType` and the bandwidth limit stay, with the legacy limit-type bug fixed (SVC-03). `ServerType` is already gone (D-020).
- **D-14:** **Windows code-signing certificate.**
  - The current certificate is self-signed (`CN=Taiizor`, `CA:TRUE`) and expires on 2027-01-04. Windows does not trust it, so signed files still show an unknown publisher.
  - Before Round E, research compares trusted options and the maintainer picks one: SignPath Foundation (free signing for open-source projects), Certum Open Source Code Signing, and whether Azure Artifact Signing is available from Turkey. A new `docs/DECISIONS.md` entry then supersedes D-025's "existing certificate".
  - Until then, development builds are signed with a new self-signed certificate made with a new key and a new password.
  - All signatures are RFC 3161 timestamped (`/tr`), so signed files stay valid after a certificate expires.
  - signtool keeps reading the certificate location and password from environment variables (D-025).
  - **Chosen: SignPath Foundation (maintainer, 2026-12-03, after the research comparison).** Azure Artifact Signing is not available in Turkey for individuals or organizations, and Certum's open-source certificate lives on a card that does not fit CI. Release signing runs in GitHub Actions instead of local signtool; the publisher name becomes "SignPath Foundation", which the D-11 Authenticode check must expect. The application needs a first signable release, a code-signing policy in the README, the reviewer and approver roles, and an honest description of the lock-screen provider and the `Userinit` entry. A paid OV certificate is the fallback. Development builds keep the new self-signed certificate. The `docs/DECISIONS.md` entry that supersedes D-025's "existing certificate" is written in Round E.

### Lock screen (DESK-10, D-026)
- **D-15:** **Mechanism: the hardened legacy approach.**
  - A Rust `cdylib` dummy credential provider (no tile) makes LogonUI load Sucrose's DLL. The DLL's XAML hook feeds Video/GIF frames into the lock-screen image elements (`docs/legacy/lock-screen.md` §4).
  - A `docs/DECISIONS.md` entry records the mechanism before Round F builds it (D-026). `unsafe` stays in an FFI crate with `// SAFETY:` comments (D-011).
  - — **Reversibility:** costly — the elevated install layout, the provider CLSID and the matching uninstaller and updater steps depend on it. **Confirmed by the maintainer on 2026-12-03.**
- **D-16:** **A spike in Round A decides whether live playback works** on the maintainer's Windows build.
  - It loads the Rust `cdylib` into LogonUI and shows live video through the XAML hook.
  - If it works, Round F builds the feature.
  - If not, the feature falls back to the official still-image lock-screen API (a frame or the thumbnail of the theme, live playback reported as unsupported), and the outcome goes into `docs/DECISIONS.md`.
  - The spike's maintainer step is a lock and an unlock.
  - **Spike environment (maintainer, 2026-12-03):** the maintainer's PC runs Windows build 10.0.26300, newer than the 23H2/25H2 builds the Windhawk mod documents. Stage S0 (the official still-image API, no admin, no DLL) runs on the maintainer's PC. Stage S1 (the DLL loaded by LogonUI with synthetic frames) runs first in a Hyper-V VM, or in Windows Sandbox if it shows a lock screen; on the maintainer's PC only after a clean VM run and with the maintainer's explicit consent at that time. The spike installer removes the stale legacy credential provider registration that still points to a missing DLL (one elevated step). A written recovery path (restore point, offline registry hive from the Windows Recovery Environment) exists before the first lock.
- **D-17:** **Hardening against the legacy problems** (`lock-screen.md` §7–8).
  - The DLL is installed into an admin-only folder (for example under Program Files) and its signature is verified before registration. The legacy DLL was registered from `%LocalAppData%`.
  - Registration and unregistration go through an explicit UAC step. Turning the feature off unregisters the provider (D-008); the legacy version left it registered and inert.
  - The uninstaller and the updater have matching elevated steps.
  - There are no long waits in `DllMain`, and the native side does no SYSTEM writes into user-writable folders.
- **D-18:** **SYSTEM-side code reads only a protected copy of the medium.**
  - The medium is copied through UAC into an admin-only folder; the SYSTEM code never opens a path from the user's library. Sync with Desktop updates the same copy.
  - Research finds the route with the fewest UAC prompts. If every change needs one, Sync with Desktop runs only on an explicit user action; record that in `docs/FEATURES.md`.
  - **Research answer (confirmed by the maintainer on 2026-12-03):** every change needs one UAC prompt, so Sync with Desktop updates the protected copy only when the user presses Apply to Lock Screen, not on every desktop theme change (the UI-SPEC's second variant). Record it in `docs/FEATURES.md`.
- **D-19:** **The Windhawk mod `lock-screen-live-wallpaper` (v1.1.0, GPL-3.0) is the reference and a code source for the spike.**
  - Use it for the XAML hook, the LogonUI/LockApp split, the fail-safe, the crash guard, hardware decoding with software fallback and the first-frame cache.
  - Code may be ported with attribution once research confirms license compatibility with Sucrose's `GPL-3.0-only`.
  - Sucrose loads its own DLL through its credential provider; there is no dependency on Windhawk.
  - Keep the legacy user-visible parts: the "Lock Screen" card action for Video/GIF with "(Selected)", Enable, Fit (Cover/Fill/Fit/Center), Mute, Sync with Desktop.
  - **License (research answer, confirmed by the maintainer on 2026-12-03):** the mod's GPL-3.0 code is compatible with Sucrose's `GPL-3.0-only`; ported code carries attribution and a modification notice. Telling the mod author is optional and not part of any plan.

### Wallpaper cycling (SVC-01)
- **D-20:** **A new setting decides how cycling treats several monitors.** It lives in the Wallpaper Cycling dialog, with three choices:
  - **Each monitor in its own order** (default);
  - **All monitors to the same theme**;
  - **Only the target monitor** (the Display Preferences `ScreenDevice` target, Phase 4 D-02).

  The maintainer asked for a choice whose default is the most sensible one for every user. The default fits every case:
  - one monitor: all three choices act the same;
  - a migrated `PerDisplay` + `ScreenDevice` setup fills one monitor, so only that monitor cycles, exactly as in C#;
  - a user who put different themes on different monitors keeps the variety.

  Rules:
  - All monitors switch on one timer. In Random, two monitors get the same theme only when there is no other choice.
  - The exclusion list is shared.
  - The tray "Change Wallpaper" follows the setting.
  - In Span and Duplicate there is only one theme, so the row is disabled with the reason in a tooltip.
  - It is a new key in `Setting/Sucrose.json`; record it as "New" in `docs/FEATURES.md`.
  - — **Reversibility:** costly — a new versioned settings key; removing it later needs a migration step. **Confirmed by the maintainer on 2026-12-03.**
- **D-21:** **The cycling timer stops while a performance rule pauses or closes the wallpaper** and continues from where it was when the wallpaper resumes. It restarts from zero when the app restarts (`PassingTime` is not migrated, Phase 3 D-05).

### Localization (UI-06, D-015)
- **D-22:** **Rust-only strings are translated into the other 24 languages now.** Examples: the display map, the install dialog, the certificate switch, the new cycling setting.
  - Each translation is marked "machine translation, needs review", and the mark survives the POEditor export and import.
  - The maintainer reviews the Turkish strings in a checkpoint.
  - English is the fallback only for keys that are still missing.
- **D-23:** **Full RTL mirroring for Arabic and Hebrew**, as the legacy WPF `FlowDirection` did.
  - The layout is mirrored (navigation moves to the right, directional icons flip) and text runs right to left.
  - This includes the properties editor window and the installer window.
  - Anything GPUI cannot do is found by research and recorded in `docs/FEATURES.md` and `docs/GPUI.md`.
- **D-24:** **`cargo xtask localize` stays re-runnable until M7.**
  - It refreshes the legacy keys (`legacy.*.yml`) from the C# XAML dictionaries and never touches the Rust-only keys (`sucrose.*.yml`).
  - After M7 removes the C# code, the YAML files are the only source.

### Theme authoring (THEM-01..05, LIB-05, LIB-07)
- **D-25:** **Guard against copying a whole parent folder** (Web and Application themes, THEM-01).
  - Before copying, the dialog shows the folder path, file count and size.
  - It refuses drive roots, the user profile root, Desktop, Documents, Downloads, Program Files and similar folders, and folders above a size limit (about 2 GB; research sets the exact limit). It then asks for a suitable subfolder.
- **D-26:** **When the user picks no preview, one is generated.**
  - Video: a short, small GIF made with the bundled engines (no external ffmpeg tool).
  - GIF: a downscaled copy.
  - Other types: the embedded default `Preview.gif`.
  - The thumbnail still comes from the Windows shell when the user picks none (THEM-01).
  - Library hover previews become meaningful; record it as an improvement.
- **D-27:** **Deleting a theme moves its folder to the recycle bin.**
  - The confirmation stays (`DeleteConfirm`), and a selected, running theme still cannot be deleted.
  - The theme's `Properties` copies are deleted, as for corrupt themes (Phase 3 D-09).
  - Record it in `docs/FEATURES.md`.

### Backup, reset and clearing (SVC-08)
- **D-28:** **A backup is one `.zip`** holding `Setting/Sucrose.json` and the `Properties` folder; no web data, no library.
  - Restore accepts this zip, and also a C# backup folder (`*.json`).
  - A C# backup is converted with the existing `crates/sucrose-config` migration.
- **D-29:** **Reset Settings rewrites `Sucrose.json` with the legacy defaults (D-024)** and marks the migration as done, so the C# settings never come back. Re-importing on demand was declined in Phase 3. The previous file is kept as `.bak`.
- **D-30:** **Clear Library moves the themes to the recycle bin** after a confirmation, consistent with D-27.

### Crash reports and telemetry (SVC-05, SVC-06)
- **D-31:** **The crash dialog is shown only for user-facing processes.**
  - The Portal and the properties editor show the dialog.
  - A service crash shows a notice at the next start.
  - Renderer crashes restart silently within the existing budget (3 per 60 s per monitor, `apps/sucrose/src/supervisor.rs`); a notice appears only when the budget is used up.
  - With `ExceptionData` off nothing is written or sent (SVC-05, D-017).
- **D-32:** **Analytic telemetry keeps its payload structure and hashed identity (MD5-GUID)**, so the server statistics continue.
  - The raw user name, Windows SID (`UserIdentifier`), device serial (`UserIdentifying`) and `LibraryLocation` path are sent empty.
  - A new `docs/DECISIONS.md` entry narrows D-018, and `docs/FEATURES.md` records it.
  - Online, Update, Download and Search posts keep their legacy payloads and cadence; the opt-outs stay (D-024).
  - **Server constraint (research answer, confirmed by the maintainer on 2026-12-03; amends "sent empty" above):** the live v8 Analytic and Exception endpoints answer HTTP 422 to an empty `UserName`, `UserIdentifier`, `UserIdentifying` or `LibraryLocation`. These four are sent as a fixed non-empty placeholder (`-`), never the raw value; the MD5-GUID identity stays. The D-018 narrowing entry records it, and the server validation is fixed when the API is rewritten (D-022). Every write also carries the legacy User-Agent format the server checks (`Sucrose/<version> (Windows NT <version>; Wallpaper Engine) SucroseWebKit`).
  - **Search post (maintainer, 2026-12-03):** it keeps the raw search text, as legacy (the server needs it non-empty); `TelemetryData` off means nothing is sent, and the privacy text says so.
  - **Amended on 2026-12-09 (issue #213):** nothing is sent before the consent answer (D-42), the identity is a random per-installation ID instead of the MD5-GUID (D-43), and a Library search sends nothing (D-44).

### Tray and Discord with several monitors (TRAY-02, SVC-02)
- **D-33:** **Tray Close and Reload Wallpaper apply to every monitor.**
  - Customize opens directly when one theme runs; otherwise a submenu picks the monitor, like Customize on the Display Preferences map.
  - Change Wallpaper follows D-20.
- **D-34:** **Discord Rich Presence stays as in the legacy app** ("Wallpaper Engine", random statements and images, Browse/Download buttons) and adds Discord Canary detection.
  - It never shows the theme name, which would be public. Phase 4 already scrubbed theme titles from the docs.
  - Correct the wording of ROADMAP success criterion 4 ("Discord Rich Presence shows the wallpaper") to match. Done on 2026-12-03: it now reads "Discord Rich Presence shows Sucrose".

### Startup modes (TRAY-04)
- **D-35:** **The Scheduler task is `\Sucrose\Sucrose.Service`**: the D-034 name, in the `\Sucrose\` folder, separate from the C# `\Sucrose\Autorun for Sucrose`. While C# is still installed, turning Scheduler on in the Rust Portal never overwrites the C# task. — **Reversibility:** one-way — the uninstaller and updater of every later version must find this name. **Confirmed by the maintainer on 2026-12-03.**
- **D-36:** **Priority mode keeps the legacy mechanism.**
  - The executable path is appended to `HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit` through UAC, as Skylark `WindowsStartupPriority` did.
  - The maintainer chose this after being told the risks, which go into the threat model as accepted risks:
    - it is machine-wide: every user's logon runs the first user's executable from a folder that user can write, which opens a path between users;
    - a broken `Userinit` value blocks every logon;
    - the legacy removal can miss the value (the `.exe` extension mismatch in `SetStartupRegistry`).
  - Hardening that keeps the behavior: a read-modify-write that always preserves the `userinit.exe` part, a backup of the previous value, a read-back check after writing, exact-match removal, and removal in the migration (D-05) and the uninstaller (D-10).
  - — **Reversibility:** costly — the migration and the uninstaller must clean the value.

### Store (STOR-01..05, FMT-05)
- **D-37:** **Offline detection talks to Soferity directly.**
  - Network unreachable or the Soferity host does not resolve → Broken.
  - An HTTP or parse error → Unknown.
  - The legacy DNS probe of 8 third-party hosts (Bing, Baidu, Google, …) is not carried over.
- **D-38:** **When `StoreStart` auto-starts an installed theme, it goes where Use would put it**: the target monitor (Phase 4 D-02). In Span or Duplicate it is applied as the one theme.
- **D-39:** **`SucroseStore.json` is written with content instead of empty**: store category, store key, installed version, install date.
  - The C# app only checks that the file exists (`ThemeShare` publish block), so this stays compatible.
  - Reading an empty legacy marker stays valid.
  - The store-theme update feature that uses this data is deferred (see Deferred Ideas).
  - — **Reversibility:** costly — a later version's update feature reads this format.

### Research answers (confirmed by the maintainer on 2026-12-03)
- **D-40:** **TLS validation scope (SEC-01).** "Every connection" means every connection Sucrose's own code makes: store, telemetry, report and upload, update, installs and downloads, all through the one shared HTTP client. The Phase 4 `AllowInvalidCertificates` switch for web wallpaper pages (engine level, D-021, D-037) is a different thing and stays. Both statements go into `docs/FEATURES.md`; ROADMAP success criterion 5 now reads "every connection Sucrose makes validates TLS".
- **D-41:** **Chinese (UI-06).** The legacy `ZH` locale is Simplified Chinese; `zh-TW` and `zh-HK` users get Simplified Chinese. Record it in `docs/FEATURES.md`.

### Privacy, issue #213 (SVC-05, SVC-06) — confirmed by the maintainer on 2026-12-09
The maintainer promised on GitHub (issue #213, 2026-12-02) to address the privacy points of that report in the Rust version. These decisions supersede parts of D-024 (defaults on, sending at start) and of D-32 (identity, Search post); the D-018 payload structure otherwise stays. A new `docs/DECISIONS.md` entry (next free number at execution time) records them and supersedes the affected parts of D-018 and D-024; `docs/FEATURES.md` records the behavior changes.
- **D-42:** **Nothing is sent or written before the user has answered a consent question.** On the first Portal start a short window asks about Automatic Error Reporting (`ExceptionData`) and Share Usage Statistics (`TelemetryData`); both switches start off. Until an answer is stored, the service sends no telemetry (Online, Analytic, Download, Search posts) and writes and sends no crash report, whatever `TelemetryData` and `ExceptionData` say. Users who migrate from C# are asked once too: the C# "on" was a default, not a choice. The Round E installer shows the same choice and the privacy policy (a SignPath Foundation condition); an answer given there is stored and the Portal does not ask again. Explicit user actions (store Report, theme Upload and Publish) are not telemetry and are not gated by the answer. How a user who never opens the Portal is reached (for example a tray notice), and whether a migrated C# setting with both switches already off counts as answered, are the planner's discretion; both go into the planner's confirm list.
  - — **Reversibility:** costly — a new versioned settings key (the answer); removing it later needs a migration step. **Confirmed by the maintainer on 2026-12-09.**
- **D-43:** **The identity is a random per-installation ID** (replaces the MD5-GUID of D-32 and Round B planner confirmation 3). It is created on first start, stored in the settings, shown on the Other page with Copy and Reset (so a deletion request can name it), and used by every Soferity call that carried the GUID (Online, Analytic, Exception, Download, Search, Report, Upload). Consequences the maintainer accepted: every user who moves from C# appears once as a new user in the server statistics; while C# and Rust both send from one PC during the switch, that PC counts twice; the upload limit (3 per identity per day) follows the new ID. The four placeholder fields of D-32 (`-`) stay. Whether `md-5` stays a direct dependency depends on whether anything else still needs it (the planner checks).
  - — **Reversibility:** costly — once released, going back to a derived ID resets the statistics again. **Confirmed by the maintainer on 2026-12-09.**
- **D-44:** **Only the store search is sent.** A Library page search is local and sends no Search post (this reverses Round B planner confirmation 5 for the Library page). A store search keeps the raw query text (the server needs it non-empty, D-32) when `TelemetryData` is on and the consent is answered, and the privacy text says so.
- **D-45:** **The privacy text.** Round D writes the in-app texts (the consent window and the Other page Data rows: what is sent, the random ID, the search text, that nothing is sent before the answer) and updates `.github/PRIVACY_POLICY.md` for the Rust app: the fields sent, the identity, the search text, the consent window, how to see and reset the ID. The C# app stays in use until the Rust release, so the policy stays true for both (for example a section for the Rust app). The retention period and the deletion procedure are left as marked placeholders that the maintainer fills in at the Round D checkpoint (only the maintainer knows the server side).

### Claude's Discretion
- HTTP: one shared client for store, telemetry, report/upload, update and installs: the workspace `ureq` 3.5, already used by `apps/sucrose/src/install.rs` and xtask. It has TLS validation, SSL2/SSL3 off (SEC-01), timeouts and size caps. Crate layout per `docs/ARCHITECTURE.md` (`sucrose-store`, `sucrose-update`, `apps/sucrose-setup`).
- The lock screen `cdylib` crate name and COM plumbing; the official API used by the D-16 fallback.
- DESK-08, DESK-09 (OS wallpaper from the thumbnail, per monitor where the OS allows, OS slideshow off), DESK-11 (keep awake without UAC where possible): legacy behavior.
- Settings page layout in the legacy order (`portal.md` §4), including a new System page with the SVC-07/SVC-08 actions.
- Discord: how Discord processes are detected (process events or the legacy 5 s poll), as an optional module that exists only while `DiscordConnect` is on (D-008).
- Store preview GIF memory bound (reuse the UI-07 bounded cache), cache TTL per `StoreDuration`, the per-card cache layout (FMT-05).
- Telemetry cadence as legacy (Online every 120–150 s, Analytic until the first success, Update/Download/Search posts).
- Import of a theme that already exists, the import result list and the `CompatibilityType` texts.
- The form of the Windows Sandbox configuration and script, generated by `cargo xtask`.
- The tooling that keeps the D-22 review marks through POEditor.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Planning and scope
- `.planning/ROADMAP.md` → Phase 5 — goal, success criteria 1–5, notes (D-026 lock screen decision first, v8 endpoints per D-022, Ed25519 per D-019, signtool env vars per D-025, defaults per D-024)
- `.planning/REQUIREMENTS.md` — STOR-01..05, THEM-01..05, LIB-05, LIB-07, SVC-01..08, DESK-08..11, UI-04, UI-06, TRAY-02, TRAY-04, FMT-04, FMT-05, SEC-01
- `.planning/phases/03-m2-service-ipc-and-portal-connected/03-CONTEXT.md` — D-01 settings path, D-08 startup entry names, D-10 Showcase, D-16 settings pages pattern, D-18 card menu, D-20 i18n keys; deferred items now in this phase
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-CONTEXT.md` — D-01/D-02/D-08 monitors and the target monitor, D-15 verified download, D-20 `Properties`, D-31 planning rounds, D-35 web data outside `Cache`

### Decisions
- `docs/DECISIONS.md` — D-002, D-007, D-008, D-011, D-014, D-015 (rust-i18n), D-017 (secure by default), D-018 (telemetry; narrowed by D-32 here), D-019 (installer/updater), D-020 (Soferity only), D-022 (v8 until the API rewrite), D-024 (defaults), D-025 (code signing; superseded in part by D-14 here), D-026 (lock screen), D-027 (architectures), D-028, D-029 (version scheme), D-034 (start entry name)

### Legacy behavior
- `docs/legacy/portal.md` — §2 library card and drag and drop, §3 store page, §4 every settings key (UI-04), §5 ThemeCreate/Edit/Delete/Review/Import/Share/Report, WallpaperCycling, DisplayPreferences, §6 localization
- `docs/legacy/services.md` — §2 Commandog (Startup, StartupP, Scheduler, Temp, Reset, Import/Export), §3 Launcher tray menu and Discord, §4 Watchdog, §5 Reportdog, §7 Undo, §8 Update, §9 Bundle, §10 Localizer
- `docs/legacy/formats.md` — §1.3 settings keys (Cycling, Hook, Update, Library), §3 theme formats and archive validation (FMT-04), §4 store protocol, caching, install flow, other Soferity endpoints (FMT-05)
- `docs/legacy/lock-screen.md` — the whole file; §7 failure modes and security, §8 porting notes
- `docs/FEATURES.md` — Store, Themes, Portal UI, Tray and app lifecycle, Services and integration, Legacy problems not to carry over

### Outside the repository (maintainer's machine; never copy secrets from them)
- `../Private/Others/Lock Screen/lock-screen-live-wallpaper/` — Windhawk mod `lock-screen-live-wallpaper.wh.cpp` and `README.md` (D-19)
- `../Private/Web/` — Soferity API source; `Sucrose/Controllers/Version8/` holds the v8 Kernel (Release, Pattern, File, Download), Optional (Report, Upload, Feedback), Telemetry and Exception controllers (STOR-01, SVC-03, SVC-06)
- `../../../Skylark/Lib/Skylark/` — Skylark library source; `src/Skylark.Wing/Helper/WindowsStartupPriority.cs` is the Priority mechanism (D-36); other `Skylark.Wing` helpers back legacy startup, shortcuts and `Versionly.Compare`
- `../Certificate/` — the current self-signed certificate (public part `sucrosecert.pem`) and the openssl/osslsigncode/signtool command notes (D-14). Contains private keys: read only the public certificate and command lines, never commit anything from it.
- These directories are listed in `.claude/settings.local.json` `additionalDirectories`.

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/sucrose-platform/src/os_windows/trust.rs` (WinVerifyTrust) and `apps/sucrose/src/install.rs` (HTTPS-only download with timeouts, size cap, private `Cache/Install/<unique>` folder, Authenticode check before running): the pattern for the updater, the installer's own checks and store downloads.
- `apps/sucrose-portal/src/dialogs/install.rs`: a dialog with download, check and install states (Stop, Try Again); a model for the updater UI, publish and import progress.
- `crates/sucrose-platform/src/autostart.rs`, `os_windows/autostart.rs` and `apps/sucrose/src/startup.rs`: the Normal mode writes the `Sucrose.Service` Run value; Priority and Scheduler are placeholders that "wait for Phase 5 (TRAY-04)".
- `crates/sucrose-platform/src/trash.rs` and `apps/sucrose/src/library_ops.rs`: moves to the recycle bin (D-27, D-30); the library operations worker.
- `apps/sucrose-portal/src/i18n.rs`, `apps/sucrose-portal/locales/legacy.en.yml` and `sucrose.en.yml`, `xtask/src/localize.rs`: rust-i18n with legacy key names; the XAML conversion already exists for English.
- `apps/sucrose-portal/src/settings/` (`general`, `personal`, `performance`, `wallpaper`, `other`, `arguments`, `row`): the settings pages to complete (UI-04); there is no System page yet.
- `crates/sucrose-platform/src/os_windows/tray.rs` and `apps/sucrose/src/service.rs`: the tray with Open and the exit item; the grey paused icon and the `Paused:`/`Closed:` tooltip already exist (Phase 4 governor).
- `apps/sucrose-portal/src/library/card.rs`: theme cards (Use, Customize on hover); LIB-05 adds the context menu.
- `apps/sucrose/src/placement.rs`: which monitor gets which theme (`plan_targets`, the target monitor); used by cycling (D-20) and `StoreStart` (D-38).
- `apps/sucrose/src/modules.rs`: the single start gate for optional modules (D-008); cycling, Discord, telemetry upload and update checks join it.
- `apps/sucrose/src/governor.rs`: rule state, which stops the cycling timer (D-21).
- `apps/sucrose/src/supervisor.rs`: `RestartBudget` (3 crashes per 60 s per monitor) for D-31.
- `crates/sucrose-config` (`migrate.rs`, `legacy.rs`, `store.rs`): the legacy migration, reused for restoring a C# backup (D-28) and marking migration done on reset (D-29); the atomic store with `.bak`.
- `crates/sucrose-core`: theme parsing, the library scan, `version::app_version()` (D-029) for THEM and FMT-04.
- `crates/sucrose-engine-mf` and `crates/sucrose-engine-gif`: Media Foundation and GIF decoding for preview generation (D-26) and possibly the lock screen spike.

### Established Patterns
- Service as the only settings writer (D-032); the Portal sends `SettingChange`. New keys (D-20, update and lock screen settings) go through the versioned `Setting/Sucrose.json`.
- Append-only IPC with `PROTOCOL_VERSION` / `PORTAL_PROTOCOL_VERSION` bumps for new messages (cycling state, update progress, store install, crash notices).
- Every user-visible string through rust-i18n with legacy key names (Phase 3 D-20).
- Verified downloads: HTTPS only, size caps, a signature check before anything runs (Phase 4 D-15).
- Optional modules do not exist while their setting is off (D-008); measure RAM/CPU in release builds and record notable numbers in `docs/MEASUREMENTS.md`.
- Scratch `SUCROSE_DATA_DIR` for app runs; the maintainer's real data is read-only.

### Integration Points
- Portal header actions: Create Wallpaper and Wallpaper Cycling (deferred from Phase 3) join Display Preferences.
- The card context menu calls the existing Use and Customize actions (Phase 4 D-19).
- The installer writes `%LocalAppData%\Sucrose` and reads `Setting/Sucrose.json`; the updater is started by the service (`Auto`, `AutoType`) and from the tray and Portal.
- The lock screen adds an elevated helper path; the uninstaller and updater gain matching steps.

</code_context>

<specifics>
## Specific Ideas

- Cycling (D-20), in the maintainer's words: the user can choose, but the default must be the one that makes the most sense for every user.
- The maintainer's machine: C# 26.11.22.0 at `%LocalAppData%\Sucrose` with the `HKCU\…\Uninstall\Sucrose` entry; startup mode 3 with the task `\Sucrose\Autorun for Sucrose` and no Run value; Windows 11 Education with Windows Sandbox available.
- The maintainer raised the certificate expiry (January 2027) and has no experience with macOS or Linux signing; the macOS and Linux notes are under Deferred Ideas.

</specifics>

<deferred>
## Deferred Ideas

- **Store-theme updates in the library** (maintainer idea, 2026-12-03, deferred by the maintainer; not in Phase 5). The details already discussed:
  - `SucroseStore.json` carries the store identity (D-39 writes it now).
  - The library card shows an update badge and an Update action: the user applies it; the update downloads to a temporary folder, is verified, replaces the theme, restarts it when running and keeps the user's `Properties` customizations (new defaults for changed keys).
  - Legacy store themes with an empty marker are matched by an exact SucroseInfo title + author + source against the store cache; unmatched ones show no updates.
- **macOS and Linux signing:** Apple Developer ID and notarization (Phase 6, D-025); Linux package or repository GPG signing with the package formats (Phase 7). The Ed25519 update signature (D-11) already covers all three OSes.
- Considered and not chosen, kept for the record: a cycling interval per monitor and cycling on/off per monitor; the legacy Bundle's 60+ languages and background images; showing the theme name on Discord; going through Windhawk for the lock screen; re-importing C# settings on reset.

</deferred>

---

*Phase: 05-m4-product-features*
*Context gathered: 2026-12-03*

# Phase 5: M4 — Product features - Research

**Researched:** 2026-12-03
**Domain:** Rust desktop product features on Windows: i18n with RTL in GPUI, native tray, startup modes, one hardened HTTP client, Soferity v8 store/telemetry/update protocol, theme authoring, own installer/updater/uninstaller with C# migration, and a LogonUI lock-screen spike
**Confidence:** MEDIUM overall (HIGH for the protocol, legacy-behavior and in-repo findings read from source this session; MEDIUM for GPUI RTL and Windows API behavior that only a real run can confirm; LOW for the LogonUI XAML hook on the maintainer's Windows build until the Round A spike runs)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

### Planning rounds and process
- **D-01:** **Phase 5 is planned in six rounds, each planned only after the previous one has executed** (the Phase 4 D-31 pattern; later rounds cite real symbols, source grounding is on). Plan numbers and threat IDs continue across rounds.
  - **Round A — foundation:** UI-06 (25 languages, RTL, live switch), UI-04 (settings pages), TRAY-02, TRAY-04, DESK-08, DESK-09, DESK-11, SEC-01 (one shared HTTP client with TLS validation), plus the DESK-10 lock screen spike (D-16).
  - **Round B — store:** STOR-01..05, FMT-05.
  - **Round C — themes:** THEM-01..05, FMT-04, LIB-05, LIB-07.
  - **Round D — services:** SVC-01, SVC-02, SVC-05, SVC-06, SVC-07, SVC-08.
  - **Round E — packaging:** SVC-03, SVC-04 (installer, updater, uninstaller, C# migration).
  - **Round F — lock screen:** DESK-10, built on the Round A spike outcome.
  - UI-04 and TRAY-02 cover keys and menu items whose features arrive in later rounds. Round A builds the pages and the menu with what exists; each later round adds its own keys and items in their legacy places (Phase 3 D-16 pattern). A requirement completed across rounds follows the Phase 4 convention ("partial in Round X, completes in Round Y"; `requirements-completed` marks completion).
- **D-02:** **Each round ends with a short maintainer checkpoint**: at most about 30 minutes, the step-to-requirement table shown up front, only steps that mark a requirement, one sample per engine. RAM/CPU measurements run unattended (release build).
- **D-03:** **The real Soferity server:** reads (store index, `Pattern`, files, `Kernel/Release`) go to the real v8 endpoints. Writes (telemetry, exception, report, upload/publish) go to a local fake server in automated tests. The fake server URL is injected from test code, not through an app flag or setting. A real write happens only in a maintainer checkpoint, with the maintainer's approval.

### Installer, C# migration and uninstaller (SVC-04)
- **D-04:** **Per-user install into `%LocalAppData%\Sucrose`, replacing the C# install.**
  - The installer removes the C# program folders (`Sucrose.Backgroundog` … `Sucrose.Watchdog`, including `Sucrose.Runtime` and `Sucrose.Undo`).
  - It takes over the Desktop and Start Menu shortcuts `Sucrose Wallpaper Engine.lnk` and the `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose` entry.
  - `%AppData%\Sucrose` (settings, library, cache, Showcase, `Properties`, `Web`) stays in place; the existing migration applies (Phase 3 D-01, Phase 4 D-20/D-35).
  - The app itself needs no UAC. Going back to C# means re-running the C# installer.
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
- **D-17:** **Hardening against the legacy problems** (`lock-screen.md` §7–8).
  - The DLL is installed into an admin-only folder (for example under Program Files) and its signature is verified before registration. The legacy DLL was registered from `%LocalAppData%`.
  - Registration and unregistration go through an explicit UAC step. Turning the feature off unregisters the provider (D-008); the legacy version left it registered and inert.
  - The uninstaller and the updater have matching elevated steps.
  - There are no long waits in `DllMain`, and the native side does no SYSTEM writes into user-writable folders.
- **D-18:** **SYSTEM-side code reads only a protected copy of the medium.**
  - The medium is copied through UAC into an admin-only folder; the SYSTEM code never opens a path from the user's library. Sync with Desktop updates the same copy.
  - Research finds the route with the fewest UAC prompts. If every change needs one, Sync with Desktop runs only on an explicit user action; record that in `docs/FEATURES.md`.
- **D-19:** **The Windhawk mod `lock-screen-live-wallpaper` (v1.1.0, GPL-3.0) is the reference and a code source for the spike.**
  - Use it for the XAML hook, the LogonUI/LockApp split, the fail-safe, the crash guard, hardware decoding with software fallback and the first-frame cache.
  - Code may be ported with attribution once research confirms license compatibility with Sucrose's `GPL-3.0-only`.
  - Sucrose loads its own DLL through its credential provider; there is no dependency on Windhawk.
  - Keep the legacy user-visible parts: the "Lock Screen" card action for Video/GIF with "(Selected)", Enable, Fit (Cover/Fill/Fit/Center), Mute, Sync with Desktop.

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

### Tray and Discord with several monitors (TRAY-02, SVC-02)
- **D-33:** **Tray Close and Reload Wallpaper apply to every monitor.**
  - Customize opens directly when one theme runs; otherwise a submenu picks the monitor, like Customize on the Display Preferences map.
  - Change Wallpaper follows D-20.
- **D-34:** **Discord Rich Presence stays as in the legacy app** ("Wallpaper Engine", random statements and images, Browse/Download buttons) and adds Discord Canary detection.
  - It never shows the theme name, which would be public. Phase 4 already scrubbed theme titles from the docs.
  - Correct the wording of ROADMAP success criterion 4 ("Discord Rich Presence shows the wallpaper") to match.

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

### Deferred Ideas (OUT OF SCOPE)

- **Store-theme updates in the library** (maintainer idea, 2026-12-03, deferred by the maintainer; not in Phase 5). The details already discussed:
  - `SucroseStore.json` carries the store identity (D-39 writes it now).
  - The library card shows an update badge and an Update action: the user applies it; the update downloads to a temporary folder, is verified, replaces the theme, restarts it when running and keeps the user's `Properties` customizations (new defaults for changed keys).
  - Legacy store themes with an empty marker are matched by an exact SucroseInfo title + author + source against the store cache; unmatched ones show no updates.
- **macOS and Linux signing:** Apple Developer ID and notarization (Phase 6, D-025); Linux package or repository GPG signing with the package formats (Phase 7). The Ed25519 update signature (D-11) already covers all three OSes.
- Considered and not chosen, kept for the record: a cycling interval per monitor and cycling on/off per monitor; the legacy Bundle's 60+ languages and background images; showing the theme name on Discord; going through Windhawk for the lock screen; re-importing C# settings on reset.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| UI-06 | 25 languages, converted by xtask, RTL for Arabic and Hebrew, live switch | §T1: `LayoutDirection` global in gpui-base 0.10.0 already mirrors input, popups, tabs, sliders; DirectWrite shapes bidi; known gaps (base direction, caret) and the mitigation; locale file split per consumer; rust-i18n live switch |
| UI-04 | Settings pages cover every key of `portal.md` §4 | §T2: per-page gap list (what exists vs what Round A can add vs which round owns the rest); new System page |
| TRAY-02 | Full tray menu with grayscale icon while paused | §T3: only Open and Exit exist today; `tray-icon` 0.26.1 / `muda` 0.21.2 capabilities, RTL gap, item-by-item availability per round |
| TRAY-04 | Priority and scheduled-task startup | §T4: Userinit read-modify-write algorithm, Task Scheduler COM route, `StartupOs` seam, uninstall/migration cleanup |
| DESK-08 | Hide desktop icons | §T5: DefView `WM_COMMAND 0x7402` toggle, state read, restore on exit |
| DESK-09 | OS wallpaper from thumbnail, slideshow off | §T5: `IDesktopWallpaper` per monitor, WebP thumbnail pitfall, restore of the previous wallpaper |
| DESK-11 | Keep awake, no UAC where possible | §T5: `SetThreadExecutionState` on a dedicated thread; legacy powercfg override explained and what to do about it |
| SEC-01 | TLS validation on every connection, SSL2/SSL3 off | §T6: one shared `ureq` agent, `RootCerts::PlatformVerifier`, rustls speaks TLS 1.2/1.3 only, required User-Agent shape |
| DESK-10 | Lock and sign-in screen live wallpaper | §T7 (spike design, safety, bindings gap, fallback API) and the D-18/D-19 answers |
| STOR-01..05, FMT-05 | Store: protocol, cache, browse/search/page, install, report | §T8 |
| THEM-01..05, FMT-04, LIB-05, LIB-07 | Theme authoring, archives, import/export/publish, card menu, drop | §T9 |
| SVC-01, SVC-02, SVC-05..08 | Cycling, Discord, crash/telemetry, logs, backup/reset/clear | §T10 |
| SVC-03, SVC-04 | Updater, installer, uninstaller, C# migration, signing | §T11 and the D-06/D-14 answers |
</phase_requirements>

## Summary

Phase 5 is large but most of it is protocol and glue on top of seams Phases 3 and 4 already built (`StartupOs`, `SettingsHost`, `modules.rs`, the Portal `ServiceLink`, `install.rs`, `trust.rs`, `trash.rs`). Three things dominate the risk. First, the **live Soferity v8 server enforces what the legacy client always sent**: a User-Agent that must match a fixed regex and non-empty identity fields in the Analytic and Exception posts. D-32 (empty user name, SID, serial, library path) would make the server answer 422, so it needs a maintainer decision (see Open Questions for the Maintainer). Second, **the lock screen cannot be written the way the Windows bindings are set up today**: `windows` 0.62.2 has no `Windows.UI.Xaml` namespace, so the XAML hook needs generated bindings from the OS metadata `C:\Windows\System32\WinMetadata\Windows.UI.Xaml.winmd` (present on this machine) or hand-written COM; and the maintainer's Windows is build 10.0.26300, newer than any build the Windhawk mod documents, so the spike must be run where a broken LogonUI cannot lock the maintainer out. Third, **trusted code signing is not a purchase decision but an eligibility one**: Azure Artifact Signing is not offered to individuals or organizations in Turkey, Certum's open-source certificate lives on a card, and SignPath Foundation is the only option that fits a GPL-3.0 project signed from GitHub Actions; it makes the publisher name "SignPath Foundation", which the D-11 Authenticode check must expect.

The i18n work is mostly tooling: 25 languages × about 990 legacy keys exist only as XAML today, `cargo xtask localize` converts English only, and the service (the always-running process) has no i18n at all. Recommendation: generate per-consumer locale sets (Portal, service tray, setup) so the service never embeds the Portal's 25 × ~1000 strings. GPUI side, gpui-base/gpui-component 0.10.0 already ship a global `LayoutDirection` and logical-edge helpers; DirectWrite does the bidi shaping; the real gaps are the paragraph base direction (always left-to-right) and the native tray menu (muda passes no right-to-left flag).

The C# updater rules were read from source (see D-06 answer). The two traps that matter: the release tag must have four numeric components and no digits in a suffix (`Versionly.Clear` keeps every digit and dot), and the detached signature asset must not have a name that *contains* the installer asset name, because the C# updater matches assets with `string.Contains`.

**Primary recommendation:** Plan Round A as nine small plans (A-01..A-09 below) in this order: language model and locale pipeline, the live switch, the RTL pass, `sucrose-http` (shared agent), the tray rebuild, startup modes, the Wallpaper-page features (DESK-08/09/11), the remaining settings rows, and the lock-screen spike last and in isolation (its own throwaway crate and its own checkpoint) so a failed spike costs nothing else.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Language list, direction, live switch state | Portal (GPUI) | Service (tray text) | The Portal renders; the service owns the tray and must rebuild its labels from the stored `General.Culture` without the Portal (UI-SPEC) |
| Locale string sets | Build-time (xtask) | Each binary embeds only its subset | Keeps service RAM low (D-008) |
| Settings writes (language, startup, cycling, Discord, update) | Service (`SettingsHost`) | Portal sends `SettingChange` | D-032, existing pattern |
| Startup entries (Run value, Scheduler task, Userinit) | Service via `sucrose-platform` | Elevated helper (Userinit only) | Service already owns `StartupOs`; HKLM write needs UAC |
| Desktop icons, OS wallpaper, keep-awake | Service (`sucrose-platform`) | — | Explorer and power state are per-user OS state, owned by the process that lives all day |
| HTTP (store, telemetry, report, upload, update, installer downloads) | `sucrose-http` (new, shared agent) | callers in service, Portal, setup | One TLS policy, one User-Agent (SEC-01) |
| Store protocol and cache | `sucrose-store` (platform-neutral) | Service downloads/installs; Portal renders | Matches ARCHITECTURE; install writes the library, so the service does it |
| Theme create/edit/import/export | Service (`library_ops.rs` worker) | Portal dialogs | The service is the only library writer today |
| Archive validation (FMT-04) | `sucrose-core` (pure) | — | Same code for import, publish check and tests |
| Cycling timer | Service | — | Must pause with the governor (D-21) |
| Discord presence | Service module | — | Optional module, absent while `DiscordConnect` is off |
| Telemetry/crash upload | Service module | Portal/editor show the crash dialog | D-31 |
| Update check/download/verify | `sucrose-update` (platform-neutral) | Portal hosts the window; setup runs the swap | D-011, D-019 |
| Install/uninstall/migrate | `apps/sucrose-setup` | elevated steps for HKLM | Runs without the service |
| Lock screen frames in LogonUI | Native cdylib in LogonUI (SYSTEM) | Elevated helper registers it | D-15, D-17 |

## Project Constraints (from CLAUDE.md)

- Parity: nothing from the C# app dropped or changed silently; every behavior change goes into `docs/FEATURES.md`.
- Compatibility (D-007): themes and the web JS API stay compatible; fixtures prove it.
- No web runtime in the core (D-004): UI is GPUI via `gpui-kit` (exact pin `=0.10.0`).
- Cross-platform from day one (D-002): OS code only in `sucrose-platform` and engine crates; what an OS cannot do is a capability, never faked. Every new Windows-only feature adds a `Capabilities` field.
- `unsafe` only in `sucrose-platform`, `sucrose-sysinfo` and engine/FFI crates, each block with a `// SAFETY:` comment (D-011, D-039). The lock-screen cdylib is an FFI crate.
- Low resource use is a feature: optional modules must not start when disabled (D-008); release-build RAM/CPU for user-visible changes into `docs/MEASUREMENTS.md`.
- Automation goes into `xtask`, never shell or PowerShell scripts committed to the repo; no `/mnt/...` paths; no symlinks.
- Rust edition 2024, rustfmt and clippy `-D warnings` (`unwrap_used` warns, `print_stdout`/`print_stderr` warn outside xtask/tests); LF line endings everywhere (D-051).
- Environment: `cargo` in WSL is the Windows toolchain; JavaScript tooling is bun only; do not run GUI builds with focus, never synthesize input, set `SUCROSE_DATA_DIR` to a scratch folder (and `WSLENV`) when running apps, treat the maintainer's settings/library as read-only.
- Start edits through a GSD command; GSD workflows may commit planning files and per-plan commits; pushing is the maintainer's.
- Doc rule: decisions go into `docs/DECISIONS.md` (append-only, supersede instead of rewriting), parity rows into `docs/FEATURES.md`, GPUI lessons into `docs/GPUI.md`, in the same change as the code.


## Standard Stack

### Core (already in the workspace and reused) [VERIFIED: Cargo.toml:19-96]
| Library | Version | Purpose | Why standard here |
|---------|---------|---------|-------------------|
| `ureq` | 3.5.2 (`ureq = "3.5.2"`) | the one HTTP client (D discretion) | Already used by `apps/sucrose/src/install.rs` and xtask; default features are `rustls` + `gzip` with Mozilla roots |
| `rust-i18n` | 4.2.4 | i18n, live switch via `set_locale` | Locked by D-015; `i18n!("locales", fallback = "en")` already in `apps/sucrose-portal/src/main.rs:34` |
| `gpui-kit` | `=0.10.0` | UI; brings gpui-base/gpui-component 0.10.0 with `LayoutDirection` | Exact pin (D-004) |
| `tray-icon` | 0.26.1 (muda 0.21.2) | native tray and menu | Already behind `sucrose-platform`; `default-features = false` |
| `windows` | 0.62.2 | Win32/COM: Task Scheduler, IDesktopWallpaper, SHGetSetSettings, ICredentialProvider, LockScreen | Already the workspace's Windows binding |
| `sha2` | 0.11.1 | SHA-256 of packages and files | Already present |
| `sevenz-rust2` | 0.25.0 | read the `.7z` package form (installer side) | Already present (xtask) |
| `trash` | 5.4.0 | recycle bin (D-27, D-30) | `sucrose-platform/src/trash.rs` |
| `image` | 0.25 (jpeg, png, gif, webp, tiff) | thumbnails, downscaled GIF, preview GIF **encoding** | The `gif` feature includes the encoder; no ffmpeg (D-26) |
| `interprocess` | 2.4.9 | local IPC (not Discord) | Already present |
| `serde_json` | 1.0.154 (preserve_order) | store, info, telemetry JSON | Already present |

### New for this phase
| Library | Version | Purpose | Notes |
|---------|---------|---------|-------|
| `rustls-platform-verifier` | 0.7.1 (via the `ureq` feature `platform-verifier`) | validate server certificates against the Windows store | Feature exists in ureq 3.5.2: `platform-verifier = ["dep:rustls-platform-verifier"]` [VERIFIED: ureq-3.5.2/Cargo.toml:100]. Not in Cargo.lock today |
| `ring` | 0.17.14 (already in Cargo.lock via rustls) | Ed25519 verify in the updater; key generation and signing in xtask | `signature::ED25519`, `UnparsedPublicKey::verify`, `Ed25519KeyPair::generate_pkcs8/from_pkcs8/sign` [CITED: docs.rs/ring/0.17.14/ring/signature]. License "Apache-2.0 AND ISC", both in `deny.toml` allow list |
| `zip` | 9.9.0 (MIT) | theme import/export/backup/restore zip | **Not in Cargo.lock.** Use `default-features = false, features = ["deflate-flate2"]` (flate2 is already in the tree through ureq's gzip). Feature list read with `cargo info zip` |
| `discord-rich-presence` | 1.1.0 (MIT) | Rich Presence over Discord's local pipe | Supports `status_display_type`, buttons, assets [VERIFIED: discord-rich-presence-1.1.0/src/activity.rs:47,153,269]; Windows pipe is `\\?\pipe\discord-ipc-N` (`ipc_windows.rs:40`); depends on `uuid 0.8` (a second copy next to the locked 1.29.3). Hand-rolling the frame protocol over `interprocess` is the fallback if `cargo deny` or size objects |
| `embed-resource` | 3.0.12 (already in Cargo.lock) | VERSIONINFO + manifest for the setup exe and the lock-screen DLL | SignPath requires product name and version metadata in signed binaries (see Open Questions) |
| `windows-bindgen` | 0.101.0 on crates.io (match the `windows` 0.62 line when pinning) | **spike only:** generate `Windows.UI.Xaml` bindings from `C:\Windows\System32\WinMetadata\Windows.UI.Xaml.winmd` | Dev-time tool in a scratch crate or an xtask subcommand, never a runtime dependency |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `ring` Ed25519 | `ed25519-dalek` | Extra crate and a second crypto copy in a binary that already links ring; dalek is fine in xtask if ring's PKCS#8 key format is unwanted |
| `rustls-platform-verifier` | `RootCerts::WebPki` (the default) | Mozilla roots ignore antivirus and company root certificates: behind Kaspersky-style HTTPS scanning every Soferity call fails with an unknown issuer, while the legacy app (which accepted any certificate) worked |
| `discord-rich-presence` | hand-rolled IPC | ~150 lines; avoids `uuid 0.8`; loses the maintained activity model |
| `tiny_http` fake server | std `TcpListener` | The fake server speaks plain HTTP to a test-only constructor of the client (D-03); no TLS and no dependency needed |
| `winresource` | `embed-resource` | embed-resource is already locked |

**Installation (maintainer's rule: Windows cargo wrapper; run from the repository root):**
```bash
cargo add ureq --features platform-verifier   # then keep the workspace entry: ureq = { version = "3.5.2", features = ["platform-verifier"] }
cargo add zip --no-default-features --features deflate-flate2 -p sucrose-core
cargo add discord-rich-presence -p sucrose
```
(Prefer editing `[workspace.dependencies]` by hand with a comment per entry, the way the file already does; the commands show the feature sets.)

**Version verification:** `cargo info` this session: zip 9.9.0 (MIT), ring 0.17.14 (Apache-2.0 AND ISC), discord-rich-presence 1.1.0 (MIT), windows-bindgen 0.101.0 (MIT OR Apache-2.0), rustls-platform-verifier 0.7.1 (MIT OR Apache-2.0). The registry also holds `rustls-platform-verifier-0.7.1` already (extracted for another dependency in the local cargo cache) [VERIFIED: registry listing].

## Package Legitimacy Audit

`gsd-tools query package-legitimacy check --ecosystem crates` was run this session for the candidates.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| rustls-platform-verifier | crates.io | since 2024-01 | ~10.1M/wk | github.com/rustls/rustls-platform-verifier | OK | Approved (feature name confirmed by ureq's own manifest) |
| ring | crates.io | since 2016 | ~20.2M/wk | github.com/briansmith/ring | OK | Approved (already locked) |
| zip | crates.io | since 2014 | ~9.1M/wk | github.com/zip-rs/zip2 | OK | Approved; name from training knowledge, so the planner gates the first add with a `cargo deny` run |
| discord-rich-presence | crates.io | since 2021 | ~25k/wk | github.com/vionya/discord-rich-presence | OK | Approved with a `cargo deny` + size check gate; hand-rolled fallback documented |
| windows-bindgen | crates.io | since 2021 | ~70k/wk | github.com/microsoft/windows-rs | OK | Approved for the spike only |
| embed-resource | crates.io | — | — | — | not re-checked | Already in Cargo.lock 3.0.12 |
| ed25519-dalek, tiny_http, winresource | crates.io | — | — | — | OK | Not recommended (see Alternatives) |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none
No package has a `postinstall` (crates.io has none; `signals.postinstall` was null for all).
*Package names for `zip` and `discord-rich-presence` came from training knowledge and were confirmed only by the registry and the legitimacy seam, so they are tagged [ASSUMED] in the Assumptions Log; `ring` and `rustls-platform-verifier` are confirmed by authoritative sources (ring docs; ureq's manifest).*


## Architecture Patterns

### System Architecture Diagram

```
                      +---------------------------+
   user ------------> |  Portal (GPUI, 1 window   |   language switch: set General.Culture
   tray menu -------> |  + editor + compact modes)|   --SettingChange--> service
   drop / dialogs     +------+----------+---------+
                             | IPC (append-only, PORTAL_PROTOCOL_VERSION 13+)
                             v          |
   +-------------------------------------------------------------------------+
   | Service sucrose.exe  (always running; optional modules gated by modules.rs) |
   |  SettingsHost (only settings writer) -- language -> tray labels (own      |
   |  small locale set) -- Tray (rebuilt from state) -- Cycling timer          |
   |  Store ops / Library ops -- Discord module -- Telemetry module            |
   |  keep-awake thread -- desktop icons / OS wallpaper (platform)             |
   +---+------------------+------------------------+-------------------------+
       | sucrose-http (ONE ureq agent: TLS platform verifier, UA from settings, caps)
       v                  v                        v
   Soferity v8 reads   Soferity v8 writes     Release assets (exe/7z + .sig)
   Store.json/Pattern  telemetry/exception/   |
   File/Kernel         report/upload          v
                                         sucrose-update: fetch -> size/SHA-256 -> Ed25519 -> (Authenticode if trusted)
                                              -> staging folder -> sucrose-setup swap (kills by image path, keeps old on failure)

   UAC helper path (same exe, typed verbs, never a free path):
     Portal/service --ShellExecute runas--> sucrose.exe --elevated <userinit-add|userinit-remove|lock-apply|lock-remove>
        userinit-*: read-modify-write HKLM Winlogon Userinit (backup, read-back)
        lock-*    : copy DLL+medium into admin-only folders, verify signature of the COPY, register CLSID

   LogonUI.exe (SYSTEM) --loads--> sucrose_lockscreen.dll (credential provider, 0 tiles)
        ICredentialProvider::SetUsageScenario (not DllMain) starts worker -> decoder -> WriteableBitmap
        WH_GETMESSAGE hook on XAML UI thread swaps LockLogonImage/SwapLockLogonImage Source (fail-safe restores)
```

### Recommended Project Structure
```
crates/
  sucrose-core/        # + language.rs (Language, Direction), archive.rs (FMT-04 validator, pure), author.rs (theme create/edit, pure), store_marker.rs
  sucrose-http/        # NEW shared agent (SEC-01), UA check, caps, multipart body builder, posts/ (telemetry, exception, report payloads)
  sucrose-store/       # NEW store model, Store.json/Pattern.json parse, cache decisions, search score, install plan (pure + injectable fetcher)
  sucrose-update/      # NEW release list parse, asset choice (C# rules), Ed25519 + SHA-256 verify, staging
  sucrose-platform/    # + startup (Scheduler COM, Userinit), desktop_icons, os_wallpaper, keep_awake, elevate (runas), shell thumbnail, tray rebuild
  sucrose-lockscreen/  # Round F (Windows cdylib, FFI crate, unsafe allowed); the Round A spike lives in exp/LockScreen/ (excluded from the workspace)
apps/
  sucrose/             # + cycling.rs, discord.rs, telemetry.rs, store_ops.rs, logs.rs, backup.rs, keep_awake wiring; locales/ (service subset)
  sucrose-portal/      # + store/, dialogs (create/edit/review/delete/import/share/report/cycling/lock/update/crash), settings/system.rs
  sucrose-setup/       # NEW GPUI installer + uninstaller (D-07)
xtask/                 # + localize (25 languages, per-consumer split), keys, package, sign, sandbox
```

### Pattern 1: One agent, one TLS policy, one User-Agent (SEC-01)
**What:** `sucrose-http::Client` builds a single `ureq::Agent` and every caller goes through it; nothing else calls `ureq` directly (a test greps for `ureq::` outside the crate).
**When to use:** store reads, telemetry, report, upload, release list, package download, prerequisite download (migrate `install.rs`).
**Example:**
```rust
// Source: ureq-3.5.2/src/tls/mod.rs (RootCerts, TlsConfig builder); the agent calls mirror apps/sucrose/src/install.rs:360-364
let tls = ureq::tls::TlsConfig::builder()
    .root_certs(ureq::tls::RootCerts::PlatformVerifier) // needs feature "platform-verifier"
    .build();
let agent: ureq::Agent = ureq::Agent::config_builder()
    .tls_config(tls)
    .https_only(true)
    .user_agent(valid_ua)                               // checked against the server regex first
    .timeout_connect(Some(Duration::from_secs(15)))
    .timeout_per_read(Some(Duration::from_secs(30)))
    .build()
    .into();
```
The builder names are [VERIFIED: ureq-3.5.2/src/config.rs:528 `https_only`, :548 `tls_config`, :632 `user_agent`; src/tls/mod.rs:124 `TlsConfig::builder`, :221 `root_certs`, :307 `build`]; `timeout_connect`, `timeout_per_read`, `timeout_global`, `https_only` and the body `limit` are used verbatim in `apps/sucrose/src/install.rs:360-364` and `:372-373`. `disable_verification` exists in the TLS config (`tls/mod.rs:241`) and must never be called: add a clippy-style grep test.

### Pattern 2: One language model, one direction source
`sucrose_core::language::{Language, Direction}` lists the 25 codes, native names (no "(vX.Y)" suffix), `Direction::of(code)`, and the OS-locale default. The Portal calls `rust_i18n::set_locale` and `gpui_kit::base::LayoutDirection::set_global` in one function; the service maps the same code to its tray locale. No screen compares language codes (UI-SPEC).

### Pattern 3: Mode-aware `StartupOs`
Extend the existing trait (`apps/sucrose/src/startup.rs`) with `enable(mode, exe)`, `disable_all()` and `state() -> StartupState { run: bool, scheduler: bool, userinit: bool, legacy_* }`, keep the fake for tests, and keep "the entry is always `current_exe`, never text from IPC" (T-03-54).

### Pattern 4: Typed elevated verbs
UAC is requested only through `sucrose-platform::elevate::run(verb)` which launches `current_exe --elevated <verb>` with `ShellExecuteExW` verb `runas`, waits, and maps the exit code. The elevated process takes no free path from the command line: it derives every path from its own location, fixed constants and, for the lock screen only, a theme **folder name** that it resolves against the library location in the invoking user's own settings and re-validates (never an arbitrary file path); it verifies the Authenticode signature of what it copies **after** the copy (the copy is in an admin-only folder, so the check cannot be raced). Reused for `userinit-add/remove` (Round A), `lock-apply/remove` (Round F), the uninstaller (Round E).
Caveat: the program is launched from `%LocalAppData%\Sucrose` (D-04), a folder the user's other processes can write, so the consent dialog is only as trustworthy as the publisher shown; this is one more reason to move to a certificate Windows trusts (D-14 answer).

### Pattern 5: Store client = pure model + injectable fetcher
`sucrose-store` parses `Store.json`/`Pattern.json` with the legacy schema, scores searches like the legacy code (count of query words contained in `Pattern`, else the lowercased key), decides cache freshness from mtimes and `StoreDuration`, and plans an install (list, download, copy, marker). Network sits behind a `Fetch` trait implemented by `sucrose-http`; tests use a std `TcpListener` fixture server whose URL is passed to a test-only constructor (D-03).

### Pattern 6: Archive validation is a pure function that returns the legacy code
`validate_archive(path, app_version) -> CompatibilityType` in `sucrose-core`, in the exact order of `formats.md` §3 (steps 1-18), with the enum names and order of the C# `CompatibilityType` (listed in the Code Examples). The same function validates import, the publish pre-check and the backup restore.

### Pattern 7: Cycling is a pure state machine plus a timer
`next_theme(list, exclusions, mode, monitors, setting, rng) -> Vec<(monitor, theme)>` is pure and tested; the service timer drives it, and the governor (`governor.rs`) pauses and resumes the *remaining time* (D-21), restart from zero on app start.

### Pattern 8: Stage, verify, swap
Download to `Cache/Install/<unique>` (as `install.rs` does), verify size cap, SHA-256, Ed25519, then extract to a staging folder next to the install, verify every file hash from the manifest, then swap folder by folder keeping the previous folders as `.old` until the new set starts, restoring them on any failure (D-09).

### Anti-Patterns to Avoid
- **Calling `ureq` or `reqwest` from a feature crate:** bypasses the TLS and User-Agent policy.
- **Putting all 25 languages into the service binary:** the service is always running; give it the tray subset only.
- **Comparing language codes in screens:** use `Direction` (UI-SPEC).
- **Doing work in `DllMain` of the lock-screen DLL** (D-17): start the worker from `ICredentialProvider::SetUsageScenario`.
- **Accepting a path in an elevated process's arguments:** it turns the UAC prompt into a write-anywhere primitive.
- **Matching update assets by `Contains` with a signature asset that contains the installer name:** see D-06.
- **Treating `.url`, text or URL drops as supported without a spike:** GPUI's file-drop type is `ExternalPaths`; text/URL drop from a browser is [ASSUMED] unsupported (Round C spike).


## Delivery Rounds (D-01) — Guidance for the Planner

Every round ends with a working app, `cargo xtask ci` green, and a prepared maintainer checkpoint (D-02). Each later round is planned only after the previous one ran, so only Round A is specified in plan-sized steps here; B to F are specified as scopes the next research or planning pass can refine. Requirement completion follows the Phase 4 convention (partial in one round, complete in a later one).

| Round | Requirement IDs (completes) | Partial from | Decisions | New or touched crates and files | Needs from earlier rounds |
|-------|------------------------------|--------------|-----------|---------------------------------|---------------------------|
| A foundation | UI-06, SEC-01, TRAY-04, DESK-08, DESK-09, DESK-11 | UI-04 (pages exist, rows of later rounds missing), TRAY-02 (items of later rounds missing), DESK-10 (spike only) | D-22..D-24, D-33, D-35, D-36, D-15..D-19 (spike), D-37 (transport) | `sucrose-core/language.rs`, new `sucrose-http`, `xtask/localize.rs`, `apps/sucrose/{startup,service,tray}.rs` + `locales/`, `sucrose-platform` (startup, elevate, desktop_icons, os_wallpaper, keep_awake, tray RTL), `apps/sucrose-portal/src/{i18n,theme,settings/*,header}`, `exp/LockScreen/` | Phase 3/4 seams only |
| B store | STOR-01..05, FMT-05 | SVC-06 (Download and Search posts) | D-03, D-37..D-39 | new `sucrose-store`, `apps/sucrose/store_ops.rs`, Portal `store/`, ThemeReport dialog, Personal-page store rows, `sucrose-core/store_marker.rs` | `sucrose-http`, i18n, locales prefixes `Portal.StorePage`, `Portal.StoreCard`, `Portal.Category`, `Portal.ThemeReport` |
| C themes | THEM-01..05, FMT-04, LIB-05, LIB-07 | — | D-25..D-27 | `sucrose-core/{archive,author}.rs`, `zip` dependency, `library_ops.rs`, Portal dialogs (create, edit, review, delete, import, share), `card.rs` menu, drop target, preview generation via `sucrose-engine-mf`/`image` GIF encoder, `sucrose-platform` shell thumbnail | `sucrose-http` (publish upload), `sucrose-store` marker (publish refuses store themes) |
| D services | SVC-01, SVC-02, SVC-05, SVC-06, SVC-07, SVC-08, TRAY-02 (Change Wallpaper, Report submenu), UI-04 (System, Other rows) | — | D-20, D-21, D-28..D-32, D-34 | `apps/sucrose/{cycling,discord,telemetry,logs,backup}.rs`, `modules.rs`, Portal cycling dialog, System page, crash dialog, `sucrose-http/posts` | A (http, tray), B (Download/Search posts exist) |
| E packaging | SVC-03, SVC-04 | SVC-08 (Update rows), TRAY-02 (Check for Updates) | D-04..D-14 | new `sucrose-update`, new `apps/sucrose-setup`, `xtask/{keys,package,sign,sandbox}`, Portal compact update mode, Other-page update rows, `docs/DECISIONS.md` entries (signing, key scheme, telemetry narrowing) | A (`sucrose-http`, `elevate`, startup cleanup), D (telemetry Update post) |
| F lock screen | DESK-10 | — | D-15..D-19 | new `crates/sucrose-lockscreen` (cdylib), `sucrose-platform::elevate` verbs, Portal Lock Screen dialog, uninstaller/updater elevated steps, `docs/DECISIONS.md` mechanism entry (written **before** the build, D-026) | A spike outcome, E (installer layout, signing, uninstaller step list) |

### Round A in plan-sized steps (suggested order; each ends green)
1. **A-01 Language model and locale pipeline.** `sucrose_core::language` (25 codes, native names, `Direction`, OS default); `xtask localize` generates all 25 `legacy.<xx>.yml` and splits by consumer (Portal, service tray set); the review mark for Rust-only strings (see T1); fix the `PREFIXES` gap (the Portal tables below name the prefixes). Test: every language file has the English key set or falls back; `--check` mode stays.
2. **A-02 Live language switch.** Application Language row on General (the select, the machine-translation note), one `apply_language` function (`set_locale` + `LayoutDirection::set_global` + `cx.refresh_windows`), `General.Culture` via `SettingChange`; the service re-reads the setting and rebuilds the tray text (step A-05).
3. **A-03 RTL pass on every existing surface.** Replace physical edges with the logical helpers; the `Direction` helper in `theme.rs`; icon flips; base-direction wrapping for Arabic/Hebrew paragraphs (T1); record the limits in `docs/GPUI.md` and `docs/FEATURES.md`. Test: pure layout helpers for both directions; GPUI `TestAppContext` smoke that the window renders in RTL.
4. **A-04 `sucrose-http` (SEC-01).** Shared agent, UA check, caps, test seam; migrate `install.rs` and the xtask downloads that ship in the product; fixture server; grep test that forbids `disable_verification` and direct `ureq::` use outside the crate.
5. **A-05 Tray rebuild.** Items 1, 3, 4, 6, 7, 9, 10 (issue page), 13 of the UI-SPEC table (the ones whose features exist: Open, Close/Reload (all monitors, D-33), Customize, Open Wallpaper, Settings, Report Issue (opens the issue page), exit); Change Wallpaper (D-20) and Check for Updates are added by D and E; labels from the service locale set; RTL (T3).
6. **A-06 Startup modes (TRAY-04).** Scheduler task (D-35), Priority (D-36) with the elevated `userinit-add/remove` verbs, the confirm dialog copy of the UI-SPEC, `startup_info` reports the three entries; the migration/uninstaller cleanup is written as reusable `remove_all_startup_entries()` now and called by E.
7. **A-07 Wallpaper-page features (DESK-08/09/11).** Hide desktop icons checkbox (not stored; shows live state), Windows Slideshow and Background Image rows, Stay Awake row; capabilities for each (`desktop_icons`, `os_wallpaper`, `keep_awake`).
8. **A-08 Settings rows that exist already in the legacy pages and need no later feature.** Fill the gaps listed in T2 so the pages are "complete except rows owned by a later round".
9. **A-09 Lock-screen spike (D-16)** in `exp/LockScreen/`, no product code touched, own checkpoint (T7). If it fails, the outcome entry in `docs/DECISIONS.md` selects the fallback for Round F.

### Cross-round dependencies to keep in mind
- Telemetry opt-outs (D-024) must be honored by the **first** write that ships (Round B Download/Search posts): pass an `allowed: bool` read from `SettingsHost` into the post function; the module in D adds cadence, not the opt-out.
- The uninstaller (E) needs the startup cleanup of A, the GPU-preference value name from Phase 4, and, once F exists, the lock-screen unregistration; define an ordered `elevated_cleanup_steps` list in E that F extends.
- `PORTAL_PROTOCOL_VERSION` is 13 today (`crates/sucrose-ipc/src/portal.rs:21`); every round appends requests/events at the end and bumps once per round.
- The settings model is versioned (`SETTINGS_VERSION = 1`, `model.rs`): new keys (D-20 cycling scope, lock-screen settings, `Update` additions) are additive; decide per round whether the version bumps (a new key that old builds ignore does not need a bump).


## Findings by Topic

### T1. UI-06 — 25 languages, RTL, live switch (Round A, most depth)

**State today.** Only English locale files exist: `apps/sucrose-portal/locales/legacy.en.yml` (530 lines) and `sucrose.en.yml` (205 lines) [VERIFIED: `wc -l`]. The legacy XAML holds 987 English keys across Portal 748, Launcher 26, Update 41, Undo 3, Watchdog 9, Property 49, Discord 100, Live 11 [VERIFIED: `grep -c 'x:Key=' *.EN.xaml` per folder]. `xtask/src/localize.rs` (446 lines) converts one language per run (`--lang EN`), keeps only the 18 prefixes of `PREFIXES` and never writes `sucrose.*.yml`. The 25 languages are the files `Locale.<XX>.xaml` for AR CS DA DE EL EN ES FR HE HI ID IT JA KO MS NB NL PL PT RO RU SV TR UK ZH [VERIFIED: `ls src/Library/Sucrose.Resources/Locales`]. The service (`apps/sucrose`) uses no i18n at all: its tray labels are English constants (`lifecycle.rs:101` `OPEN_LABEL = "Open Sucrose"`, `:104` `CLOSE_APPLICATIONS_LABEL = "Close Applications"`).

**How rust-i18n 4.2.4 picks the locale of a file.** The locale is the last dot-separated segment of the file stem: `entry.file_stem()...split('.').last()` [VERIFIED: rust-i18n-support-4.2.4/src/lib.rs:129-133]. So `legacy.ar.yml` and `sucrose.ar.yml` both feed locale `ar`, which is what the existing two-file split relies on. Use lowercase two-letter codes: `ar cs da de el en es fr he hi id it ja ko ms nb nl pl pt ro ru sv tr uk zh`. Map OS locales to them: `no`/`nn` to `nb`, every `zh-*` to `zh` (the legacy ZH files are Simplified Chinese per the UI-SPEC table; Traditional-Chinese users get Simplified and that goes into `docs/FEATURES.md` as a known limit) [ASSUMED: that the legacy ZH is Simplified; UI-SPEC says so].

**Recommendation: three locale sets, one generator.**
| Consumer | Files | Content | Why |
|----------|-------|---------|-----|
| Portal | `apps/sucrose-portal/locales/{legacy,sucrose}.<xx>.yml` | everything the Portal shows, plus the Rust-only keys | as today, ×25 |
| Service | `apps/sucrose/locales/{launcher,service}.<xx>.yml` | `Launcher.*` (26 legacy keys), the new `Launcher.{WallChangeAll,WallCloseAll,WallReloadAll,CustomizeMonitor}`, `Portal.TrayIcon.ServiceNotice`, crash notice strings | the service lives all day; ~45 keys × 25 languages is ~1,100 entries instead of ~25,000 |
| Setup | `apps/sucrose-setup/locales/setup.<xx>.yml` | `Setup.*`, `Undo.*` | D-07, Round E |
`cargo xtask localize --target portal|service|setup` writes each from the prefix tables; never touches hand-written `sucrose.*.yml`/`service.*.yml`. Each binary calls `rust_i18n::i18n!` once with its own folder; `t!` only works in the crate that invoked `i18n!`, so shared UI code calls thin `tr()` helpers (as `apps/sucrose-portal/src/i18n.rs` already does).

**RAM.** All locales embedded in the Portal is about 25,000 entries; at roughly 150 bytes per entry in a `HashMap<String,String>` that is a few MB of heap [ASSUMED estimate]. Measure with `cargo xtask measure` in A-01; if it matters, rust-i18n supports a custom backend that parses one language lazily; do not build that unless the measurement asks for it.

**Live switch (no restart).** `rust_i18n::set_locale(code)` changes the process-wide locale; Portal strings are produced by `tr()` at render time, so `cx.refresh_windows()` re-renders every window (the call `LayoutDirection::set_global` already makes when the direction changes [VERIFIED: gpui-base-0.10.0/src/layout_direction.rs:51-56]; call `refresh_windows` yourself for LTR→LTR switches). **Pitfall:** any label stored as a `SharedString` when an entity or dialog is built (select items, dialog bodies, row titles built in `new`) keeps the old language. A-02 adds a test that builds the General and Library pages in two languages and compares the visible text of one row per page; rows that capture strings get a `rebuild_labels` path. Native tray: `MenuItem::set_text` and `set_enabled` exist [VERIFIED: muda-0.21.2/src/items/normal.rs:116,156], so the service rewrites labels in place; no new menu object.

**Review marks for machine translations (D-22), through POEditor.** YAML comments and extra keys do not reliably survive a POEditor export/import. Recommended tooling: a sidecar `locales/review.yml` (`<lang>: [key, ...]`, generated by xtask when it writes machine translations). `xtask localize --check` compares each listed key's current text with the text the generator last wrote; if POEditor changed it, the key leaves the list (a human edited it). POEditor never sees the file. Add a test that every `%{name}` placeholder of the English text appears in every translation, because ~600 new keys × 24 languages will be authored in bulk (the plan must chunk this by language group).

**RTL in GPUI: what exists** (read from the pinned crates this session):
- `gpui_base::LayoutDirection` (`{Ltr, Rtl}`) is one global; `set_global` redraws every window; `from_locale` treats `"ar", "ckb", "dv", "fa", "he", "iw", "ks", "ps", "sd", "ug", "ur", "yi"` as RTL; `gpui_base::init` derives the direction from the OS locale unless the app already set one [VERIFIED: gpui-base-0.10.0/src/layout_direction.rs:24-103]. **Sucrose must call `LayoutDirection::set_global` before the first window opens**, otherwise an Arabic OS with an English UI flashes RTL first. It is reachable as `gpui_kit::base::LayoutDirection` (`pub use ::gpui_base as base;`, gpui-kit-0.10.0/src/lib.rs:130).
- Logical helpers: `ps/pe`, `ms/me`, `inset_s/inset_e`, `border_s/border_e`, `rounded_s/rounded_e`, `flex_row_dir`, `justify_flex_start/justify_flex_end` via `LogicalStyledExt` [VERIFIED: layout_direction.rs:119-200]. The physical helpers (`pl`, `left`, `flex_row`) keep their physical meaning, so the RTL pass is a replacement of physical edges in Sucrose's own views.
- Components that already read the direction: avatar group, breadcrumb, button group, dock, text input (arrow keys swap, start alignment), label, context menu, popup menu, message, notification, pagination, popover, progress, root, sheet, sidebar, switch, tab, tab bar, table, calendar (gpui-component 0.10.0) and slider, tabs, toolbar, tree, popup, positioner, text view (gpui-base 0.10.0) [VERIFIED: `grep -rln LayoutDirection` over both crates]. Input: `movement.rs:297` `crate::LayoutDirection::global(cx).is_rtl() && !self.is_code_editor()`; `input.rs:543` `start_text_align` returns `TextAlign::Right` in RTL.
- Wrapping RTL text is handled: `line_layout.rs:253` "Detect transitions between line-break segments rather than matching glyph indices directly, to accommodate RTL text. Workaround for the lack of complete UAX #9 support." with the test `test_wrap_right_to_left_text` [VERIFIED: gpui-pre-0.3.12/src/text_system/line_layout.rs:253,925].
- Text shaping on Windows is DirectWrite `IDWriteTextLayout` (`CreateTextLayout`, `direct_write.rs:519`) and glyph runs come back through `DrawGlyphRun`, so Arabic shaping and bidi reordering inside a run are DirectWrite's [VERIFIED: gpui-pre-windows-0.3.12/src/direct_write.rs:519,1290]. [Corrected after the 05-03 review: the shaping is DirectWrite's, but `DrawGlyphRun` places the glyphs of a right-to-left run from left to right, so the text is drawn backwards; see `docs/GPUI.md` "Right-to-left (D-23)" limit 1.]

**RTL in GPUI: what it cannot do or leaves open (answer to D-23).**
1. **Paragraph base direction is always left-to-right.** There is no `SetReadingDirection` call anywhere in gpui-pre-windows (an empty grep for `ReadingDirection`) [VERIFIED]. Consequence under the Unicode bidi algorithm: in an Arabic or Hebrew string, trailing punctuation, a leading number or a parenthesis can land at the wrong end, and a string mixing Latin and RTL words orders by an LTR base. **Mitigation:** one helper `bidi_wrap(text, direction)` in `theme.rs`/`i18n.rs`: for AR/HE UI strings wrap in U+2067 (RLI) … U+2069 (PDI); for fallback English or paths/URLs/versions inside RTL UI wrap in U+2066 (LRI) … U+2069, matching the UI-SPEC "isolated runs" rule. Whether DirectWrite honours the isolates is [ASSUMED]; A-03 proves it with a window capture of one Arabic and one Hebrew sentence ending in a period plus a number; if isolates are ignored, switch to U+202B/U+202C embeddings.
2. **Caret and selection across direction boundaries** rely on glyph index mapping that the GPUI comment itself calls an incomplete UAX #9 workaround [ASSUMED risk]. Text fields to check: search box, arguments editor, Theme Create/Edit forms, report notes. A maintainer step pastes Arabic and Hebrew text and moves the caret.
3. **Native tray menu:** `muda` calls `TrackPopupMenu` with `TPM_LEFTALIGN | TPM_RETURNCMD` and tray-icon with `TPM_BOTTOMALIGN | TPM_LEFTALIGN`; no `TPM_LAYOUTRTL` and no `WS_EX_LAYOUTRTL` handling [VERIFIED: muda-0.21.2/src/platform_impl/windows/mod.rs:951; tray-icon-0.26.1/src/platform_impl/windows/mod.rs:565]. Plan: for RTL set `WS_EX_LAYOUTRTL` on the tray's hidden window (`TrayIcon::window_handle()`, lib.rs:713) and look at the menu; [ASSUMED] that menus owned by an RTL-layout window mirror. Fallback: leave the menu left-aligned and record it as a known limitation.
4. **Window caption buttons** stay where the OS puts them (UI-SPEC); verify on a capture.
5. **Fonts:** with no `font_info.fallbacks` set, DirectWrite's text layout uses its own system fallback [ASSUMED]; the UI-SPEC fallback table (Segoe UI for AR/HE, Nirmala UI HI, Yu Gothic UI JA, Malgun Gothic KO, Microsoft YaHei UI ZH) is applied only if a capture of the General page in that language shows missing glyphs. A-03 produces the 25 captures once, using `PrintWindow` and `--no-focus`.
Record items 1 to 5 as gaps in `docs/GPUI.md` and `docs/FEATURES.md` the day they are measured (D-23).

**Installer and editor RTL.** The editor already positions itself with an `rtl` flag (`apps/sucrose-portal/src/app/editor.rs:102-112,183`, where `is_rtl()` reads `rust_i18n::locale()`); replace that with the shared `Direction`. `apps/sucrose-setup` must call `set_global` itself from the system language (D-07).

**Xtask conversion risks to test in A-01.** The converter must run on all 25 sets: files carry UTF-8 BOMs (`lock-screen.md` §2 notes the BOM drop on the unmerged branch), RTL text, entities and `{0}` style placeholders; legacy positional placeholders such as `{0}` stay as the converter leaves them unless a key is reworded through the Phase 3/4 `REPLACED_KEYS` mechanism (the case of `Property.Type.NotSupport`, which became `%{type}`); the plan must list which legacy keys carry `{0}` and how each call site fills them. Test: key set of each language is a subset of English; no key is empty; placeholder counts match English.


### T2. UI-04 — settings pages and what Round A can build

The Portal has five pages (`general`, `personal`, `performance`, `wallpaper`, `other`) and no System page (`apps/sucrose-portal/src/settings/mod.rs` maps `PortalPage` to `SettingsTab::{General, Personal, Performance, Wallpaper, Other}`) [VERIFIED]. The row titles each page uses (read from the i18n keys in the page sources) against the legacy rows of `portal.md` §4:

| Page | Rows present | Missing, and who owns it |
|------|--------------|--------------------------|
| General | Application Startup (Normal and None work; Priority and Scheduler show "not yet"), Notify Icon + exit, Window Backdrop (+ background image, stretch, opacity), Theme Mode (new), Library location + Move, Engine Volume (+ desktop, silent, sensitivity) | **Application Language row: Round A** (UI-06) |
| Personal | Delete (corrupt themes), Library Preview + hide, Adaptive layout (margin, count), Sorting (mode, kind), library group | Store rows (refresh hours, Auto Start, Unsafe Content, Store Preview + hide, Store Pagination): **Round B**. Deletion Confirmation and Auto Start (created theme): **Round C** (THEM-03, THEM-01). Check whether Library Pagination is present before adding it |
| Performance | all legacy rows | none |
| Wallpaper | players per type, Loop, Shuffle, Hardware Acceleration, Interaction (method, module, desktop), Screen Layout, Stretch, certificates, SmartScreen, web engines | **Hide desktop icons (DESK-08), Stay Awake (DESK-11), Windows Slideshow + Background Image + Disable slideshow (DESK-09): Round A**. Crash Mode (`CrashExplorer`) is ignored by the Rust app (D-11): do not add a row, record it |
| Other | Developer (DevTools, port) | Data (`ExceptionData`, `TelemetryData`), Hook (Discord): **Round D**; Update group: **Round E**; Priority group: only the read-only Internet Agent (`General.UserAgent`) survives D-020 (no personal access token): **Round A** can add the read-only field now |
| System (new) | — | Log Files (create, clear), Clear Cache, Clear Store, Clear Library, Backup/Restore, Reset: **Round D** |
| Donate | not reachable in C# either | not ported; record in `docs/FEATURES.md` |

**UI-04 completion test (put it in Round A).** A table `SETTING_ROWS` (page, legacy key, owner round, status) built from `portal.md` §4, and a test that asserts every row with `owner <= current round` is referenced by a row builder (the page code registers its keys through one `RowSpec` list). The table then drives the "partial in Round X, completes in Round Y" bookkeeping and makes UI-04 checkable by `cargo test` instead of by eye.

**Key facts for the rows Round A adds.**
- `Culture` is `Option<String>` in `General`, "applied in Phase 5" (`model.rs`); `None` follows the OS language when it is one of the 25, else English (UI-SPEC).
- `Update` already has `module_type`, `server_type` and the legacy types in the model; `ServerType` is gone from the UI (D-020) and `ModuleType` is migrated but hidden (D-13).
- The legacy limit-type bug (`UpdateLimitType.SelectedIndex` initialised from `Backgroundog.DownloadType`, portal.md porting notes) cannot recur if the Rust row binds to `Update.LimitType`; add a test when Round E builds the row.


### T3. TRAY-02 — the tray menu (Round A, most depth)

**State today.** `crates/sucrose-platform/src/os_windows/tray.rs` builds the tray with `tray-icon`; `TrayAction` has only `Open` and `Exit`; `TrayLabels` has `open` and `exit` strings (`crates/sucrose-platform/src/lib.rs:54-68`); the service routes `Event::Tray(TrayAction::Open|Exit)` (`service.rs:2613,2634`). The grey icon (`TrayIconGray.ico`), the `Paused:`/`Closed:` tooltip and `set_icon`/`set_tooltip`/`set_open_enabled`/`set_exit_label` already exist (`service.rs:903-908,1012-1057`; `tray.rs:121-186`) [VERIFIED].

**Capabilities of the libraries** (read from the pinned crates): `muda` 0.21.2 `MenuItem::set_text` and `set_enabled`, `Submenu::append/insert/remove/remove_at/items/set_text/set_enabled` [VERIFIED: items/normal.rs:116,156; items/submenu.rs:171-333]; `tray-icon` 0.26.1 `set_menu`, `set_icon`, `set_tooltip`, `set_visible`, `show_menu`, `set_show_menu_on_left_click`, `window_handle` [VERIFIED: lib.rs:574-713]; muda draws dark menus on Windows (`dark_menu_bar.rs`). Check marks and icons are out of scope (UI-SPEC: text only).

**Recommended shape.**
1. A pure `TrayMenuModel` in `apps/sucrose` (`tray_menu.rs`): inputs are the facts the service already has (wallpapers per monitor, paused/closed rule, Portal running, cycling on and another theme exists, customize available per running theme, selected theme startable, update state later) and output is an ordered `Vec<ItemSpec { id, text, enabled, kind: Item | Submenu | Separator }>`. Unit-test it for every row of the UI-SPEC table (appears when, enabled when), including " (Paused)" and " (Closed)" suffixes and the "All" wording for several monitors (D-33).
2. `sucrose-platform::Tray::apply(&model)` diffs by `id`: same ids → `set_text`/`set_enabled`; changed structure (Customize submenu appears) → rebuild that submenu. Rebuild on state change, not only when the menu opens (UI-SPEC), so the labels follow the live language.
3. `TrayAction` becomes an enum with the new ids (`OpenWallpaper`, `CloseWallpapers`, `ReloadWallpapers`, `ChangeWallpaper`, `Customize(Option<monitor>)`, `Settings`, `ReportIssue`, `CreateLog`, `CheckUpdates`, `Exit`); the service handler maps them onto requests that already exist or are added by the owning round.

**Items that exist now (Round A):** Open Sucrose; Close Wallpaper(s) and Reload Wallpaper(s) for every monitor (D-33; the service has `RemoveWallpaper` and `RestartWallpapers` requests in `PortalRequest`, `portal.rs:93-147`); Customize (direct for one theme, a "Monitor n: title" submenu otherwise, title cut at 32 characters); Open Wallpaper (when the selected theme is startable and version-compatible; legacy rule in `services.md` §3); Settings (starts the Portal at General); Report Issue (opens the issue page; a submenu with Create Log File arrives with SVC-07 in Round D); exit/Close Applications by `AppExit`. **Not yet:** Change Wallpaper (Round D, follows D-20), Check for Updates (Round E).

**RTL:** see T1 item 3. **Language change:** the service rebuilds the labels from its own locale set within one second (UI-SPEC "Live switch").

**Pitfalls.** (a) The menu must not exist while `AppVisible` is false: the tray is a module (`build_tray`, `service.rs:1546`, D-008). (b) `TrayIcon` items are created on the thread that owns the event loop; keep all menu mutation on that thread (the service main thread), as the current code does for `set_tooltip`. (c) Legacy menu rebuilt on every right click; the event-driven rebuild must also cover "Portal started/stopped" (enables Open/Settings) and "rule changed" (paused suffix), or the labels go stale.


### T4. TRAY-04 — Priority (Userinit) and Scheduler startup (Round A, most depth)

**Seam.** `apps/sucrose/src/startup.rs` defines `trait StartupOs { enable, disable, state }` and `set_startup(mode, exe, os, host)`; `Priority` and `Scheduler` return `StartupChange::Refused` today (`startup.rs:67-70`). `RunStartup` stores 0 off, 1 Normal, 2 Priority, 3 Scheduler (`model.rs`: "0 off, 1 startup entry, 2 elevated entry, 3 scheduler task"). The legacy entries are only looked for: Run value `Sucrose` and `\Sucrose\Autorun for Sucrose` through `schtasks /Query` with a 5 s timeout (`os_windows/autostart.rs:30-37`) [VERIFIED].

**Scheduler (D-35).** Legacy task, read from `src/Project/Sucrose.Commandog/Helper/Scheduler.cs`: folder `\Sucrose\`, a `LogonTrigger` with `UserId = WindowsIdentity.GetCurrent().Name`, one `ExecAction` (the exe, no arguments), `StopIfGoingOnBatteries = false`, `DisallowStartIfOnBatteries = false`, `ExecutionTimeLimit = TimeSpan.Zero`, description "Sucrose Wallpaper Engine" [VERIFIED]. Rust: the Task Scheduler COM API through the `windows` crate (feature `Win32_System_TaskScheduler`, `windows-0.62.2/Cargo.toml:649`): `ITaskService::Connect`, `GetFolder`/`CreateFolder("\\Sucrose")`, `NewTask`, `ILogonTrigger` (user id = current user), `IExecAction` (path = current_exe, working directory = its folder), settings as above plus `MultipleInstancesPolicy = IGNORE_NEW`, `RegisterTaskDefinition(name = "Sucrose.Service", TASK_CREATE_OR_UPDATE, user, empty password, TASK_LOGON_INTERACTIVE_TOKEN, TASK_RUNLEVEL_LUA)` (the constants exist: `TASK_CREATE_OR_UPDATE` mod.rs:7200, `TASK_LOGON_INTERACTIVE_TOKEN` :7244, `TASK_RUNLEVEL_LUA` :7268) [VERIFIED]. This is unsafe COM code: it belongs in `sucrose-platform/src/os_windows/scheduler.rs` with `// SAFETY:` comments and a `Capabilities.scheduler_startup` flag. Fallback if COM proves awkward: `schtasks /Create /XML <file>` (the existing code already shells out to `schtasks` for the query).
- **Without UAC:** the legacy tool created this task from `Commandog`, whose manifest requests `asInvoker` (`App.manifest:19`), and the maintainer's machine runs startup mode 3 with that task (05-CONTEXT specifics) [VERIFIED: manifest; CITED: CONTEXT]. So a user-level, limited-token registration for the current user works for that account; whether it works for a *standard* (non-admin) user is [ASSUMED]: on `E_ACCESSDENIED` report `SchedulerFailed` (UI-SPEC key) and change nothing.
- **Never overwrite the C# task** (D-35): the names differ (`\Sucrose\Sucrose.Service` vs `\Sucrose\Autorun for Sucrose`); create the `\Sucrose` folder only if missing and never delete it (it holds the C# task).
- **State:** `ITaskFolder::GetTask` then `Enabled`; Task Manager's Startup apps list may also disable it; report "disabled by OS" like the Run value does.

**Priority (D-36).** Legacy code, read from `Skylark.Wing/Helper/WindowsStartupPriority.cs`: key `Registry.LocalMachine.OpenSubKey(@"Software\Microsoft\Windows NT\CurrentVersion\Winlogon", Writable)` (line 56); write `Value + ChangeExtension(AppPath, ".exe") + ","` (line 80) after adding a comma when the value does not end with one; detection is `Value.Contains(AppPath)`; removal is `Value.Replace(AppPath + ",", "")` (or without the comma). The mismatch D-36 names is real: the entry is written with the `.exe` extension forced while detection and removal use `AppPath` as given [VERIFIED].
Algorithm for the elevated verb `userinit-add` / `userinit-remove`:
1. Open the key read/write; read `Userinit` as `REG_SZ`. Split on commas, trim, drop empty tokens. **Abort without writing** if no token ends with `userinit.exe` (case-insensitive) or the value is not a plain string.
2. Back up the original string to `HKLM\Software\Sucrose\UserinitBackup` (default ACL: users can read, only admins write) once per change, before writing.
3. Add: the token is Sucrose's `current_exe` quoted when it contains a space (see technical question 3); keep the original token order; keep the trailing-comma convention (`C:\Windows\system32\userinit.exe,` ends with a comma). Remove: drop only tokens that equal (case-insensitive, quotes and `.exe`/`.dll` spelling normalised) Sucrose's path, plus in the migration the C# Launcher path (`%LocalAppData%\Sucrose\Sucrose.Launcher\Sucrose.Launcher.exe`) and any token whose directory is under the current user's `%LocalAppData%\Sucrose\`.
4. Write, **read back**, compare with the intended string; on mismatch restore the backup and exit non-zero.
5. The elevated process derives the path from its own `current_exe`; it takes no path argument (Pattern 4).
UAC refusal surfaces as error 1223 (`ERROR_CANCELLED`) from `ShellExecuteExW`: show `UacRefused`, change neither the entry nor `RunStartup`. The confirm dialog (UI-SPEC "Turn on Priority startup") comes first.
The Winlogon `Userinit` value as a comma-separated list of programs is how the legacy code uses it and what the maintainer chose; documentation for it is not in the sources read this session, so the semantics are [ASSUMED] and the Windows Sandbox trial (D-08) must show the program starting at sign-in. Accepted risks (D-36): machine-wide, a broken value blocks logons, legacy removal misses. Extra risks found: (a) a per-user path appears in an HKLM value that every user's logon reads; a second user gets a failed start of a missing file, not a block; (b) a user name with a space makes the unquoted legacy form ambiguous.

**Detecting the three entries.** `StartupState` gains `scheduler` and `userinit` fields; reading HKLM\...\Winlogon\Userinit needs no elevation [ASSUMED: default ACL lets users read]. The "legacy entry" lookups stay read-only in the Portal (D-08) and the installer's migration is the only writer (D-05).

**Cleanup functions (written now, used by Round E).** `remove_all_startup_entries()` = Run value `Sucrose.Service` + its StartupApproved flag, task `\Sucrose\Sucrose.Service`, Userinit token (elevated). Unit-test the Userinit string transforms as pure functions (add, remove, idempotence, no `userinit.exe` present, CRLF-free, trailing commas, quoted forms, the legacy `.exe` mismatch input).


### T5. DESK-08, DESK-09, DESK-11 (Round A)

**DESK-08, hide desktop icons.** Legacy (`Skylark.Wing/Utility/Desktop.cs`): state is read with `SHGetSetSettings(ref state, SSF_HIDEICONS, false)` and is `!state.fHideIcons`; setting through `SHGetSetSettings` "does not work in Win10", so it sends `WM_COMMAND` `0x7402` to the `SHELLDLL_DefView` window when the visible state differs (the XOR on lines 42-52); the DefView is found as a child of `Progman`, else under one of the `WorkerW` windows [VERIFIED: Desktop.cs:29-85]. The UI row is **not stored** and shows the live OS state; Undo re-shows icons on uninstall (`services.md` §7). Rust: `sucrose-platform::desktop_icons::{visible() -> bool, set_visible(bool)}`; reuse the DefView finder that `crates/sucrose-platform/src/layout.rs` already has for the raised-desktop layout (it records "Top-level windows other than Progman that hold a `SHELLDLL_DefView`", line 30). Capability `desktop_icons` (Windows true; macOS and Linux false, D-002). IPC: a request/event pair so the Portal reads the live state when the page opens. Pitfall: after Sucrose embeds its surface under Progman the DefView may sit in either place; call the finder at toggle time, never cache the handle. The uninstaller shows the icons again if they are hidden (parity), and record that behavior in `docs/FEATURES.md`.

**DESK-09, OS wallpaper from the thumbnail and the slideshow.** Legacy (`Sucrose.Shared.Space/Helper/Background.cs`, `Skylark.Wing/Helper/BackgroundImage.cs`): turning "Background Image" on stores the current OS wallpaper path in `Engine.BackgroundImagePath` (unless it starts with the library location), sets `Library/<Selected>/<Info.Thumbnail>` with `SPI_SETDESKWALLPAPER`, writes style and tile registry values, optionally disables the slideshow, then refreshes; off restores the stored path. `DisableSlideshow` reads `Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers` value `BackgroundType` and, when it says slideshow, re-applies each monitor's current wallpaper as a static picture through the `IDesktopWallpaper` COM interface (`GetMonitorDevicePathAt`, `GetWallpaper`, `SetWallpaper`) [VERIFIED: BackgroundImage.cs:25-53,277]. The settings keys `BackgroundImage`, `BackgroundImagePath`, `DisableSlideshow`, `DisableSlideshowLive` are already in the migrated model. Rust: use `IDesktopWallpaper` for both set and slideshow-off so the target monitor can be addressed per monitor (D-02; all monitors in Span/Duplicate); `SetPosition(DWPOS_FILL)` replaces the registry style/tile writes. `SystemParametersInfo` stays as the fallback (and `refresh.rs` already wraps it).
- **Pitfall: thumbnails can be WebP** (Theme Create accepts png, jpg, jpeg, tiff, webp; `portal.md` §5) and Windows does not set a WebP wallpaper without a codec [ASSUMED]; convert to PNG in `Cache/` with the `image` crate and set that path. Keep the converted file in Sucrose's cache and never in the library.
- **Pitfall: saving "the previous wallpaper".** Legacy skips saving when the current path is under the library; also skip when it is under Sucrose's own cache, or the second Use saves the first thumbnail as "the original".
- **Capability** `os_wallpaper` (Windows true; macOS "partial", Linux "partial" per the requirement row).

**DESK-11, keep awake without UAC.** Legacy: an "Awakening" helper holds a thread execution state, and `Power.cs` additionally runs an **elevated** `powercfg /requestsoverride PROCESS <WebView2/CefSharp exe> DISPLAY SYSTEM` when Stay Awake is OFF, because Chromium engines take their own process-wide display and system power request while a `<video>` plays and a thread execution state cannot revoke it. The override is HKLM, persistent, keyed by process name only (so the WebView2 entry affects every WebView2 host on the machine) and "should be cleared on uninstall" (comment in `Power.cs`) [VERIFIED]. Rust recommendation: (1) Stay Awake ON: a dedicated service thread calls `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)` while a wallpaper runs and is not paused, and clears it with `ES_CONTINUOUS` when the setting turns off or the wallpaper stops (the state is per thread, so the thread must stay alive); the thread exists only while the setting is on (D-008); capability `keep_awake` true on all three OSes. (2) Stay Awake OFF: do nothing by default. Do **not** carry over the machine-wide powercfg override unless a measurement shows the Rust CEF/WebView2 engines keep the display on (technical question 4); if it does, offer it only as an explicit elevated action through a typed verb and make the uninstaller remove exactly the overrides Sucrose wrote (record them under `HKLM\Software\Sucrose\PowerOverride`). This meets "avoiding UAC where possible".


### T6. SEC-01 — one shared HTTP client (Round A)

**State today.** The only HTTP in the product is `apps/sucrose/src/install.rs` (Microsoft prerequisite download): `ureq::Agent::config_builder().https_only(true).timeout_connect(15 s).timeout_per_read(30 s).timeout_global(30 min)`, a body `limit(MAX_INSTALLER_BYTES)`, a progress loop and an Authenticode check (`install.rs:360-409`). It sets no User-Agent and no root-certificate choice, so it sends `ureq/3.x` and trusts Mozilla's bundled roots [VERIFIED: ureq-3.5.2/src/tls/mod.rs:336-354, "This is the default value" on `WebPki`].

**Policy for `sucrose-http` (new crate, the only place that calls `ureq`):**
1. **Roots: `RootCerts::PlatformVerifier`.** Needs the `platform-verifier` feature of ureq (confirmed in its manifest). Reason: the live server certificate chains to a public root (Google Trust Services, issuer `C=US, O=Google Trust Services, CN=WE1`, valid to 2027-01-09 [VERIFIED: `openssl s_client` this session]), which Mozilla's list covers, but a user whose antivirus scans HTTPS (the maintainer's machine runs Kaspersky, see the cold-start note in project memory) has that scanner's root in the Windows store and **not** in Mozilla's list: with `WebPki` every Soferity call fails with an unknown issuer while the legacy app, which accepted any certificate, worked. Platform verification also honours company roots and revocation. `disable_verification` is never called; a test greps the workspace for it.
2. **Protocol versions.** rustls "implements TLS1.2 and TLS1.3" only [VERIFIED: rustls-0.23.47/README.md:41]; SSL2, SSL3, TLS 1.0 and 1.1 do not exist in this stack, so the SEC-01 clause holds structurally. Guard: a test that the lock file has no `native-tls`/`openssl` crate.
3. **User-Agent.** The live server rejects write calls whose User-Agent does not match `^Sucrose\/([\d.]+) \((?:Windows NT ([\d.]+); )?Wallpaper Engine\) SucroseWebKit$` (`Sucrose/Manage/Readonly.cs:49`, enforced in `CheckUploadTheme`, `CheckReport`, `CheckAnalytic` and the other write controllers) [VERIFIED]. The migrated default is `Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit` (`crates/sucrose-config/src/model.rs:21`), which matches. The client uses `General.UserAgent` when it matches that pattern and falls back to the default; a `+` build-metadata version (`26.12.3+1`) would not match, so never build the header from `CARGO_PKG_VERSION`; macOS and Linux omit the `Windows NT` group. Read endpoints answered 200 with the default `curl` agent as well [VERIFIED: curl this session], so only writes need it, but send it everywhere.
4. **Schemes and redirects.** `https_only(true)` in production (it also refuses a redirect to http), a small `max_redirects`, no cookies, no automatic proxy credentials. The Windows system proxy setting is not read by ureq [ASSUMED]; document that users behind a proxy need `HTTPS_PROXY`.
5. **Test seam (D-03).** The fake server is plain HTTP on 127.0.0.1, so the client has a constructor `Client::for_test(base_url)` behind a Cargo feature `test-support` that consumers enable only in `[dev-dependencies]`; production builds do not contain it, there is no app flag or setting, and a test checks that no `[dependencies]` entry enables the feature.
6. **Caps (live sizes measured this session).** `Kernel/Pattern` 1,061,791 bytes, `Store/src/Store.json` 577,622 bytes, `Kernel/Release` 22,232 bytes; HTTP/2; the live release packages are 297 to 357 MB each [VERIFIED: curl and the release JSON]. Suggested caps: JSON documents 16 MiB, per-card `SucroseInfo.json` 1 MiB, cover image 16 MiB, preview GIF 64 MiB, a theme file 1 GiB, update package 1 GiB (the current packages are ~340 MB and the Rust package ships CEF and mpv), upload 90 MiB (legacy client limit) under the server's 100 MiB `MaxFileSize`. Every caller passes its cap; the helper counts bytes read, not the declared `Content-Length`.
7. **Timeouts and retries.** connect 15 s, per-read 30 s, global per call class; GETs retry twice with backoff; POSTs of telemetry never retry inside the call (the module's own cadence retries).
8. **Server facts the client needs:** every write endpoint refuses the all-zero GUID and a missing or non-matching User-Agent (`Readonly.Guid = "00000000-0000-0000-0000-000000000000"`, Readonly.cs:39); uploads are `.zip` only, 3 per user per day (`SucroseUploadConst.MaxUploadThemeCount = 3`); the server stores the client IP and country code with uploads, reports and analytics.
9. **Store file integrity has no hash.** The file listing's `sha` is `SHA1("<size>")`, i.e. a hash of the size text, not of the content (`FileKernelController.cs:60,109,146`) [VERIFIED]. Do not treat it as an integrity check. Store themes are therefore untrusted downloads that include HTML and JavaScript: compare each file's size with the listing, validate the finished theme with the same rules as the library scan, and never run anything from it outside the engines (see Security Domain).


### T7. DESK-10 — the lock-screen spike (Round A, D-15 to D-19, most depth)

**What exists to build on.** The legacy design is documented in `docs/legacy/lock-screen.md` (read in full this session): a dummy `ICredentialProvider` (0 fields, 0 credentials, CLSID `{7C4B13B8-439D-4F18-A7F0-18DCEE32A001}`) so LogonUI loads the DLL; a worker finds the window of class `LogonUI Logon Window`, installs a thread-local `WH_GETMESSAGE` hook on its UI thread and, inside the hook, replaces `Image.Source` of the XAML elements `LockLogonImage` and `SwapLockLogonImage` with a `WriteableBitmap` (pixels through `IBufferByteAccess` `{905A0FEF-BC53-11DF-8C49-001E4FC686DA}`); fail-safe triggers and timings are in §4.3. The Windhawk mod does the same inside `LogonUI.exe` (`@include LogonUI.exe`, `LockApp.exe`, `windhawk.exe`) and uses `LockApp.exe` only to read the clock/date for its preview window, so the background work is LogonUI's alone; the credential-provider route reaches exactly that process [VERIFIED: mod source and README read this session].

**Three facts that change the plan.**
1. **No XAML in the Rust Windows bindings.** `windows` 0.62.2 has `Windows/UI/` with Accessibility, ApplicationSettings, Composition, Core, Input, Notifications, Popups, Shell, StartScreen, Text, UIAutomation, ViewManagement, WebUI, WindowManagement and **no `Xaml`** [VERIFIED: `ls windows-0.62.2/src/Windows/UI`, and no `UI_Xaml` feature in its Cargo.toml]. The OS ships the metadata: `C:\Windows\System32\WinMetadata\Windows.UI.Xaml.winmd` exists on the maintainer's machine alongside the other `Windows.*.winmd` files [VERIFIED: directory listing]. **Spike step S0:** generate bindings for the few types needed (`Window`, `VisualTreeHelper`, `FrameworkElement`, `Image`, `UIElement`, `Media.Imaging.WriteableBitmap`, `Media.ImageSource`, `Media.Stretch`, `Visibility`) with `windows-bindgen` against the OS metadata folder, or fall back to hand-written `windows::core::interface!` declarations with IIDs read from the winmd. Which of the two works is [ASSUMED] until tried; it is the first thing to try and the cheapest to abandon.
2. **The maintainer's Windows is build 10.0.26300.9974** [VERIFIED: `cmd.exe /c ver`]. The mod's own disclaimer says "Only tested on Windows 11 23H2 and 25H2" and tells users to keep another way to sign in available [VERIFIED: mod README]. 26300 is newer than 25H2 (build 26200 [ASSUMED]), so the XAML tree may differ. That is exactly what D-16 asks the spike to find out, and why the fail-safe (restore the original images; never crash) is part of the spike.
3. **Failure of the DLL can lock the user out.** A credential provider that crashes LogonUI repeatedly is a sign-in problem, not a lost wallpaper. The spike must be built so that it cannot do that, and the maintainer needs a written recovery path before the first lock.

**Spike layout.** `exp/LockScreen/Sucrose.LockScreenSpike/` (excluded from the workspace like the GPUI experiment; own `Cargo.toml`, own `.cargo/config.toml`), `crate-type = ["cdylib"]`, `+crt-static` so the DLL needs no VC++ redistributable inside LogonUI (the legacy DLL used the dynamic CRT and `lock-screen.md` §6 notes nothing installs it). Exports `DllGetClassObject`, `DllCanUnloadNow` (always `S_FALSE`, as legacy), `DllRegisterServer`, `DllUnregisterServer`. COM with `#[windows::core::implement(ICredentialProvider)]`: `ICredentialProvider` exists in `windows-0.62.2/src/Windows/Win32/UI/Shell/mod.rs:16121` (IID `0xd27c3481_5a1c_45b2_8aaa_c20ebbe8229e`) [VERIFIED]; the implement macro for it is [ASSUMED] to work. Registry keys exactly as legacy: `HKLM\SOFTWARE\Classes\CLSID\{CLSID}` with `InprocServer32` (default = DLL path, `ThreadingModel = Apartment`) and `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{CLSID}`. For the spike use a **new CLSID** so it cannot collide with a registered legacy DLL, and keep the production CLSID for Round F (a change after release is the "costly" part of D-15).

**What the spike proves, in two stages (cheapest first):**
- **S0, fallback API with no risk.** A tiny console program calls `Windows.System.UserProfile.LockScreen::SetImageFileAsync` (present in `windows-0.62.2/src/Windows/System/UserProfile/mod.rs:585`, feature `System_UserProfile`) with a PNG of a theme thumbnail; no admin, no DLL. Whether an unpackaged desktop process may call it, and whether Windows Spotlight or policy overrides the image, is [ASSUMED] until run. This tells Round F whether the D-16 fallback exists at all before anyone loads code into LogonUI.
- **S1, hook proof with synthetic frames.** The worker starts from `ICredentialProvider::SetUsageScenario` (called by LogonUI after the COM object exists, i.e. **not under the loader lock**), checks that the host image is `LogonUI.exe`, waits for the `LogonUI Logon Window`, installs the `WH_GETMESSAGE` hook on its UI thread, and in the hook replaces the image source with a `WriteableBitmap` filled with a generated animation (a moving gradient at 30 fps, 960×540). No decoder, no file input, so a failure can only be the hook or the XAML tree. Success = the animation is visible behind the lock clock for 10 s, the unlock works, and the fail-safe log lines exist.
- **S2, real video** only if S1 works: decode an MP4 with Media Foundation the way `crates/sucrose-engine-mf` does and the GIF with `sucrose-engine-gif`, in the same hook. Decoding inside LogonUI has the codec caveats of `lock-screen.md` §4.4.

**Safety design (all of it applies to the spike, not just to Round F):**
- Every `extern "system"` entry (COM methods, the hook procedure, the thread start) wraps its body in `std::panic::catch_unwind` and returns a benign value; no panic may cross the boundary (a panic in an `extern "system"` function aborts the host).
- The DLL does nothing unless a config file in an admin-only folder says `enabled` and a `valid_until` timestamp is in the future (the spike's dead-man timer: 30 minutes after install, then it is inert). The host-image check and the "fail-safe restores the original image" rules from `lock-screen.md` §4.3 are carried over.
- Install from an **elevated terminal** the maintainer opens: `cargo xtask lockscreen-spike install|uninstall` (xtask, no PowerShell script) copies the DLL into `C:\Program Files\Sucrose\LockScreenSpike\` and calls its `DllRegisterServer`; `uninstall` calls `DllUnregisterServer` and deletes the folder. The DLL writes only under `%ProgramData%\Sucrose\LockScreenSpike\`, created by the installer with an admin-and-SYSTEM-only ACL (D-17: no SYSTEM writes into user-writable folders).
- **First run in Windows Sandbox or a VM, not on the maintainer's PC.** Whether Windows Sandbox shows a LogonUI lock screen at all is [ASSUMED] unknown; a Hyper-V VM is the surer route (Windows 11 Education supports Hyper-V [ASSUMED]). The real PC is used only for S0 and, with the maintainer's explicit consent after a clean VM run, for S1.
- **Recovery runbook** printed by the installer and written in the checkpoint: create a restore point first; if sign-in breaks, boot to the Windows Recovery Environment, open Command Prompt, load the offline software hive (`reg load HKLM\OFFSOFT C:\Windows\System32\config\SOFTWARE`) and delete the two registry keys of the spike's CLSID. That third-party credential providers are not loaded in Safe Mode is [ASSUMED]; do not rely on it.
- The maintainer's step is one lock (Win + L) and one unlock; nothing else needs the machine.

**Outcome handling (D-16).** Write the result into `docs/DECISIONS.md` (new entry: mechanism, tested Windows build, S0/S1/S2 results). Works: Round F builds `crates/sucrose-lockscreen` from the spike. Does not work on build 26300 but works on a 23H2/25H2 VM: record the supported builds and report live playback unsupported elsewhere through a capability (never faked, D-002). Does not work anywhere: Round F ships the still-image path only (S0), with the UI-SPEC "Unsupported live playback" wording.


### T8. Store — STOR-01..05, FMT-05 (Round B)

**The live server, read this session** (D-03 allows real reads): `GET /v8/Kernel/Pattern` 200, 1,061,791 bytes, HTTP/2, 0.35 s; `GET /Store/src/Store.json` 200, 577,622 bytes; `GET /v8/Kernel/Release` 200, 22,232 bytes, six releases [VERIFIED: curl]. Pattern content: 65 categories, 3,230 wallpapers, 1,569 flagged `Adult` (48.6%), every wallpaper has exactly the keys `Adult, Cover, Live, Pattern, Size, Source`; `Size` max 513,832,918 bytes, median 35,600,878, 99th percentile 119,249,460, none zero [VERIFIED: parsed this session]. `Source` looks like `src/<Category>`, `Cover` like `thumbnail.jpg`, `Live` like `preview.gif`; the theme lives at `<Source>/<Key>`. The file listing `GET /v8/Kernel/File/Store/<Source>/<Key>` returns a JSON array of `{name, path, sha, size, url, download_url, direct_download_url, type}` where `path` starts with `Store/` [VERIFIED: one live call]. The server computes `Pattern.json` on every request from `Store.json` plus each theme's `SucroseInfo.json` (`PatternKernelController.cs`): the `Pattern` field is the lowercased, punctuation-free, de-duplicated words of title, description and tags, and `Size` is the folder size.

**Behavior to port (all from `formats.md` §4 and `portal.md` §3, unchanged unless noted):**
- Stage: Broken when the host does not resolve or the network is unreachable, Unknown for an HTTP or parse failure (D-37: Soferity only; the legacy 8-host DNS probe is dropped). Implement "does not resolve" with `std::net::ToSocketAddrs` on `sucrose.soferity.com:443`, "unreachable" from the connect error kind; keep the classification in a pure `classify(error) -> Stage` function with tests.
- Read order: try `Pattern` first; if it downloads and parses, display it instead of `Store.json` (`StorePage.xaml.cs:63`). Cache both under `Cache\Store\Store.json` and `Pattern.json`, re-fetch when older than `StoreDuration` hours (1 to 24, default 3) by file mtime or when invalid.
- Per card: `Cache\Store\<CategoryKey>\<sanitized key>\` holds `SucroseInfo.json` and the cover; expiry looks at the **directory** mtime; the GIF preview cache is `Cache\Store\Temporary` with the same TTL. Keep these paths (FMT-05: the C# app reading the same `%AppData%\Sucrose\Cache` must still work).
- Categories: "All" first, the rest sorted by localized name; a category is hidden when it has no wallpapers or every wallpaper in it is adult while `StoreAdult` is off (default **on**, D-024). Search: split the query on spaces after removing punctuation, score = number of query words contained in the wallpaper's `Pattern` (else the lowercased key), order by score, respect the category; a search change resets to page 1 (`FullStorePage.xaml.cs:242-299`). Page size `StorePagination` (default 30, 1..100).
- Install: pick a 25-character random alphanumeric folder name unused in the library; download recursively (the listing has `dir` entries) into `Cache\Store\Temporary\<key>`; progress by bytes when `Size` > 0, else per file; copy into the library; write the marker; if `StoreStart` is on and the wallpaper is not closed or paused, apply it where Use would put it (D-38; `placement.rs` `plan_targets`). The card is installable only when `Info.AppVersion` <= `version::app_version()`; an incompatible card opens the update flow (Round E; until then an info toast).
- **Marker (D-39).** The legacy marker is an empty file and the C# app only checks that it exists. Write JSON `{"Category", "Key", "Source", "Version", "InstalledAt"}` (ISO-8601 UTC) written **last**, atomically (temp name + rename); reading an empty or unparsable marker must stay valid ("legacy marker"). Do not copy into the library directly: copy into `<library>/<key>.tmp`, rename to `<key>` when complete, and make the library scan ignore `*.tmp`, otherwise a half-copied theme appears in the library or is deleted as corrupt (`DeleteCorrupt`).
- **Integrity.** The listing's `sha` is `SHA1("<size>")` (T6 item 9), so the only checks are the listing's `size` per file and the library validity rules after the copy. Treat store themes as untrusted.
- **Report (STOR-05).** `GET /v8/Optional/Report/Check/{guid}`, then `POST /v8/Optional/Report/{guid}` with JSON properties exactly `AppVersion`, `ContactEmail`, `WallpaperTitle`, `RelatedCategory`, `WallpaperVersion`, `WallpaperLocation`, `DescriptionMessage`, `WallpaperAppVersion`, all required [VERIFIED: `Model/Version8/ReportOptionalData.cs`]; server limits `AppVersion` 15, `ContactEmail` 250, `WallpaperTitle` 100, `RelatedCategory` 100, `WallpaperVersion` 15, `WallpaperLocation` 200, `DescriptionMessage` 2,500, `WallpaperAppVersion` 15 (`ReportOptionalController.cs`). The legacy dialog puts the **reason** in `RelatedCategory` (the `ReportThemeType` tag), the last segment of `Source` plus `/<key>` in `WallpaperLocation`, the theme's `Info.Version` and `Info.AppVersion` in the two version fields (`ThemeReport.xaml.cs:251-255`) [VERIFIED]. Both calls need the identity GUID (the MD5-GUID) and the User-Agent of T6; the all-zero GUID is refused.
- **Download and Search telemetry (SVC-06 partial).** `POST /v8/Telemetry/Download/{guid}` with `AppVersion, WallpaperTitle, WallpaperVersion, WallpaperLocation, WallpaperAppVersion` before an install; `POST /v8/Telemetry/Search/{guid}` with `QueryText, ActivePage, AppVersion`. Both only when `TelemetryData` is on. The Search post carries the **raw text the user typed** (see Open Questions for the Maintainer, question 5).
- **Preview GIF memory (discretion).** Reuse the bounded cache and the `atlas::release_image` rule of `docs/GPUI.md` (hover previews, UI-07): the store card preview is the same kind of multi-frame image, loaded on hover only, released when the hover ends or the page changes; the preview cache folder follows the TTL above.
- **Cache TTL and per-card layout (discretion).** As above; `StoreDuration` is read when each fetch decides, not cached in the client.


### T9. Theme authoring — THEM-01..05, FMT-04, LIB-05, LIB-07 (Round C)

**Create (`portal.md` §5).** Six type tiles. Common fields and limits: Title ≤ 50, Description ≤ 500, Author ≤ 50 (prefilled from the OS user name), Contact ≤ 250 (URL or e-mail; the legacy prefill is a random `<user>@example.com`, which should not be copied), Tags 1 to 5 of 1 to 20 characters (≤ 104 characters in total), Arguments ≤ 250 (Application only). Source rules: Gif a `.gif`; Video one of mp4, avi, mov, mkv, ogv, flv, wmv, hevc, webm, mpeg, mpeg1, mpeg2, mpeg4; Url a URL; YouTube a YouTube URL; Web an html, htm, shtml, xhtml or xml file (**the whole parent folder is copied**); Application an exe or msi (whole folder copied). Output folder `Library\<25 random alphanumeric>` with `s_<source>` (Gif, Video), `t_<thumbnail>`, `p_<preview>`, defaults `Thumbnail.jpg` and `Preview.gif` when none is picked, and `SucroseInfo.json` with `Version 1.0.0.0` and `AppVersion` = the running app's version. `crates/sucrose-core/src/theme.rs` already has `SucroseInfo`, `parse_info`, `write_info`, `ThemeRejection`, `WallpaperType::{from_legacy_int, from_legacy_name}`: the author module builds on them and the same limits become one `validate_fields` function used by Create, Edit and the archive validator.

**Folder guard size limit (D-25) — answer.** Evidence: the live store holds 3,230 themes whose largest is 513,832,918 bytes (490 MiB), 99th percentile 119,249,460 bytes (114 MiB), median 35.6 MB [VERIFIED: Pattern parsed this session]; the 20 Showcase themes of the legacy installer are at most 11,263,752 bytes and 45 files, all Web or YouTube [VERIFIED: `du`/`find` this session]; the publish limit is 90 MiB (`ThemeShare`, server `MaxFileSize` 100 MiB). Recommended limits: **warn above 512 MiB (536,870,912 bytes) or 2,000 files** (higher than the largest store theme, so a legitimate theme never triggers it; publishing is impossible above 90 MiB and the dialog says so as a note, not a refusal), **refuse above 2 GiB (2,147,483,648 bytes) or 20,000 files**, never follow junctions or symlinks, count with an early exit as soon as a limit is passed (so a drive root answers at once), and keep the name-based refusals (drive roots, profile root, Desktop, Documents, Downloads, Program Files, Windows) from D-25. The 512 MiB and 2 GiB size numbers are evidence-based; the file counts are [ASSUMED] and should be adjusted if a real Web theme needs more (measure the files of the largest store Web theme through its listing). Replace the UI-SPEC's "default threshold 500 MB" with these values.

**Edit.** Per-language title/description for the 25 codes, upper-case keys in `Localization`, both inner fields required (formats.md §3); Save increments `Info.Version` and rewrites `SucroseInfo.json`. The language list is `sucrose_core::language`.

**Delete (D-27).** `move_to_trash` (`crates/sucrose-platform/src/trash.rs`, runs COM so on a worker thread); selected-and-running themes cannot be deleted; also remove the theme's `Properties` copies (as for corrupt themes, Phase 3 D-09). Clear Library (D-30) is the same call per theme after one confirmation.

**Import and FMT-04 (`formats.md` §3 "Check order").** One pure `validate_archive(path, app_version) -> CompatibilityType` returning the first failure in this order: NotFound; Access/Locked; extension is `.zip` (legacy is case-sensitive); the `50 4B 03 04` magic (ZipType); the first entry must not end with `/` (Folder); InfoFile present; EmptyInfo/InvalidInfo; Title 1..50, Description 1..500, Author 1..50, Contact 1..250 and a valid URL or mail (InvalidContact); Tags 1..5 each 1..20 (Tags, InvalidTags); Arguments ≤ 250; Localization entries; Thumbnail and Preview present; AppVersion not greater than the app; Type below the type count; Source rules per type; `SucroseProperties.json` and `SucroseCompatible.json` rules (`PropertyListener` contains `{0}` and `{1}`, every compatible template contains `{0}`); any exception UnforeseenConsequences. The enum, in the legacy declaration order [VERIFIED: `src/Shared/Sucrose.Shared.Dependency/Enum/CompatibilityType.cs`]: `Pass, Tags, Type, Title, Access, Author, Folder, Locked, Source, Contact, Encrypt, Preview, ZipType, InfoFile, LoopMode, NotFound, Arguments, EmptyInfo, Extension, ThemeType, Thumbnail, AppVersion, InvalidUrl, SystemBios, SystemDate, Description, InvalidFile, InvalidInfo, InvalidTags, ShuffleMode, StretchMode, SystemAudio, SystemTheme, TriggerTime, VolumeLevel, Localization, PropertyList, SystemMemory, SystemBattery, SystemGraphic, SystemNetwork, SystemStorage, InvalidContact, EmptyCompatible, EmptyProperties, SystemProcessor, InvalidExtension, PropertyListener, InvalidCompatible, InvalidProperties, SystemMotherboard, PropertyLocalization, UnforeseenConsequences` (53 values, matching the UI-SPEC's 53 texts). The three extension lists "unclear" in `formats.md` (Web, Video, Application `ExtensionType`) come from the Skylark package; use the lists the Create dialog accepts (above) and add fixtures for each. **New safety rules (not in the legacy code, so not CompatibilityType values):** reject entry names with `..`, a drive or a leading separator (zip slip), cap the entry count (suggested 20,000) and the total uncompressed size (suggested 4 GiB) and the compression ratio, never extract links; extract into `<library>/<key>.tmp` and rename when complete. Export is `ZipFile.CreateFromDirectory(SmallestSize, includeBaseDirectory:false)` equivalent: files at the zip root, deflate (the `zip` crate with `deflate-flate2`).

**Publish (THEM-05).** Steps and limits (`ThemeShare`): blocked for premium themes (`SucrosePremium.json`) and store themes (`SucroseStore.json`, now with content, D-39); `GET /v8/Optional/Upload/Theme/Check/{guid}` (daily limit: 3 uploads per user per day, `SucroseUploadConst.MaxUploadThemeCount`); compress to a temp file; size ≤ 90 MiB; the archive check above; `POST /v8/Optional/Upload/Theme/{guid}/{category}/{appVersion}`, multipart field `file`, `application/zip`; category 1..100 characters, appVersion 1..15 characters; only `.zip` accepted [VERIFIED: `UploadOptionalController.cs`, `Readonly.cs`]. Build the multipart body by hand in `sucrose-http` (one part, a known boundary, streaming from the file with progress); do not enable ureq's `multipart` feature (it pulls `mime_guess` and `getrandom` for one field). Tests use the fixture server; the one real upload is a maintainer-approved checkpoint step (D-03). The "Copy Link" action is hidden in the legacy app; not ported.

**Preview generation (D-26).** Video: a short, small GIF. Design: decode about 3 s starting 20% into the file at 8 to 10 frames per second, scaled to 320 px wide, with `sucrose-engine-mf` (Media Foundation source reader; confirm whether it exposes a seek-and-read call, else add a small `grab_frames`), encode with `image::codecs::gif::GifEncoder` (the `gif` feature includes the encoder; no ffmpeg), cap the output at about 1.5 MB by lowering the frame count and the colour quality, on a background thread with a cancel flag. GIF themes: a downscaled copy with the same encoder. Other types: embedded `Preview.gif`. The sizes are [ASSUMED] targets; measure on the Showcase and a sample video. Where `image`'s GIF encoder is too slow, a quantised palette per file (one global palette) is the first lever.
**Thumbnail (THEM-01).** Windows: `IShellItemImageFactory::GetImage` (`windows-0.62.2/.../UI/Shell/mod.rs:38662`) on a COM thread, then PNG/JPEG through `image`; the legacy used `ShellObject.Thumbnail` and JPEG-encoded it. Capability `shell_thumbnail`; elsewhere the first video frame through the engine (ffmpeg-free).

**LIB-05 card menu.** Legacy items: Review, Use (suffix " (Selected)", " (Incompatible)", " (Closed)" or " (Paused)"), Customize (existing action, D-19 of Phase 4), Add to Cycle / Remove from Cycle (only while cycling is on; edits `Cycling.Exclusion`), Find (open the folder in the shell), Share, Delete, Edit; the dead "Preview" item and "Copy Link" are not ported. Lock Screen joins in Round F. The service owns `Exclusion` writes (`SettingChange`).

**LIB-07 drop.** From `portal.md` §2: one non-zip file: `.url` → read the `URL=` line and open Create prefilled; a gif/video/web/app extension → Create prefilled with the file; archives → validate then import into `Library\<25 alnum>` and show the import result list; dropped text that is a URL → Create with that URL (a YouTube URL selects YouTube, any other Url). GPUI delivers file drops (`ExternalPaths`) on the Windows platform (`RegisterDragDrop` is mentioned in `docs/GPUI.md`'s window-close notes); dropped **text or a URL from a browser** is [ASSUMED] not delivered: spike it first in Round C, and if it is not, the URL part of LIB-07 is satisfied by pasting a URL into the Create dialog and by the `.url` file drop, and the gap goes into `docs/FEATURES.md`.


### T10. Services — SVC-01, SVC-02, SVC-05..08 (Round D; TRAY-02 Change Wallpaper; UI-04 System and Other rows)

**SVC-01 cycling — legacy semantics read from source** (`Sucrose.Shared.Engine/Helper/Cycyling.cs`, `Sucrose.Shared.Space/Helper/Cycyling.cs`) [VERIFIED]: a 10 s timer adds 10 to `PassingTime` (written to `Cycling.json` every 10 s; the Rust app keeps it in memory, D-21) and, when `Check()` holds, calls `Change()`. `Check`: cycling on, the library minus `Exclusion` has more than one theme (or exactly one that is not the selected one), `PassingTime >= TransitionTime`, and at least one other theme with a readable `SucroseInfo.json` and `AppVersion` <= the app. `Change` does nothing while the wallpaper is closed or paused; the candidate list is the library **in the library's sort order** (`SSSHS.Theme`, i.e. `LibrarySortMode`/`LibrarySortKind`, not alphabetical), minus excluded themes except the selected one; Random takes the other themes in random order and the first valid one; Sequential takes the next index with wrap-around and never the current theme. Defaults: `Active` false, `TransitionTime` 1800 s (range 10..99999), `TransitionType` Random (`portal.md` §5). Rust: a pure `next_assignments(...)` in `apps/sucrose/src/cycling.rs` implementing D-20 (own order per monitor, all the same, target only; in Random two monitors get the same theme only when nothing else is left; shared exclusion list; disabled and explained in Span and Duplicate), one timer, paused by the governor and resumed with the remaining time (D-21), a module in `modules.rs` that does not exist while `Active` is false. The scope key is new in `Setting/Sucrose.json` (additive; old builds ignore it); the tray "Change Wallpaper" calls the same function.

**SVC-02 Discord.** Legacy: a 5 s timer checks `DiscordConnect` and whether `Discord.exe` or `DiscordPTB.exe` runs, initialises the client, sets the presence once, clears it otherwise; `DiscordRefreshConnect` re-sets it every `DiscordRefreshDelay` seconds (60..3600, default 60) (`services.md` §3). Presence: details "Wallpaper Engine", status display = details, a random `StatementText0..48` as state, start timestamp = app start, buttons Browse (`https://github.com/Taiizor/Sucrose`) and Download (`https://apps.microsoft.com/detail/XP8JGPBHTJGLCQ?launch=true&mode=full`), large image key `logo-3840x3840`, random large/small image and text keys (`Discord.xaml`, 100 keys, language-neutral). The application id is `DiscordApplicationIdentity` in `src/Library/Sucrose.Memory/Manage/Readonly/Hook.cs` (a public id; read it there, do not copy it into research). Rust: the `discord-rich-presence` client (`StatusDisplayType`, buttons and assets supported [VERIFIED: activity.rs]). **Detection (discretion): do not poll process names.** The client connects through the pipes `\\?\pipe\discord-ipc-0..9` that every Discord build (stable, PTB, **Canary**) creates (`ipc_windows.rs:40`), so a failed connect means "not running" and a successful one means "running", Canary included, with no list of exe names to keep up to date; poll the connect every 5 s (legacy cadence) while disconnected and back off to 30 s after a minute of failures. The module (`discord.rs`) exists only while `DiscordConnect` is on (D-008), never sends the theme name (D-34), and the ROADMAP success criterion 4 wording is corrected to "Discord Rich Presence shows Sucrose" (D-34; the orchestrator edits `.planning/ROADMAP.md`).

**SVC-05 and SVC-06 crash reports and telemetry — what the live server requires** (all from the v8 controllers; field names are the PascalCase `JsonProperty` names):
- `POST /v8/Exception/Throw/{guid}`: required non-empty `AppName` (≤100), **`UserName` (≤250)**, `AppVersion` (≤15), `Exception` (an object, ≤50,000 characters as text), `CultureCode` (≤2), `CultureName` (≤10), `DeviceModel` (≤250), `AppFramework` (≤25), `CultureDisplay` (≤100), `AppArchitecture` (≤10), `OperatingSystem` (≤50), `ManufacturerBrand` (≤250), `ProcessArchitecture` (≤10), `OperatingSystemBuild` (≤25), `ProcessorArchitecture` (≤10), `OperatingSystemArchitecture` (≤25) [VERIFIED: `ThrowExceptionController.cs`]. A Rust build has no .NET framework: send a fixed string for `AppFramework` (for example `Rust`).
- `POST /v8/Telemetry/Analytic/{guid}`: about 100 fields, **all** the string fields non-empty, including `UserName`, `UserIdentifier` (≤100), `UserIdentifying` (≤100) and `LibraryLocation` (≤4,096); numeric ranges are checked (`StoreDuration` 1..24, `StorePagination` and `LibraryPagination` 1..100, `WallpaperVolume` 0..100, `BackgroundOpacity` 0..100, `AdvertisingDelay` 30..720, `CyclingTransitionTime` 1..99999, `VolumeSilentSensitivity` 1..10, `DeveloperPort` 0..65535) and `CultureCode` must be at most 2 characters [VERIFIED: `AnalyticTelemetryController.cs`]. **This contradicts D-32** (see Open Questions for the Maintainer, question 1). The payload model is `Model/Version8/AnalyticTelemetryData.cs`; `AdvertisingDelay` and the Donate fields have no Rust setting (the legacy Donate page is unreachable): send the legacy defaults.
- `POST /v8/Telemetry/Online/{guid}` `{AppVersion, Time}` (first post at start with `Time = 1`, then every random 120..150 s with `Time` = the interval in seconds); `Update` `{AppVersion, UpdateAutoType}`; `Download` and `Search` as in T8.
- Identity: the `{guid}` is the MD5-GUID of `UserName-Model-SID` (`Space/Helper/User.cs`, `Unique.cs`); D-018 defines the macOS and Linux inputs. `md-5` is already in the lock file (a dependency of something else); if `sucrose-core` uses it directly, add it explicitly.
- **Rules that follow from the server:** the Analytic post is retried every 10 minutes until the first success in the legacy app; if the server keeps answering 4xx (for example 422 because of an empty required field) that is an infinite loop, so stop after 3 rejections and log once; retry network errors and 5xx only. The exception post must not be attempted when `ExceptionData` is off, and nothing is **written** either (legacy wrote `Cache\Report\<Id>.json` regardless of the opt-out, `services.md` §4); the report file is written, uploaded and deleted by the same module, and unparsable files are deleted as the legacy did.
- **Crash dialog (D-31).** The Portal and the editor install a panic hook that writes the report (when `ExceptionData` is on) and opens the dialog of the UI-SPEC; a service crash is noticed at the next start by a marker file in the data folder (written at start, removed on clean exit) and shown as a notice; renderer crashes keep the existing restart budget (`supervisor.rs`, 3 per 60 s per monitor).

**SVC-07 logs.** Bundle (`services.md` §3, `portal.md` §4 System): a zip of the `Log` folder and the settings, **excluding `Objectionable.json`** (it does not exist in Rust since D-020; keep the exclusion by name anyway). The settings file holds the library path and the log lines hold file paths that contain the Windows user name: add a redaction pass for the bundle copy (replace the user-profile prefix with `%USERPROFILE%`) and tell the user in the dialog; this is a recommendation beyond parity. Clear Logs: do not delete the file the logger has open (truncate or skip it). Default file name `sucrose_log_yyyyMMdd_HHmmss.zip` (tray item).

**SVC-08 backup, restore, reset, clear.** Backup (D-28) = one zip with `Setting/Sucrose.json` and `Properties/`. Restore accepts that zip or a C# backup folder of `*.json` converted by `sucrose_config::migrate` (`migrate(legacy_setting_dir, legacy_root)`, `migrate.rs:125`). The service is the only settings writer, so restore and reset run in the service through `Store::update`/`write_atomic` and then tell the Portal; the legacy `Import`/`Export`/`Reset` commands killed every Sucrose process and relaunched, which the Rust app must not do. Guards: the zip-slip and size rules of T9, refuse a file whose `Version` is newer than `SETTINGS_VERSION` (the store already "reads but never overwrites" such a file, `store.rs` `NewerVersion`). **Reset (D-29):** write `Settings::default()` through the store; the previous content stays in `Sucrose.json.bak`; "marks the migration as done" needs no extra marker because the store migrates only when neither `Sucrose.json` nor `Sucrose.json.bak` is a good file (`store.rs:87-143`), and after a reset both exist [VERIFIED]. **Clear:** Cache (not the web data, which is outside `Cache`, Phase 4 D-35), Store (`Cache\Store`), Library (every theme to the bin after one confirmation; stop and unselect the running one first), Logs. Show sizes computed on a background thread when the page opens (the legacy page refreshed them every 3 s; no polling here, D-011).


### T11. Updates, installer, uninstaller, signing — SVC-03, SVC-04 (Round E)

**What the live release feed looks like** (read this session). `GET /v8/Kernel/Release` returns six releases; the newest, `v26.11.22.0` (not a pre-release), has six assets: `Sucrose_Bundle_.NET_Framework_4.8_<ARM64|x86|x64>_26.11.22.0.<exe|7z>`, each about 300 to 357 MB; every older release has the same six names [VERIFIED: parsed this session]. The list is built by the server from **every file in the release's folder** (`ReleaseKernelController.cs`: `Directory.EnumerateFiles(ReleasePath, "*.*", TopDirectoryOnly)`), ordered by file system order, so any extra file such as a signature becomes an asset too.

**D-06 — the C# updater's rules, answered** (`src/Update/Sucrose.Update/View/MainWindow.xaml.cs`, `Skylark/Helper/Versionly.cs`) [VERIFIED]:
1. **Release choice.** `Release` channel takes the first non-prerelease of the list, `PreRelease` the first entry (`services.md` §8).
2. **Version parse and compare.** `Latest = Versionly.Clear(Release.TagName)` is `new Version(Regex.Replace(Value, "[^0-9.]", ""))` (Versionly.cs:38-41): **every character that is not a digit or a dot is removed**, so `v26.12.3.1` becomes `26.12.3.1` but a tag `v26.12.3.1-rc1` becomes `26.12.3.11`, and a tag with fewer than two numeric parts throws. The compare is `Latest.CompareTo(Current)` and the update proceeds only when it is greater (`Versionly.Compare`, Versionly.cs:95-102). `System.Version` treats a missing component as -1, so `26.12.3` is **less than** `26.12.3.0`. Therefore the tag must carry **four numeric components** and no digits in any suffix: D-029's `26.12.3+1` is published as tag `v26.12.3.1` and every asset name uses `26.12.3.1` (the current C# version is `26.11.22.0`; `26.11.22.1` is already greater).
3. **Asset match.** For each asset the updater builds `"{AppName}_{Bundle}_{Framework}_{Architecture}_{Latest}{Extension}"` with `AppName = "Sucrose"`, `Bundle = "Bundle"`, the framework description of the **updater's own build** (`.NET_11.0` for the net11 build), `Architecture` one of `x64`, `x86`, `ARM64` (`ArchitectureType`), `Latest` the cleaned version and the extension `.exe` (Executable, the default) or `.7z` (Compressed) from `ExtensionType`, and accepts the first asset whose name **`Contains`** that string (MainWindow.xaml.cs:517-523). If none matches it repeats with the fallback framework `.NET_Framework_4.8` (`SUMI.DefaultFrameworkType`, lines 538-544).
4. **Consequence for naming.** The fallback is the one every C# build has and the **only framework token any published release uses today**; the `.NET_11.0` token is matched only by net11 updater builds. See Open Questions for the Maintainer, question 4.
5. **Signature asset names are dangerous.** Because the match is `Contains` over a list in file-system order, an asset named `<installer-name>.exe.sig` or `<installer-name>.exe-sig` **contains** the installer name and could be downloaded and run as the installer. A name is safe only when it does not contain `<prefix>_<version><ext>`: use one `Sucrose_Bundle_<arch>_<version>.sig` per architecture and version covering both the `.exe` and the `.7z` digests (it contains neither `…_<version>.exe` nor `…_<version>.7z`).
6. **7z form.** `CheckArchive` reads 7 bytes and requires `37 7A BC AF 27 1C 00` (`src/Shared/Sucrose.Shared.SevenZip/Helper/`, method `CheckArchive`, array `ZipHeader`); the archive is extracted into the cache folder and **the installer to run is the archive's file name with the extension changed to `.exe`** (`SSSHE.Change(Bundle, ".exe")`), so the 7z must contain `Sucrose_Bundle_<framework>_<arch>_<version>.exe` at its root. Both forms run the installer with `/s` only for `CompleteSilent` (Normal window style, waited for) and the installer must accept `-s`, `/s`, `-silent`, `/silent` (D-06).
7. **No verification, no resume.** The C# updater checks nothing but the 7z header and opens the raw asset URL on "Try Again". The first hop from C# to Rust therefore rests on TLS and the Soferity server alone; the only protection that can exist on that hop is the installer's own Authenticode signature, which matters only once D-14 gives a trusted certificate (threat model entry).
8. **Process names.** The C# updater launches the installer while `Sucrose.Update.exe` still waits for it; the installer must close C# processes by **image path under `%LocalAppData%\Sucrose`**, not by "name contains Sucrose" like the legacy Bundle, because the Rust installer's own file name starts with `Sucrose`.

**D-11/D-12 signature format (proposal for the `docs/DECISIONS.md` entry).** A `.sig` file (JSON): `{"v":1,"key":"active|backup","version":"26.12.3.1","assets":[{"name":"…","size":N,"sha256":"hex"}],"sig":"base64"}` where `sig` is Ed25519 over the bytes of `"sucrose-update-v1\n" + version + "\n" + name + "\n" + size + "\n" + sha256` for each asset, so the signature binds the name, version, size and digest and a valid old package cannot be replayed as a newer one. Verification streams: SHA-256 is computed while downloading, the Ed25519 check runs over the short message. The updater embeds two 32-byte public keys (active and backup, D-12) and accepts either; a package signed by the backup key carries the new key pair inside the new version. Rollback: the updater accepts only a version greater than the running one and equal to the signed `version`. Authenticode (D-11): if the file has a signature Windows trusts, the signer's common name must equal the expected publisher; an untrusted (self-signed) or absent signature is not an error because Ed25519 is the anchor. `os_windows/trust.rs` is **pinned to `Microsoft Corporation` and a Microsoft root** (its header comment), so it needs an `ExpectedSigner { common_name, microsoft_root }` parameter (the Microsoft behavior stays the default for the prerequisite installer).

**Updater behavior to port** (`services.md` §8, `portal.md` §4 Other): channels, `Auto` + `AutoType` (Visible, Sometimes Visible = `SemiSilent` default, Update Invisible, Completely Invisible), check at service start when `Auto` is on, `Update.Time` saved at each check, `Update.State` true while downloading, `ExtensionType` visible, `ModuleType` kept but hidden (D-13), bandwidth limit `LimitValue` × `LimitType` (only Megabyte and above selectable; default 500 Megabyte; the legacy row initialised the type from `Backgroundog.DownloadType`, a bug the Rust row avoids by binding `Update.LimitType`), stall watchdog (no progress for 5 s cancels), resumable download (`Range`; the server file route is `Release/<tag>/<name>`, whether it answers `Range` is [ASSUMED]: test against the live server before promising resume). Package cap 1 GiB (T6).

**Package, installer and layout (D-04, D-07, D-09).** `cargo xtask package` builds per architecture (D-027) a payload archive plus a manifest (`files.json`: path, size, SHA-256 of every file) and appends both to the setup stub as a PE overlay with a trailer (magic, payload length, manifest digest); sign **after** appending (the Authenticode hash covers bytes before the certificate table, which includes the overlay [ASSUMED]); then compute the Ed25519 `.sig` over the final signed bytes. Install layout: Rust files directly under `%LocalAppData%\Sucrose` next to the C# subfolders being removed (C# folder names, verified by listing: `Sucrose.Backgroundog, Sucrose.Commandog, Sucrose.Launcher, Sucrose.Live.Aurora, Sucrose.Live.CefSharp, Sucrose.Live.MpvPlayer, Sucrose.Live.Nebula, Sucrose.Live.Vexana, Sucrose.Live.VlcPlayer, Sucrose.Live.WebView, Sucrose.Live.Xavier, Sucrose.Portal, Sucrose.Property, Sucrose.Reportdog, Sucrose.Runtime, Sucrose.Undo, Sucrose.Update, Sucrose.Watchdog` [VERIFIED: `ls`]; the legacy `Native` folder only exists on the unmerged lock-screen branch). Steps: extract to a staging folder beside the install, verify every file hash, then swap: stop processes by image path, rename the old program folders to `<name>.old-<id>`, move the staged files in, start, delete `*.old-*` after the new set starts, restore them on any failure (D-09). The data folder `%AppData%\Sucrose` is not touched. Startup entry conversion (D-05): read the three C# entries (HKCU Run value `Sucrose`, task `\Sucrose\Autorun for Sucrose`, the C# Launcher token in `Userinit`), remove the one present and write the Rust entry in the same mode through the T4 functions; **only the `Userinit` case needs UAC**, and only when the unprivileged read shows a C# token. Shortcuts `Sucrose Wallpaper Engine.lnk` on the Desktop and in the Start Menu through `IShellLink` (windows crate, `Win32_UI_Shell`, `Win32_System_Com`), and the Uninstall key `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose` with the legacy values (`DisplayName`, `DisplayVersion`, `Publisher` ("Taiizor"), `InstallLocation`, `UninstallString`, `QuietUninstallString` = quoted setup path plus `-s`, `DisplayIcon`, `EstimatedSize`, `NoModify`, `NoRepair`, `URLInfoAbout`, `URLUpdateInfo`, `Contact`, `BundleVersion`) [VERIFIED: `services.md` §9]. The setup stub carries a version resource and manifest through `embed-resource` (already locked).

**Uninstaller (D-10).** The setup exe in uninstall mode cannot delete itself while it runs from the install folder: copy itself to `%TEMP%` and relaunch from there with the install path, then delete the folder. The temp copy's own removal is a technical question (5). Order: kill by image path, show desktop icons if hidden (T5), remove the startup entries (T4 `remove_all_startup_entries`), remove GPU-preference values whose name starts with the install folder from `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` (the key constant is `PREFERENCES_SUBKEY`, `os_windows/gpu.rs:26`) [VERIFIED], run the elevated lock-screen unregistration if the provider key exists (Round F adds the step), delete shortcuts and the Uninstall key, delete the install folder, and for "Yes" the data folder and `%ProgramData%\Sucrose\LockScreen`. The quiet form (`-s`) keeps the data like "No".

**Windows Sandbox trials (D-08, discretion).** `cargo xtask sandbox <trial>` writes a `.wsb` (XML: `MappedFolders`, `LogonCommand`, `Networking`, `VGpu`, optional `MemoryInMB`; the format works on Windows 10 build 18342 and Windows 11) [CITED: learn.microsoft.com Windows Sandbox configure using a .wsb file], maps a read-only folder with the packages and a generated command file, and opens nothing itself (the maintainer double-clicks it, D-08). The C# package comes from the live release (download it with `sucrose-http` into the mapped folder after checking its size against the release list). The three trials: install C# then Rust (`/s` and windowed), migrate a seeded `%AppData%\Sucrose` of the Sandbox, uninstall (windowed and `-s`). The **update** trial cannot use the real server (publishing is the maintainer's release decision, D-06) and must not use an app flag (D-03): xtask builds a separate trial binary from the same `sucrose-update` crate with the `test-support` feature on, never shipped, which runs fetch, verify, stage and swap against a fixture server started inside the Sandbox. The Sandbox user is an administrator with UAC consent prompts [ASSUMED], so the Priority and Userinit steps can be tried there without touching the maintainer's machine.


## Answers to the Items 05-CONTEXT Leaves to Research

| Item | Answer (details in the section named) |
|------|---------------------------------------|
| D-06 C# updater rules | T11 "D-06". Four-part tag, no digits in a suffix; `Contains` asset match (signature names must not contain the installer name); `.NET_Framework_4.8` is the only token used by live releases; 7z magic is 7 bytes `37 7A BC AF 27 1C 00` and the installer inside is the 7z's name with `.exe`; **no verification at all** on the first hop |
| D-14 certificate | below (SignPath Foundation is the only eligible and CI-compatible option) |
| D-18 UAC route | below (one prompt per change; Sync with Desktop manual, the UI-SPEC's second variant) |
| D-19 license | below (compatible; attribution and modification notice required) |
| D-23 GPUI RTL limits | T1 "RTL in GPUI" (five items) |
| D-25 folder-size limit | T9 "Folder guard size limit": warn above 512 MiB or 2,000 files, refuse above 2 GiB or 20,000 files |
| D-22 review marks through POEditor | T1 (sidecar `review.yml` cleared by xtask when the text changes) |
| Discretion: HTTP client | T6 |
| Discretion: lock-screen crate and COM plumbing, fallback API | T7: `crates/sucrose-lockscreen` (cdylib `sucrose_lockscreen.dll`, installed under `%ProgramFiles%\Sucrose\LockScreen\`), `windows::core::implement`, fallback `Windows.System.UserProfile.LockScreen::SetImageFileAsync` |
| Discretion: DESK-08/09/11 | T5 |
| Discretion: settings layout | T2 (legacy order, new System page, `SETTING_ROWS` completeness test) |
| Discretion: Discord detection | T10 (connect to the `discord-ipc-N` pipes; Canary comes free) |
| Discretion: store preview memory, TTL, per-card layout | T8 |
| Discretion: telemetry cadence | T10 (legacy cadence, bounded retries) |
| Discretion: import of an existing theme, result list, texts | Legacy imports every archive into a **new** random folder with no duplicate check. Recommended: keep that (parity), but when the archive's `SucroseInfo.json` `Title` + `Author` + `Version` equals a library theme show the UI-SPEC `Portal.ThemeImport.Duplicate` result and skip it (the user can delete the old one first); the result list is one line per file with the `CompatibilityType` text (53 texts, UI-SPEC) |
| Discretion: Windows Sandbox form | T11 (`cargo xtask sandbox <trial>` writes the `.wsb` and a command file; update trial uses a feature-gated trial binary) |

### D-14 — trusted code signing from Turkey
| Option | Available to the maintainer | Cost | Works with a CI release | Publisher shown | Notes |
|--------|------------------------------|------|--------------------------|-----------------|-------|
| **SignPath Foundation** (free OSS) | No geographic restriction stated on the terms page [CITED: signpath.org/terms.html] | free | yes: signing requests from CI, each release approved manually; the binaries must be built "from source code in a verifiable way" | "SignPath Foundation" (certificates are issued to the Foundation) | Needs: OSI license for all components (GPL-3.0-only qualifies), actively maintained, **already released in the form to be signed**, functionality described on the download page, product name and version metadata enforced in the binaries, MFA, distinct author/reviewer/approver roles (a sole maintainer is "not explicitly addressed"); software that "circumvents security measures" is excluded, so say plainly what the lock-screen provider and the Userinit entry are when applying |
| Certum Open Source Code Signing | Not restricted by Turkey per the shop page (restrictions are stated only by resellers, and only for sanctioned countries) [ASSUMED] | €69 for the set with card and reader on Certum's own shop (a cheaper cloud variant is mentioned only by resellers) [CITED: shop.certum.eu] | poorly: the key is on a card (or a cloud login client), not a CI secret | "Open Source Developer, <holder's name>" (the certificate "contains 'Open Source Developer' with the holder's natural-person data") | An individual's identity appears as the publisher; signing happens on the maintainer's PC with signtool |
| Azure Artifact Signing (formerly Trusted Signing) | **No.** "available to organizations in the USA, Canada, the European Union, and the United Kingdom. Individual developers are currently limited to the USA and Canada" [CITED: learn.microsoft.com code-signing-options, 2026-10-29 revision]; Turkey is neither | about $9.99/month | yes | — | Ruled out by geography |
| OV certificate from DigiCert, Sectigo, GlobalSign | yes | "$150–300/year" [CITED: same page] | with a cloud HSM service only (the CA/Browser Forum HSM rule since June 2023) | the certificate holder | The fallback if SignPath declines |
**Recommendation: SignPath Foundation, with an OV certificate as the fallback; dev builds keep a new self-signed certificate.** Consequences for the plan: (1) release signing moves to a GitHub Actions release workflow (D-025's "signtool with env vars" stays for dev builds; `D:\Windows Kits\10\bin\10.0.28000.0\x64\signtool.exe` exists on the maintainer's PC but is not on PATH [VERIFIED]); (2) `ExpectedSigner` for Sucrose packages and for the lock-screen DLL is `SignPath Foundation` in release builds and a pinned dev thumbprint in dev builds; (3) apply only when a first signable release exists (their rule), so Round E ships the mechanism and the `docs/DECISIONS.md` entry says which certificate is live; (4) add a code-signing policy section to the README; (5) set product name and version in the PE version resource of every shipped exe and DLL (`embed-resource`); (6) the Ed25519 signature is computed **after** SignPath returns the signed file, with the offline key; (7) the current self-signed certificate is `CN=Taiizor`, `CA:TRUE`, valid until 2027-01-04 [VERIFIED: `openssl x509` on the public certificate]; (8) a trusted certificate also makes the UAC consent dialog meaningful for the elevated helper (Pattern 4 caveat). OV and SignPath certificates do not give instant SmartScreen trust; reputation builds over releases signed by one identity [CITED: MS page, for Artifact Signing; same mechanism]. Timestamping (`/tr`) is part of every signature (D-14).

### D-18 — the route with the fewest UAC prompts
**One prompt per change, because every route with fewer prompts either creates a standing privileged component or lets SYSTEM read user-controlled data.** The route: a single elevated helper call (`sucrose.exe --elevated lock-apply <theme-folder>`, Pattern 4) per Apply performs, in order: (1) first time only: copy `sucrose_lockscreen.dll` into `%ProgramFiles%\Sucrose\LockScreen\`, verify the Authenticode signature of **the copy**, register the provider; (2) resolve the theme folder against the invoking user's library, re-run the theme validity check, copy its Video/GIF source (or, for non-video, nothing) into `%ProgramData%\Sucrose\LockScreen\Media\` (a folder created with a protected ACL: SYSTEM and Administrators full control, Users read-and-execute only); (3) write `config.json` in the same folder. The DLL in LogonUI reads only that folder and writes only its `Logs`/`Cache` there (admin-only, so D-17's "no SYSTEM writes into user-writable folders" holds). Turning the feature off is one more prompt (unregister, D-17). Prompts: Enable = 1; change theme, Fit, Mute = 1; Off = 1; uninstall and update = their own existing elevated step.
Routes considered and rejected: (a) an always-running SYSTEM broker that accepts "set medium" requests from the user session: no prompt per change, but a standing privileged process violates D-008, and its pipe is a new local escalation surface; (b) a scheduled task with highest privileges started on demand: a UAC-bypass class mechanism that only exists for administrator accounts and still needs the argument problem solved; (c) granting the user write access to the media folder: the SYSTEM-side code would read a user-controlled file, which is exactly what D-18 forbids; (d) a hash pinned in the protected config and a user-writable inbox: any new medium has a new hash, so pinning needs the prompt anyway.
**So "Sync with Desktop" runs only on an explicit user action** (the UI-SPEC's second variant: "Updates the lock screen only when you press Apply to Lock Screen, using the Video or GIF theme selected on the desktop"). This is a behavior change from legacy (which synced on every theme start); record it in `docs/FEATURES.md` (confirm with the maintainer: Open Questions, question 3). The medium is a **copy**, so a large video doubles on disk under `%ProgramData%`; show its size in the dialog and clear it on turn-off.

### D-19 — license compatibility of the Windhawk mod
Facts [VERIFIED: files read this session]: the mod header says `@license GPL-3.0`, `@author grn15RenS`, `@version 1.1.0`; the repository `LICENSE` is the GNU GPL version 3 text ("or any later version" appears only in the standard §14 text, lines 572-574, and in the how-to-apply appendix, line 640; nothing in the mod's header or README says "or later"); the 175 KB source has no per-file copyright header. Sucrose is `GPL-3.0-only` (`Cargo.toml` workspace license) and `deny.toml` already allows GPL-3.0. **Conclusion: compatible.** Code under "GPL-3.0" (whether the author means only or or-later, the id is ambiguous) can be combined into a GPL-3.0-only work: GPLv3 §5(c) asks that the whole work is licensed under GPLv3, which it is. What is required (GPLv3 §4, §5) [ASSUMED reading of the license; this is not legal advice]: keep the author's copyright notice and the license text with the ported code, put a prominent notice in each derived file that it was modified (ported from C++ for Windhawk to Rust), and keep source available (it is). Practical form: a header in each ported file ("Derived from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0, https://github.com/grn15RenS/lock-screen-live-wallpaper; modified: ported from C++/Windhawk to Rust"), the same line in the `docs/DECISIONS.md` entry and in `docs/legacy/lock-screen.md`. Two notes: (1) the legacy native DLL of the `lock-screen-native` branch has the same design as the mod (the same XAML element names, fail-safe and a first-frame cache) and no attribution header in the files read [VERIFIED: `git show lock-screen-native:…/dllmain.cpp` and `XamlHook.cpp` heads]; porting it carries the same obligation; (2) no Windhawk code is included (the `Wh_*` host API is not ported).


## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Ed25519 and SHA-256 | any own crypto | `ring` (`signature::ED25519`, already locked) and `sha2` | Constant-time, reviewed; the signing message format is the only custom part |
| TLS validation, TLS versions | `disable_verification`, own root store, `native-tls` | `ureq` + rustls + `RootCerts::PlatformVerifier` | SEC-01; rustls has no SSL2/3/TLS1.0/1.1 |
| Zip read/write and safe extraction | own zip parser | `zip` with `enclosed_name`-style path checks plus the caps of T9 | Zip64, data descriptors, zip slip |
| 7z reading | own LZMA | `sevenz-rust2` (already locked) | the `.7z` update form |
| Recycle bin | `remove_dir_all` | `trash` through `sucrose-platform/src/trash.rs` | D-27, D-30 |
| Discord IPC | raw pipe framing | `discord-rich-presence` (or the same framing over `interprocess` if size demands) | handshake, nonce, activity model, pipe scan |
| Task Scheduler | XML strings by hand | `ITaskService` COM through `windows` | typed settings, no locale parsing |
| Shortcuts (.lnk) | writing binary `.lnk` | `IShellLink` + `IPersistFile` through `windows` | the format is undocumented in parts |
| Shell thumbnails | decoding files for a thumbnail | `IShellItemImageFactory` | all codecs the shell has |
| GIF encoding | own LZW | `image::codecs::gif` (already locked) | D-26 |
| Wallpaper setting per monitor | registry style/tile writes | `IDesktopWallpaper` | per monitor and slideshow control |
| Windows.UI.Xaml bindings | hand-typed vtables | `windows-bindgen` against the OS winmd (spike) | IIDs and vtable order come from metadata |
| Version parsing of tags | ad-hoc split | one function in `sucrose-core::version` mirroring `Versionly.Clear` and `System.Version` (four components, -1 for missing) | D-029; the C# updater compares the same way |
| Locale conversion | a second converter | extend `xtask localize` | D-24 |
| HTTP multipart | a general multipart crate | a 40-line body writer for the one `file` part | avoids `mime_guess` + `getrandom` |

**Key insight:** this phase is mostly protocol and policy. The expensive mistakes are not missing code but wrong strings and wrong order: a tag with a letter in its suffix, an asset named like the installer, an empty `UserName` the server rejects, an elevated helper that trusts a path.

## Runtime State Inventory

This phase migrates a C# install and writes machine-wide state (HKLM), so each category is answered.

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | C# `%AppData%\Sucrose` (Setting, Library, Cache, Log, Showcase) stays in place [VERIFIED: directory names]. `Cache\Store` layout must stay compatible (FMT-05). Legacy `Setting/*.json` are read only when no good `Sucrose.json`/`.bak` exists (`store.rs`); a reset keeps both files so the C# settings never return | Data migration: none beyond what exists. Code edit: the store marker content (D-39), `Cycling` scope key, lock-screen keys (additive) |
| Live service config | None in external UIs. The Soferity server keys users by the MD5-GUID, so an unchanged identity derivation (D-018) continues the statistics; the server stores IP and country per post (`CheckAnalytic`, `CheckReport`, `CheckUploadTheme`) | None; document in the privacy text |
| OS-registered state | On the maintainer's machine, read-only [VERIFIED: `reg query`, `powercfg`]: **the legacy lock-screen provider CLSID `{7C4B13B8-439D-4F18-A7F0-18DCEE32A001}` is registered in HKLM (Credential Providers and CLSID) and its `InprocServer32` points into the C# repository's build output, a file that no longer exists**; `Userinit` is the default `C:\WINDOWS\system32\userinit.exe,` (note the upper-case `WINDOWS`: compare paths case-insensitively); no `Sucrose` Run value (startup mode 3 uses the task); the Run key holds other programs only; **61 values under `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`, 9 of them for the installed C# programs under `%LocalAppData%\Sucrose\Sucrose.*`, plus dev-build paths**; `powercfg /requestsoverride` lists nothing (no C# StayAwake override) | Migration (Round E): delete the GPU-preference values whose name starts with `%LocalAppData%\Sucrose\` (the C# programs it removes; the legacy leftover bug, D-10). Round F: unregister the legacy CLSID if its DLL is missing or sits in a user-writable folder, and use a **new** CLSID for the product. The spike installer removes the stale registration (elevated) |
| Secrets/env vars | The Ed25519 private key location and the signing certificate location/password are environment variables read by xtask (D-012, D-025); names to be fixed in the plan, never logged. `Objectionable.json` (personal access token) is dropped (D-020) | Code edit only; `.gitignore`/`deny` unchanged |
| Build artifacts / installed packages | C# program folders (18 names, verified by `ls`); shortcuts `Sucrose Wallpaper Engine.lnk` (Desktop, Start Menu); HKCU Uninstall key `Sucrose`; `%LocalAppData%\Sucrose\Sucrose.Runtime` (the C# bundled .NET runtime) | Installer removes the folders and takes over the shortcuts and the Uninstall key (D-04); the legacy Undo is replaced by the Rust uninstaller |

## Common Pitfalls

### Pitfall 1: The server rejects what D-32 says to send
**What goes wrong:** Analytic and Exception posts with an empty `UserName`, `UserIdentifier`, `UserIdentifying` or `LibraryLocation` get HTTP 422 forever; the legacy retry loop never ends.
**Why:** `string.IsNullOrEmpty` checks in `AnalyticTelemetryController.cs` and `ThrowExceptionController.cs`.
**How to avoid:** the maintainer's answer to question 1; bounded retries; a fixture test that posts the real payload shape to a fake server that applies the same checks.
**Warning signs:** a log line "analytic rejected 422" at every start.

### Pitfall 2: Tag and asset names the C# updater cannot read
**What goes wrong:** `v26.12.3` (three parts) sorts below `26.12.3.0`; `v26.12.3.1-rc1` becomes `26.12.3.11`; a `….exe.sig` asset can be downloaded and run as the installer.
**How to avoid:** T11 rules 2 and 5; an xtask `release-check` that parses the release folder the way `Versionly.Clear` and the asset match do and fails on a conflict.

### Pitfall 3: Letting the elevated helper take a path
**What goes wrong:** a user-level program asks the user for one UAC click and gets SYSTEM to read or write an attacker-chosen path.
**How to avoid:** Pattern 4: verbs plus a theme folder name only; verify the copy, not the source.

### Pitfall 4: SYSTEM and user-writable folders
**What goes wrong:** the DLL in LogonUI writes logs and cache under a folder the user can write; links redirect those writes (`lock-screen.md` §7).
**How to avoid:** protected ACL on `%ProgramData%\Sucrose\LockScreen`, created by the elevated helper before the DLL ever runs.

### Pitfall 5: Work in `DllMain` and panics across FFI
**What goes wrong:** thread creation and multi-second waits under the loader lock; a Rust panic in an `extern "system"` function aborts LogonUI.
**How to avoid:** start the worker from `SetUsageScenario`; `catch_unwind` at every entry; `+crt-static`.

### Pitfall 6: A second hook on the same XAML elements
**What goes wrong:** the stale legacy provider registration or a Windhawk install of the same mod also swaps `LockLogonImage`.
**How to avoid:** detect and report (the DLL logs which source the image already had), remove the stale CLSID, document that the Windhawk mod must be off.

### Pitfall 7: Labels captured as strings
**What goes wrong:** the live language switch leaves old text in dialogs and rows built earlier.
**How to avoid:** T1; a render test in two languages.

### Pitfall 8: Mixed-direction strings in RTL
**What goes wrong:** punctuation and numbers land at the wrong end because DirectWrite's paragraph base direction is left-to-right.
**How to avoid:** `bidi_wrap`, capture proof, `docs/GPUI.md`.

### Pitfall 9: Half-installed store themes and half-extracted archives
**What goes wrong:** a theme appears in the library (or `DeleteCorrupt` removes it) while still being copied.
**How to avoid:** `<key>.tmp` then rename; the library scan ignores `*.tmp`.

### Pitfall 10: Store content is untrusted and has no hash
**What goes wrong:** the listing's `sha` is `SHA1("<size>")`; a tampered store file passes any "hash check" built on it.
**How to avoid:** size check per file, library validity rules, host allow-list for `download_url` (only `sucrose.soferity.com`), reject `name`/`path` with `..` or separators.

### Pitfall 11: Antivirus HTTPS scanning
**What goes wrong:** with Mozilla roots every call fails on a machine whose antivirus re-signs HTTPS traffic.
**How to avoid:** `PlatformVerifier` (T6).

### Pitfall 12: WebP thumbnails as wallpaper
**What goes wrong:** the OS wallpaper call fails or shows black for a WebP thumbnail.
**How to avoid:** convert to PNG in the cache first (T5).

### Pitfall 13: Self-deleting uninstaller
**What goes wrong:** the running exe cannot delete its own folder or file.
**How to avoid:** relaunch from a temp copy (T11); the temp copy's deletion needs a spike (technical question 5).

### Pitfall 14: Settings versions and resets
**What goes wrong:** restoring a backup from a newer build overwrites a file the store promised never to overwrite.
**How to avoid:** refuse `NewerVersion` backups; go through `Store::update`.


## Code Examples

### Live language switch (Portal)
```rust
// Sources: gpui-base-0.10.0/src/layout_direction.rs (LayoutDirection::set_global redraws every window);
// rust-i18n 4.2.4 set_locale. The helper is [ASSUMED] new code; names are proposals.
use gpui_kit::base::LayoutDirection;

pub fn apply_language(code: &str, cx: &mut gpui_kit::App) {
    let language = sucrose_core::language::Language::from_code(code).unwrap_or_default(); // falls back to English
    rust_i18n::set_locale(language.locale());               // "ar", "nb", "zh", ...
    let direction = if language.is_rtl() { LayoutDirection::Rtl } else { LayoutDirection::Ltr };
    direction.set_global(cx);                                // no-op when unchanged
    cx.refresh_windows();                                    // LTR to LTR still needs a redraw
}
// Call once before the first window opens, from the stored General.Culture (or the OS language), so the
// OS-derived default of gpui_base::init never shows.
```

### Userinit transforms (pure, unit-tested; T4)
```rust
// Algorithm of T4. [ASSUMED] semantics of Winlogon Userinit (comma-separated programs), from the legacy code only.
pub fn add_token(current: &str, ours: &str) -> Result<String, UserinitError> {
    let mut tokens: Vec<&str> = current.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
    if !tokens.iter().any(|t| t.trim_matches('"').to_ascii_lowercase().ends_with("userinit.exe")) {
        return Err(UserinitError::NoUserinit);               // never write a value we do not understand
    }
    if !tokens.iter().any(|t| same_path(t, ours)) { tokens.push(ours); }
    Ok(format!("{},", tokens.join(",")))                      // the default value ends with a comma
}
pub fn remove_token(current: &str, ours: &[&str]) -> String {
    let kept: Vec<&str> = current.split(',').map(str::trim)
        .filter(|t| !t.is_empty() && !ours.iter().any(|o| same_path(t, o))).collect();
    format!("{},", kept.join(","))
}
// same_path: strip quotes, compare ASCII case-insensitively, treat .exe/.dll spelling of the legacy bug as equal.
```

### Ed25519 verification of a package (T11)
```rust
// Source: docs.rs/ring/0.17.14/ring/signature (UnparsedPublicKey::new(&signature::ED25519, key).verify(msg, sig))
use ring::signature::{UnparsedPublicKey, ED25519};

pub fn verify(keys: &[[u8; 32]], message: &[u8], sig: &[u8]) -> Result<usize, UpdateError> {
    keys.iter().position(|k| UnparsedPublicKey::new(&ED25519, k).verify(message, sig).is_ok())
        .ok_or(UpdateError::BadSignature)                     // index 0 = active key, 1 = backup key
}
pub fn signed_message(version: &str, name: &str, size: u64, sha256_hex: &str) -> Vec<u8> {
    format!("sucrose-update-v1\n{version}\n{name}\n{size}\n{sha256_hex}").into_bytes()
}
```

### Release naming that the C# updater reads (T11)
```rust
// Source: MainWindow.xaml.cs:519 and :540 build "{AppName}_{Bundle}_{Framework}_{Arch}_{Latest}{Ext}" and use string.Contains.
pub fn installer_name(framework: &str, arch: &str, version4: &str, ext: &str) -> String {
    format!("Sucrose_Bundle_{framework}_{arch}_{version4}{ext}")      // framework ".NET_Framework_4.8" (live) or ".NET_11.0"; arch x64|x86|ARM64
}
pub fn signature_name(arch: &str, version4: &str) -> String {
    format!("Sucrose_Bundle_{arch}_{version4}.sig")                  // contains neither "..._{version4}.exe" nor ".7z"
}
// release-check: for every asset a and every candidate name n, a == n or !a.contains(n) must hold for the OTHER assets.
```

### User-Agent check without a regex crate (T6)
```rust
// Source of the pattern: Sucrose/Manage/Readonly.cs:49 ^Sucrose\/([\d.]+) \((?:Windows NT ([\d.]+); )?Wallpaper Engine\) SucroseWebKit$
pub fn is_valid_user_agent(ua: &str) -> bool {
    let Some(rest) = ua.strip_prefix("Sucrose/") else { return false };
    let Some((version, rest)) = rest.split_once(" (") else { return false };
    let digits_dots = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if !digits_dots(version) { return false; }
    let inner = match rest.strip_suffix(") SucroseWebKit") { Some(i) => i, None => return false };
    match inner.strip_prefix("Windows NT ") {
        Some(tail) => tail.strip_suffix("; Wallpaper Engine").is_some_and(digits_dots),
        None => inner == "Wallpaper Engine",
    }
}
```

### Credential provider skeleton (spike S1)
```rust
// Sources: windows-0.62.2 Win32/UI/Shell/mod.rs:16121 (ICredentialProvider exists); the legacy design in lock-screen.md §4.1.
// [ASSUMED] #[implement] works for this interface; every entry is wrapped in catch_unwind.
#[unsafe(no_mangle)] pub extern "system" fn DllCanUnloadNow() -> HRESULT { S_FALSE }   // stays resident, as legacy
#[unsafe(no_mangle)] pub extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT { /* factory */ }
// ICredentialProvider: SetUsageScenario -> start the worker (NOT in DllMain); GetFieldDescriptorCount -> 0;
// GetCredentialCount -> count 0, default CREDENTIAL_PROVIDER_NO_DEFAULT, auto-logon false (no tile).
```

### Windows Sandbox configuration (generated by xtask; T11)
```xml
<!-- Source: learn.microsoft.com Windows Sandbox .wsb configuration; written by cargo xtask sandbox, never committed -->
<Configuration>
  <Networking>Enable</Networking>
  <MappedFolders>
    <MappedFolder><HostFolder>target\sandbox\payload</HostFolder><SandboxFolder>C:\Trial</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>C:\Trial\run-trial.cmd</Command></LogonCommand>
</Configuration>
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| C# accepts every certificate, SSL2/SSL3 on | rustls (TLS 1.2/1.3) with platform roots | this phase | SEC-01; breaks nothing on healthy chains |
| Azure "Trusted Signing" | renamed "Azure Artifact Signing"; docs revision 2026-10-29 | 2026 | not offered in Turkey either way |
| `windows` crate without UWP XAML | still none in 0.62.2 | — | lock-screen bindings from the OS metadata |
| gpui-component without layout direction | gpui-base 0.10.0 `LayoutDirection` global | 0.10 | RTL is a setting, not a rewrite |
| Per-process powercfg overrides for Chromium wake locks | not carried over by default | this phase | no machine-wide registry side effect |

**Deprecated/outdated:** the legacy GitHub store/update sources (D-020), Commandog as a command trampoline, `Cycling.PassingTime` persistence (D-21), the Donate page.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | All 25 locales embedded in the Portal cost "a few MB" of heap | T1 | RAM goal missed; lazy backend needed |
| A2 | DirectWrite honours RLI/LRI/PDI (or RLE/PDF) isolates and embeddings | T1 | Mixed-direction text wrong in AR/HE until another approach |
| A3 | Caret/selection across direction boundaries is imperfect in GPUI text input | T1 | Either better (nothing to do) or worse (document) |
| A4 | Menus owned by a `WS_EX_LAYOUTRTL` window mirror | T1, T3 | Tray stays left-aligned in AR/HE (known limitation) |
| A5 | DirectWrite's default system font fallback covers all 25 scripts | T1 | Missing glyphs; apply the UI-SPEC fallback fonts |
| A6 | A limited-token user can register a logon-trigger task for self (standard users) | T4 | Scheduler mode needs an elevated fallback for standard users |
| A7 | Winlogon `Userinit` accepts comma-separated programs and quoted paths | T4 | Priority mode may not start the app or may block logons; Sandbox trial decides |
| A8 | Users can read `Userinit` without elevation | T4 | Detection of the C# token needs the elevated helper |
| A9 | Windows cannot set a WebP wallpaper without a codec | T5 | Needless conversion (harmless) |
| A10 | Chromium engines keep the display awake while a video plays and Stay Awake is off | T5 | If false, nothing more to do; if true, the powercfg override question opens |
| A11 | ureq does not read the Windows system proxy | T6 | Proxy users need an env var |
| A12 | `windows-bindgen` can generate Windows.UI.Xaml bindings from the OS metadata; `#[implement]` works for `ICredentialProvider`; a `+crt-static` cdylib loads in LogonUI | T7 | Spike cost or fallback to S0 only |
| A13 | `LockScreen::SetImageFileAsync` works from an unpackaged desktop process and is not overridden by Spotlight or policy | T7 | The D-16 fallback does not exist; Round F ships nothing for DESK-10 on such PCs |
| A14 | Windows Sandbox may not show a LogonUI lock screen; Hyper-V is available on Education; Safe Mode skips third-party providers | T7 | Different test environment or recovery plan |
| A15 | Windows build 26200 is 25H2 | T7 | Wording only |
| A16 | Authenticode's hash includes PE overlay data placed before the certificate table | T11 | Sign order in `xtask package` changes |
| A17 | The release download route answers `Range` | T11 | No resumable downloads |
| A18 | GPUI does not deliver dropped text or URLs | T9 | Better than assumed (LIB-07 URL drop works) |
| A19 | The Rust crates `zip` and `discord-rich-presence` are the right choices (names from training knowledge; registry and legitimacy seam only) | Standard Stack | A different crate; gate with `cargo deny` |
| A20 | File-count thresholds (2,000 warn, 20,000 refuse) and preview GIF targets (1.5 MB, 8-10 fps, 320 px) | T9 | Tune against measurements |
| A21 | Certum has no restriction for applicants in Turkey | D-14 | Fallback option unavailable |
| A22 | The Windows Sandbox user is an administrator with UAC prompts | T11 | Priority/Userinit trial steps differ |
| A23 | GPL-3.0 reading of §4 and §5 obligations (not legal advice) | D-19 | Attribution text must change |
| A24 | Legacy ZH locale files are Simplified Chinese | T1 | Traditional users see Simplified (UI-SPEC states this) |

## Open Questions for the Maintainer (RESOLVED)

Each has a recommended answer; the orchestrator asked them on 2026-12-03 and the maintainer took every recommendation. The answers are recorded in 05-CONTEXT.md (D-06, D-14, D-16, D-18, D-19, D-32, D-40, D-41).

1. **D-32 versus the live server (contradicts a locked decision).** The v8 Analytic and Exception endpoints refuse an empty `UserName` (both), `UserIdentifier`, `UserIdentifying` and `LibraryLocation` (Analytic) with HTTP 422, so sending them empty means no analytic or exception report is ever accepted. *Recommended:* send a fixed non-empty placeholder for those four (for example `-`), keep the MD5-GUID identity, record it in the D-018 narrowing entry; fix the server validation (you own it) when the API is rewritten (D-022). Alternative: change the server now.
   **Answer (maintainer, 2026-12-03):** recommended option: a fixed non-empty placeholder (`-`) for the four fields, the MD5-GUID identity stays; recorded in 05-CONTEXT D-32.
2. **D-14 certificate.** *Recommended:* apply to SignPath Foundation (free, no geographic limit, fits a GPL-3.0 project signed from GitHub Actions), keep an OV certificate as the fallback, and keep a new self-signed certificate for dev builds. Confirm: (a) release signing runs in GitHub Actions instead of local `signtool`; (b) the application needs a first signable release, at least a second person for the reviewer/approver roles (or their answer for a sole maintainer), a code-signing policy in the README, and an honest description of the lock-screen provider and the Userinit entry because "circumventing security measures" is excluded; (c) the publisher name becomes "SignPath Foundation".
   **Answer (maintainer, 2026-12-03):** SignPath Foundation, with (a), (b) and (c) accepted; recorded in 05-CONTEXT D-14.
3. **D-18 behavior change.** "Sync with Desktop" for the lock screen runs only when the user presses Apply to Lock Screen (one UAC prompt each), not on every desktop theme change. *Recommended:* accept (the UI-SPEC's second variant); record in `docs/FEATURES.md`.
   **Answer (maintainer, 2026-12-03):** accepted; recorded in 05-CONTEXT D-18.
4. **D-06 asset naming (contradicts the literal text).** D-06 says publish `Sucrose_Bundle_.NET_11.0_<arch>_<version>.exe`; the live feed carries only `.NET_Framework_4.8` names and every C# updater build falls back to that token. *Recommended:* publish the Rust packages under `Sucrose_Bundle_.NET_Framework_4.8_<arch>_<version>.<exe|7z>` (reaches every C# install with auto-update; no duplicate 300 MB assets); the tag is `v<YY.M.D.R>` with four parts, signature assets are named `Sucrose_Bundle_<arch>_<version>.sig`.
   **Answer (maintainer, 2026-12-03):** recommended naming accepted; recorded in 05-CONTEXT D-06.
5. **Search telemetry privacy.** The legacy Search post sends the raw text typed in the store search box (the server requires it non-empty); D-32 keeps Search "as legacy". *Recommended:* keep, because `TelemetryData` is the user's opt-out; say so in the privacy text. Alternative: send only the word count or a hash (the server only needs a non-empty string).
   **Answer (maintainer, 2026-12-03):** keep the raw search text; recorded in 05-CONTEXT D-32.
6. **Lock-screen spike environment.** The maintainer's Windows is build 10.0.26300.9974, newer than the mod's tested 25H2, and the legacy provider CLSID is still registered here pointing to a missing DLL. *Recommended:* run the spike first in a Hyper-V VM (or Sandbox if it shows a lock screen) on a 25H2 image; on the real PC run S0 (still-image API) and, only after a clean VM run and with your consent, S1; let the spike installer remove the stale legacy registration (one elevated step).
   **Answer (maintainer, 2026-12-03):** S0 on the real PC, S1 first in a Hyper-V VM (or Sandbox), on the real PC only after a clean VM run and with consent; the spike installer removes the stale legacy registration; recorded in 05-CONTEXT D-16.
7. **SEC-01 scope.** "TLS certificate validation stays on for every connection" is read as every connection Sucrose's own code makes (store, telemetry, upload, update, downloads). The Phase 4 certificate switch for **web wallpaper pages** (`AllowInvalidCertificates`, engine-level, D-021) is a different thing and stays. *Recommended:* confirm and record both statements in `docs/FEATURES.md`.
   **Answer (maintainer, 2026-12-03):** confirmed; recorded as 05-CONTEXT D-40.
8. **D-19 courtesy.** The port is license-compatible with attribution. *Optional:* tell the mod author (GitHub `grn15RenS`) that Sucrose ports the hook; not required by the license.
   **Answer (maintainer, 2026-12-03):** optional, not part of any plan; recorded in 05-CONTEXT D-19.
9. **Traditional Chinese.** The legacy ZH is Simplified; `zh-TW`/`zh-HK` users get Simplified. *Recommended:* accept and record.
   **Answer (maintainer, 2026-12-03):** accepted; recorded as 05-CONTEXT D-41.
10. **ROADMAP wording (D-34, and the SEC-01 scope above).** Success criterion 4 must read "Discord Rich Presence shows Sucrose" and criterion 5's TLS clause should say "every connection Sucrose makes". The orchestrator edits `.planning/ROADMAP.md`.
   **Answer (maintainer, 2026-12-03):** accepted; the orchestrator edited ROADMAP criteria 4 and 5 on 2026-12-03.

## Open Questions (technical) (RESOLVED)

Status as of 2026-12-08 (Round C planning): each question is resolved, or deferred to the round that owns it; none of the deferred ones blocks Round C.

1. **XAML bindings route** (`windows-bindgen` over `C:\Windows\System32\WinMetadata\Windows.UI.Xaml.winmd` or `D:\Windows Kits\10\UnionMetadata\10.0.28000.0`, versus hand-written interfaces). Spike S0/S1. **Status (2026-12-08): resolved in Round A** — 05-19 generates the Windows.UI.Xaml bindings with `windows-bindgen =0.65.0` over the winmd (`gen-xaml`, optional feature of the spike); see 05-19-SUMMARY.md.
2. **Does the XAML tree of build 26300 still contain `LockLogonImage` and `SwapLockLogonImage`**, and does a `+crt-static` Rust cdylib load in LogonUI. Spike S1. **Status (2026-12-08): resolved in part, rest owned by Round F** — D-055: in Windows Sandbox (build 10.0.26300.9974) the hook found `LockLogonImage` and `SwapLockLogonImage` and the `+crt-static` provider DLL loaded in LogonUI (the maintainer saw the moving pattern); the unlock check is Round F's first step (D-055).
3. **Userinit with a space in the path:** quoted or short path; and whether Winlogon starts a comma-listed program for a standard user. Sandbox trial with a user whose profile path has a space. **Status (2026-12-08): deferred to Round E** — answered by the Round E Sandbox trials of the installer (SVC-04), as written; not needed before Round E.
4. **Chromium wake lock:** does a playing video in CEF/WebView2 keep the display on when Stay Awake is off? Measure with `powercfg /requests` (needs admin) in a maintainer step; decides whether any override is ever offered. **Status (2026-12-08): resolved by measurement in Round A** — 05-18 A10: with Stay Awake off, CEF (`sucrose.exe`) and WebView2 (`msedgewebview2.exe`) each hold DISPLAY "Video Wake Lock" and EXECUTION "Playing audio". Whether to carry over the legacy `powercfg /requestsoverride` is a maintainer decision tracked in STATE.md Pending Todos.
5. **Self-deletion of the uninstaller's temp copy** (rename-the-stream plus POSIX delete via `SetFileInformationByHandle`, or `cmd.exe` retry loop like the legacy batch, or leave it in `%TEMP%`). **Status (2026-12-08): deferred to Round E** — the uninstaller is Round E work (SVC-04, D-10).
6. **Task registration by a standard user** (T4) and by a user whose logon trigger needs the domain form of the user name. **Status (2026-12-08): resolved for the current user in Round A, rest deferred to Round E** — 05-08 registers `\Sucrose\Sucrose.Service` for the current user and TRAY-04 is Complete (05-18); a standard user and the domain form of the user name are checked in the Round E Sandbox trials.
7. **DirectWrite isolates, caret behavior and tray-menu mirroring** (T1 items 1 to 3): one capture per language and one maintainer eye check. **Status (2026-12-08): resolved in Rounds A and B** — 05-18 R2 (caret and selection in Arabic and Hebrew passed, docs/GPUI.md), the period and embedded-RTL order fixed by efe584f9 and D-059 (06d482e6), UI-06 Complete (05-37).
8. **Text/URL drop in GPUI** (T9). **Status (2026-12-08): resolved** — gpui-pre-windows 0.3.16 (`src/window.rs` `DragEnter`) accepts only `CF_HDROP`, so text and URLs are not delivered; the maintainer chose a patch of gpui-pre-windows kept as a second crate in the Taiizor/gpui-pre repository (05-CONTEXT D-01, Round C scope and planner confirmation 2), planned in 05-51.
9. **`Range` on release downloads** (T11). **Status (2026-12-08): deferred to Round E** — release downloads are Round E work (SVC-03).
10. **PE overlay and Authenticode** with the installer stub (T11): sign a test stub with an overlay and verify with `WinVerifyTrust`. **Status (2026-12-08): deferred to Round E** — the installer stub and its signing are Round E work (SVC-04, D-14).
11. **`sucrose-engine-mf` frame grab API** for preview generation (T9): confirm or add. **Status (2026-12-08): resolved at Round C planning** — the media engine (frame-server mode) has no seek-and-read call; 05-45 adds `sucrose_engine_mf::frames::grab_frames` on a Media Foundation source reader (`MFCreateSourceReaderFromURL` with advanced video processing), proven by 05-45 Task 1's tests.
12. **`windows-bindgen` version** matching the `windows` 0.62 line (crates.io shows 0.101.0 as newest): pin the one the `windows` 0.62.2 sources were generated with. **Status (2026-12-08): resolved in Round A** — 05-19 pins `windows-bindgen =0.65.0` for the spike's `gen-xaml` generator (05-19-SUMMARY.md).

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Windows cargo toolchain (wrapper in WSL) | all builds | yes | cargo 1.99.0 | — |
| Windows 11 Education, build | spike, tray, startup | yes | 10.0.26300.9974 [VERIFIED: `ver`] | VM image 25H2 for the spike |
| Windows Sandbox | D-08 trials | `WindowsSandbox.exe` present [VERIFIED]; the feature state could not be read (`dism` needs admin) | — | Hyper-V VM |
| `signtool.exe` | dev signing | yes, not on PATH: `D:\Windows Kits\10\bin\10.0.28000.0\{x64,x86,arm64}\signtool.exe` [VERIFIED] | SDK 10.0.28000.0 | xtask resolves the path |
| Windows SDK metadata | spike bindings | `D:\Windows Kits\10\UnionMetadata\10.0.28000.0` and the OS `WinMetadata` folder [VERIFIED] | — | — |
| Ninja (CEF) | CEF builds | VS 2026 CMake copy on the Windows PATH [VERIFIED: `where ninja`] | — | memory note: needs a fresh terminal |
| `cargo-deny` | new crate gate | not installed in WSL; CI runs it | — | CI job; install on Windows if wanted |
| `gh` | CI results | yes | 2.46.0 | — |
| Docker (Linux builds) | cross-platform check | yes | 29.10.1 | CI |
| `openssl`, `python3` (WSL) | read-only inspection | yes | 3.5.5, 3.14.4 | — |
| Soferity server | store/release reads | reachable from this machine [VERIFIED: curl] | HTTP/2, cert valid to 2027-01-09 | local fixture server for tests |
| Hyper-V | VM spike | unknown (not probed) | — | Sandbox |

**Missing dependencies with no fallback:** none found.
**Missing dependencies with fallback:** `cargo-deny` (CI), `signtool` on PATH (xtask resolves).


## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | `cargo test` (built-in harness, Rust 1.99.0); GPUI `TestAppContext` through the existing `gpui` `test-support` dev-dependency of the Portal |
| Config file | per-crate `Cargo.toml`; fixtures under each crate's `tests/fixtures/` (rust rule: real files with personal data removed) |
| Quick run command | `cargo test -p <touched crate>` (for Round A: `-p sucrose-core -p sucrose-http -p sucrose -p sucrose-portal -p sucrose-platform`) |
| Full suite command | `cargo xtask ci` (fmt, clippy `-D warnings`, test) |

OS, desktop and LogonUI behavior cannot run in CI: each such requirement has a pure automated part plus a **prepared maintainer step** (short, D-02) on a release build with `SUCROSE_DATA_DIR` scratch; screenshots by `PrintWindow`, no synthesized input.

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| UI-06 | 25 YAML sets: key subset of English, no empty value, placeholders match, review list consistent | unit over files | `cargo test -p sucrose-portal i18n` and `cargo xtask localize --check` | ❌ Wave 0 |
| UI-06 | `Language` codes, direction, OS-locale mapping (`no`→`nb`, `zh-*`→`zh`) | unit | `cargo test -p sucrose-core language` | ❌ Wave 0 |
| UI-06 | live switch updates visible text and direction; labels not stale | GPUI test | `cargo test -p sucrose-portal live_switch` | ❌ Wave 0 |
| UI-06 | RTL: Arabic/Hebrew sentence with trailing period and number laid out correctly | maintainer capture (`PrintWindow`) | A-03 checkpoint | n/a |
| UI-04 | every `SETTING_ROWS` entry up to the current round has a row | unit | `cargo test -p sucrose-portal setting_rows` | ❌ Wave 0 |
| TRAY-02 | `TrayMenuModel` per UI-SPEC table: appears/enabled, suffixes, "All", submenu, 32-char cut | unit | `cargo test -p sucrose tray_menu` | ❌ Wave 0 |
| TRAY-02 | menu mirrored in RTL | maintainer eye check | A-05 checkpoint | n/a |
| TRAY-04 | Userinit add/remove vectors (default value, no userinit, quoted, legacy `.exe` mismatch, idempotence, CASE) | unit | `cargo test -p sucrose-platform userinit` | ❌ Wave 0 |
| TRAY-04 | `set_startup` for Priority/Scheduler with the fake `StartupOs` (refusal, UAC refused, read-back mismatch restores) | unit | `cargo test -p sucrose startup` | ✅ extend |
| TRAY-04 | Scheduler task registered, listed, removed; C# task untouched | maintainer step + Sandbox trial | Round A and E checkpoints | n/a |
| DESK-08 | state read, toggle only when different, DefView finder both layouts | unit (pure parts) + maintainer step | `cargo test -p sucrose-platform desktop_icons` | ❌ Wave 0 |
| DESK-09 | wallpaper plan per monitor (target vs all), WebP→PNG conversion, saved-path rule | unit | `cargo test -p sucrose-platform os_wallpaper` | ❌ Wave 0 |
| DESK-11 | keep-awake thread exists only while setting on and wallpaper runs; clears on stop | unit with a fake power API | `cargo test -p sucrose keep_awake` | ❌ Wave 0 |
| SEC-01 | agent uses platform roots, https only, UA from settings or default; no `disable_verification`; no direct `ureq::` outside the crate; no `native-tls` | unit + grep tests | `cargo test -p sucrose-http policy` | ❌ Wave 0 |
| SEC-01 | `is_valid_user_agent` vs the server regex (positive and negative vectors) | unit | `cargo test -p sucrose-http user_agent` | ❌ Wave 0 |
| DESK-10 | S0/S1 outcome | maintainer + VM | spike checkpoint (A-09) | n/a |
| STOR-01/02 | Pattern/Store parse (real trimmed fixtures), cache TTL by mtime, stage classification | unit | `cargo test -p sucrose-store` | ❌ Wave 0 |
| STOR-03 | categories, adult filter, search score, paging | unit | `cargo test -p sucrose-store search` | ❌ Wave 0 |
| STOR-04, FMT-05 | install plan, `.tmp` then rename, marker written last, empty legacy marker readable, cache layout paths | unit + fixture server | `cargo test -p sucrose-store install` | ❌ Wave 0 |
| STOR-05 | report payload shape and limits against the server rules | unit + fixture server | `cargo test -p sucrose-http report` | ❌ Wave 0 |
| THEM-01, THEM-02 | field limits, output layout, folder guard (names, size and count limits, early exit, links) | unit | `cargo test -p sucrose-core author` | ❌ Wave 0 |
| THEM-03 | delete to bin, running theme refused, `Properties` copies removed | unit with a fake trash | `cargo test -p sucrose library_ops` | ✅ extend |
| THEM-04, FMT-04 | one fixture archive per reachable `CompatibilityType`, zip slip, bomb caps | unit + fixtures | `cargo test -p sucrose-core archive` | ❌ Wave 0 |
| THEM-05 | export layout, publish pre-checks, multipart body, daily-limit and 422 handling | unit + fixture server | `cargo test -p sucrose-http upload` | ❌ Wave 0 |
| LIB-05, LIB-07 | menu item states; drop classification (.url, extension, archive, URL text) | unit / GPUI test | `cargo test -p sucrose-portal library_menu drop` | ❌ Wave 0 |
| SVC-01 | `next_assignments` for the three scopes, Random fallback, Sequential wrap in library sort order, exclusions, Span/Duplicate, timer pause/resume | unit | `cargo test -p sucrose cycling` | ❌ Wave 0 |
| SVC-02 | presence model (no theme name, buttons, random texts), module absent when off, connect/backoff | unit | `cargo test -p sucrose discord` | ❌ Wave 0 |
| SVC-03 | tag parse (four parts, suffix digits), asset choice, signature name safe, Ed25519 verify (active/backup/forged/replayed/downgrade), limit-type binding | unit | `cargo test -p sucrose-update` | ❌ Wave 0 |
| SVC-04 | staged swap with rollback, process kill by image path, Userinit/Run/task cleanup, GPU values, quiet uninstall keeps data | unit (pure) + Sandbox trials | `cargo test -p sucrose-setup`; Round E checkpoint | ❌ Wave 0 |
| SVC-05 | with `ExceptionData` off nothing is written or sent | unit | `cargo test -p sucrose telemetry` | ❌ Wave 0 |
| SVC-06 | payloads accepted by a fake server that applies the real controllers' required-field and length rules; bounded retries | unit + fixture server | `cargo test -p sucrose-http posts` | ❌ Wave 0 |
| SVC-07 | bundle excludes `Objectionable.json`, redacts the profile path | unit | `cargo test -p sucrose logs` | ❌ Wave 0 |
| SVC-08 | backup zip content, restore from zip and from a C# folder, newer-version refusal, reset keeps `.bak` and never re-migrates, clear targets | unit | `cargo test -p sucrose backup` | ❌ Wave 0 |
| FMT-04, FMT-05, D-07 | fixtures from real files (C# release JSON, Pattern sample, empty marker) | fixtures | with the crates above | ❌ Wave 0 |

### Sampling Rate
- **Per task commit:** the quick command of the touched crate.
- **Per wave merge:** `cargo xtask ci`.
- **Phase gate (each round):** full suite green, CI on `develop-rust` green (`gh run list`), then the round's maintainer checkpoint (D-02) before the next round is planned.

### Wave 0 Gaps
- [ ] `crates/sucrose-core/src/language.rs` + tests — UI-06
- [ ] `crates/sucrose-http` (new) with `tests/support/fake_server.rs` (std `TcpListener`, applies the real controllers' rules) — SEC-01, SVC-06, STOR-05, THEM-05
- [ ] `apps/sucrose-portal/locales/*.yml` (25 sets), `apps/sucrose/locales`, `review.yml` — UI-06
- [ ] fixtures: trimmed live `Pattern.json` and `Release` JSON (public data), an empty legacy `SucroseStore.json`, one archive per `CompatibilityType`, zip-slip and bomb archives, Userinit string vectors, Ed25519 vectors — STOR, FMT-04, SVC-03
- [ ] `SETTING_ROWS` table and its test — UI-04
- [ ] `exp/LockScreen/Sucrose.LockScreenSpike` and `cargo xtask lockscreen-spike` — DESK-10
- [ ] Framework install: none (cargo test exists)

## Security Domain

`security_enforcement` is on (`.planning/config.json`: ASVS level 1, block on high).

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no (no accounts; the GUID is an identifier, not a credential) | — |
| V3 Session Management | no | — |
| V4 Access Control | yes | typed elevated verbs, admin-only ACLs for the lock-screen folders and the Userinit backup, per-user task, HKLM written only by the helper |
| V5 Input Validation | yes | archive validator + zip-slip/bomb caps, store JSON and listing validation (names, hosts, sizes), theme field limits, `.url` scheme allow-list (http, https), tag parsing, settings backups with version check |
| V6 Cryptography | yes | `ring` Ed25519, `sha2`, rustls; never hand-rolled; private key outside the repo, environment variable, never logged |
| V9 Communications | yes | one `ureq` agent, platform verifier, https only, no verification bypass |
| V10 Malicious code | yes | signed packages, verified before install, store content treated as untrusted, SignPath/Authenticode publisher check |
| V14 Configuration | yes | secrets only by environment variable; D-025 retained; telemetry and crash opt-outs honored before any write |

### Known Threat Patterns for this stack
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Zip slip / zip bomb on import, restore, update | Tampering, DoS | `enclosed_name`-style checks, entry/size/ratio caps, extract to `.tmp` then rename |
| Store listing with `..` or foreign hosts in `path`, `name`, `download_url` | Tampering | reject separators and `..`, allow only the Soferity host, compare sizes |
| Store theme runs script | Elevation | engines' existing sandboxing (Phase 4), library validity rules; nothing outside the engines executes it |
| Update replay or downgrade; signature stripped | Tampering | signed message binds version, name, size, digest; accept only greater versions; Ed25519 is the anchor |
| Active signing key leak | Information disclosure | offline backup key, rotation inside a signed update (D-12) |
| First hop C# → Rust has no verification | Tampering | TLS + trusted Authenticode once D-14 lands; documented residual risk |
| Elevated helper abused for arbitrary copy | Elevation | no free path argument; verify the copy; trusted publisher in the UAC dialog |
| SYSTEM DLL reading user data / writing user folders | Elevation | protected medium copy and config, admin-only log/cache folder, signature check before registration |
| TOCTOU between signature check and use | Tampering | check the file in the admin-only destination |
| Planted or stale provider DLL in LogonUI | Elevation | install under Program Files, unregister on off, remove the stale legacy CLSID |
| Userinit corruption blocks every logon | DoS | read-modify-write with backup and read-back; refuse to write when `userinit.exe` is absent |
| Machine-wide Userinit entry runs a per-user path | Elevation | accepted risk D-36; exact-match removal in uninstall and migration |
| Symlink or junction followed by folder guard, delete, clear | Tampering | do not follow reparse points; `trash` moves the link, not the target |
| Telemetry or crash text with personal data | Information disclosure | placeholders for identity fields, redaction of profile paths in the bundle, opt-outs checked before writing |
| TLS interception by antivirus rejected or by attacker accepted | Spoofing | platform verifier trusts what the user's OS trusts; no bypass |
| Discord IPC peer is not Discord | Spoofing | treat replies as data, send only the fixed presence fields |

## Sources

### Primary (HIGH confidence) — read this session
- Repository: `05-CONTEXT.md`, `05-UI-SPEC.md`, `REQUIREMENTS.md`, `STATE.md`, `docs/legacy/{lock-screen,portal,services,formats}.md`, `docs/DECISIONS.md` (D-017..D-026, D-029, D-034), `docs/ARCHITECTURE.md`, `docs/GPUI.md`, `CLAUDE.md`, `.claude/rules/*`, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/sucrose-config/src/{model,store}.rs`, `crates/sucrose-platform/src/{lib.rs,trash.rs,os_windows/{autostart,trust,gpu,tray}.rs}`, `apps/sucrose/src/{startup,service,install,lifecycle}.rs`, `apps/sucrose-portal/src/{i18n,settings/*,app/editor}.rs`, `xtask/src/localize.rs`.
- Legacy C# source (read-only): `src/Update/Sucrose.Update/View/MainWindow.xaml.cs`, `src/Shared/Sucrose.Shared.Core/Helper/{Framework,Architecture,Version}.cs`, `.../Enum/{UpdateType,FrameworkType}.cs`, `src/Shared/Sucrose.Shared.SevenZip`, `src/Shared/Sucrose.Shared.Space/Helper/{Background,Power,Cycyling}.cs`, `src/Project/Sucrose.Commandog/Helper/Scheduler.cs`, `src/Portal/.../ThemeReport.xaml.cs`, `CompatibilityType.cs`; branch `lock-screen-native` (file heads).
- Outside the repository: Skylark `Versionly.cs`, `WindowsStartupPriority.cs`, `Desktop.cs`, `BackgroundImage.cs`; Soferity v8 controllers and models (`Kernel`, `Optional`, `Telemetry`, `Exception`, `Readonly.cs`, `Regexer.cs`); the Windhawk mod source and README (`lock-screen-live-wallpaper`); the public certificate `sucrosecert.pem` only.
- Pinned crates in the cargo registry: gpui-base 0.10.0, gpui-component 0.10.0, gpui-kit 0.10.0, gpui-pre 0.3.12, gpui-pre-windows 0.3.12, muda 0.21.2, tray-icon 0.26.1, ureq 3.5.2, rust-i18n-support 4.2.4, rustls 0.23.47, windows 0.62.2, discord-rich-presence 1.1.0.
- Live checks: `curl` of the Soferity read endpoints, `openssl s_client`, `reg query` of HKLM/HKCU values, `cmd /c ver`, directory listings of the SDK and WinMetadata folders.
- Microsoft Learn: Code signing options for Windows app developers (2026-10-29 revision); Windows Sandbox .wsb configuration. docs.rs/ring 0.17.14 signature module. signpath.org/terms.html. shop.certum.eu open-source code signing page.

### Secondary (MEDIUM confidence)
- Web search summaries on SignPath Foundation requirements and Certum prices/eligibility (the Certum cloud variant price and country statements come from resellers).

### Tertiary (LOW confidence)
- Anything tagged [ASSUMED] in the Assumptions Log.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH for existing crates and the `ureq` feature (read from manifests); MEDIUM for `zip` and `discord-rich-presence` (provenance rule).
- Architecture: MEDIUM-HIGH: the seams were read; round sizes are estimates.
- Protocol facts (store, telemetry, report, upload, release, C# updater): HIGH (server and client source plus live responses).
- GPUI RTL: MEDIUM (library source read; rendering behavior unverified).
- LogonUI lock screen: LOW until the spike runs on build 26300.
- Pitfalls: HIGH where tied to source lines; MEDIUM elsewhere.

**Research date:** 2026-12-03
**Valid until:** 2026-12-17 for the lock-screen and Windows-build statements and the signing options (fast-moving); 30 days for the rest.

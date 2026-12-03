# Phase 5: M4 Product features - Pattern Map (Round A in depth, B-F one line each)

**Mapped:** 2026-12-03
**Files analyzed:** 27 Round A files, 24 later-round files
**Analogs found:** 27 / 27 for Round A (the lock-screen spike has only a structural analog); all analog paths verified git-tracked (none is a gitignored mirror).

## File Classification (Round A)

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `crates/sucrose-core/src/language.rs` (new) | utility | transform | `crates/sucrose-core/src/theme.rs` / `settings.rs` (pure enums) | role-match |
| `xtask/src/localize.rs` (modify: 25 langs, targets, review.yml, PREFIXES) | utility (xtask) | batch/transform | itself (446 lines) | exact |
| `apps/sucrose-portal/locales/*.<xx>.yml`, `apps/sucrose/locales/{launcher,service}.<xx>.yml` | config | transform | `apps/sucrose-portal/locales/{legacy,sucrose}.en.yml` | exact |
| `apps/sucrose-portal/src/i18n.rs` (modify: apply_language, REQUIRED_KEYS) | utility | request-response | itself | exact |
| `apps/sucrose/src/i18n.rs` (new, `tr()` helpers for service) | utility | transform | `apps/sucrose-portal/src/i18n.rs` | exact |
| `apps/sucrose-portal/src/theme.rs` (Direction helper) + RTL pass in `settings/*`, `header.rs` | component | event-driven | `theme.rs` `apply_mode`/`follow_os` | role-match |
| `crates/sucrose-http/` (new) | service/utility | request-response | `apps/sucrose/src/install.rs:344-406` | exact (extract) |
| `apps/sucrose/src/install.rs`, `xtask/src/fetch_engines.rs:939` (migrate to sucrose-http) | service | request-response | same files | exact |
| `apps/sucrose/src/tray_menu.rs` (new pure model) | service | transform | `apps/sucrose/src/startup.rs` (pure decisions + fake OS in tests) | role-match |
| `crates/sucrose-platform/src/os_windows/tray.rs`, `lib.rs:52-68` (TrayAction, apply(model)) | platform | event-driven | tray.rs itself | exact |
| `apps/sucrose/src/lifecycle.rs:100-110` (labels move to locale) | service | transform | itself | exact |
| `apps/sucrose/src/startup.rs` (Priority, Scheduler) | service | request-response | itself | exact |
| `crates/sucrose-platform/src/os_windows/scheduler.rs` (new, COM) | platform | CRUD | `os_windows/autostart.rs` (+ `refresh.rs` for SAFETY style) | role-match |
| `crates/sucrose-platform/src/os_windows/elevate.rs` / userinit verbs (new) | platform | request-response | `os_windows/installer.rs` (ShellExecuteExW) + `autostart.rs` registry helpers | role-match |
| `crates/sucrose-platform/src/{desktop_icons,os_wallpaper,keep_awake}.rs` + `os_windows/*` + `unsupported.rs` stubs | platform | request-response | `layout.rs` (DefView finder), `os_windows/refresh.rs`, `unsupported.rs` | role-match |
| `crates/sucrose-platform/src/lib.rs` Capabilities (+desktop_icons, os_wallpaper, keep_awake, scheduler_startup) | config | - | `Capabilities` struct, lib.rs:189 | exact |
| `crates/sucrose-ipc/src/portal.rs` (new requests/events, version 13 -> 14) | model | request-response | existing `PortalRequest` enum, portal.rs:93-147 | exact |
| `apps/sucrose-portal/src/settings/{general,wallpaper,other}.rs` (new rows, SETTING_ROWS test) | component | request-response | `general.rs` startup row (:254-311, :363+) and `row.rs` | exact |
| `exp/LockScreen/Sucrose.LockScreenSpike/` (new cdylib) | exp | event-driven | `exp/GPUI/Sucrose.Portal` (own Cargo.toml, excluded) | structural only |

## Pattern Assignments (Round A)

### `xtask/src/localize.rs` (batch)
Keep the shape: module doc, `PREFIXES` const array, `EXACT_KEYS`, `REPLACED_KEYS`, `parse_xaml`, `--check` stale mode (`STALE` string, line 60).
```rust
use crate::workspace_root;
const XAML_ROOTS: [&str; 2] = [ "src/Library/Sucrose.Resources/Locales/Portal", "src/Library/Sucrose.Resources/Locales/Property" ];
const OUT_DIR: &str = "apps/sucrose-portal/locales";
const PREFIXES: [&str; 18] = [ "Portal.MainWindow.", ..., "Portal.TrayIcon.", ..., "Property." ];
```
Change: array becomes per-target tables (portal/service/setup); `--lang EN` becomes all of AR CS DA DE EL EN ES FR HE HI ID IT JA KO MS NB NL PL PT RO RU SV TR UK ZH, file names lowercase `legacy.<xx>.yml` (rust-i18n takes the locale from the last dot segment). Never write hand-written `sucrose.*.yml`/`service.*.yml`. Add placeholder-parity test (every `%{name}` of English in every language).

### `apps/sucrose/src/i18n.rs` and Portal `i18n.rs` (utility)
Analog `apps/sucrose-portal/src/i18n.rs` lines 1-37: `t!` works only in the crate that called `rust_i18n::i18n!`, so expose thin helpers.
```rust
pub fn tr(key: &str) -> SharedString { SharedString::from(rust_i18n::t!(key).into_owned()) }
pub fn tr_with(key: &str, args: &[(&str, &str)]) -> SharedString { /* names/values + rust_i18n::replace_patterns */ }
pub const REQUIRED_KEYS: &[&str] = &[ "Portal.Release", ... ]; // a test fails when a key does not resolve
```
New keys go in `sucrose.en.yml` and `REQUIRED_KEYS`. Service version returns `String` (no gpui). `apply_language` = `rust_i18n::set_locale` + `LayoutDirection::set_global` (via `gpui_kit::base::LayoutDirection`) + `cx.refresh_windows()`; call before the first window opens. Pitfall: labels cached as `SharedString` in `new()` (e.g. `startup_options()` general.rs:256) must get a rebuild path.

### `crates/sucrose-http` (request-response)
Analog `apps/sucrose/src/install.rs` lines 356-406 (extract, then generalize):
```rust
if !url.starts_with("https://") { return Err(...) }
let agent: ureq::Agent = ureq::Agent::config_builder()
    .https_only(true)
    .timeout_connect(Some(Duration::from_secs(15)))
    .timeout_per_read(Some(Duration::from_secs(30)))
    .timeout_global(Some(Duration::from_secs(30 * 60)))
    .build().into();
let response = agent.get(url).call()...;
let mut reader = body.with_config().limit(MAX_INSTALLER_BYTES).reader();
// loop: cancel check, read 64 KiB, write_all, progress every PROGRESS_EVERY, final size check vs Content-Length
```
Add: `RootCerts::PlatformVerifier` (ureq feature `platform-verifier`), User-Agent from `General.UserAgent` if it matches the server regex else default (`crates/sucrose-config/src/model.rs:21`), caller-passed byte caps, `Client::for_test` behind feature `test-support`. Errors: `thiserror` enum (`DownloadError` in install.rs is the local style: `Failed(String)`, `Cancelled`). Tests: fixture HTTP server on 127.0.0.1; a grep test forbids `disable_verification` and `ureq::` outside the crate (apps/sucrose/Cargo.toml:30 and xtask/Cargo.toml:25 drop the direct dep or keep only xtask-internal use as the plan decides).

### `apps/sucrose/src/startup.rs` (Priority/Scheduler) (request-response)
Keep the `StartupOs` trait + fake-OS tests; extend the trait and `StartupChange` (add `UacRefused`, `SchedulerFailed`). Core pattern lines 64-110: read `before` state, call OS, if error let `settled_by_state` decide, then `host.update(|s| s.general.run_startup = N)`, roll the OS entry back if the save fails:
```rust
if let Err(error) = os.enable(exe) { if !settled_by_state(true, &os.state(exe)) { tracing::warn!(%error, "..."); return StartupChange::Failed; } }
if let Err(reason) = host.update(|settings| settings.general.run_startup = 1) {
    if !before.entry_present && let Err(error) = os.disable() { tracing::warn!(%error, "..."); }
    return StartupChange::Failed;
}
```
Replace the `Refused` arm (lines 67-70). Modes: 0 off, 1 Normal, 2 Priority, 3 Scheduler. Never touch C# entries (T-03-55). Userinit string transforms (add/remove/idempotence/legacy `.exe` mismatch) are pure functions with unit tests. Add `remove_all_startup_entries()` here or in platform for Round E.

### `os_windows/scheduler.rs`, `elevate.rs`, registry helpers (platform)
Analog `os_windows/autostart.rs`: imports from `windows::{Win32::..., core::{HRESULT, PCWSTR}}`, `wide()`, `win32_error()`, RAII `Key` with SAFETY, `open(subkey, access) -> Result<Option<Key>, PlatformError>`:
```rust
impl Drop for Key { fn drop(&mut self) {
    // SAFETY: the handle came from a successful RegOpenKeyExW or RegCreateKeyExW and is closed exactly once, here.
    let _ = unsafe { RegCloseKey(self.0) }; } }
```
Constants style (lines 30-38): `RUN_KEY`, `LEGACY_TASK = r"\Sucrose\Autorun for Sucrose"` (only queried), `QUERY_TIMEOUT`. Scheduler COM: new COM wrapper with an RAII guard for CoInitialize, task name `\Sucrose\Sucrose.Service` (never delete the `\Sucrose` folder). Userinit needs HKLM, so open with an HKLM variant of `open`. Elevation: analog `os_windows/installer.rs:11,42-53` (`ShellExecuteExW` with `SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC`, wait, close handle with SAFETY); map error 1223 to `UacRefused`. Errors via `PlatformError::Os { context, code }`; unsupported OSes via `PlatformError::Unsupported("...")` as in `unsupported.rs`.

### `desktop_icons.rs`, `os_wallpaper.rs`, `keep_awake.rs` (platform)
- DefView finder: reuse `layout.rs` (`DEFVIEW_CLASS = "SHELLDLL_DefView"` line 49, `classify`/`ShellSnapshot`, pure and testable); find at toggle time, send `WM_COMMAND 0x7402` only if the visible state differs.
- OS wallpaper: SAFETY style from `os_windows/refresh.rs:11-40` (`SystemParametersInfoW` with a 260-wide buffer and a SAFETY comment per call; this stays the fallback). Primary path `IDesktopWallpaper`. Convert WebP thumbnails to PNG in `Cache/`.
- Keep awake: dedicated thread that exists only while the setting is on (D-008).
- Each adds a `Capabilities` bool (lib.rs:189 doc-comment style: one doc line saying what and where false) and a stub in `unsupported.rs` returning `PlatformError::Unsupported(..)` (macOS/Linux compile).

### Tray (`tray_menu.rs`, `os_windows/tray.rs`, `lib.rs`, `lifecycle.rs`)
Analog tray.rs 20-77: process-wide handlers installed once via `Once`, current `Wiring` in a `Mutex<Option<Wiring>>`; menu events map `MenuId` to `TrayAction` and call `Arc<dyn Fn(TrayAction)+Send+Sync>`:
```rust
static WIRING: Mutex<Option<Wiring>> = Mutex::new(None);
static HANDLERS: Once = Once::new();
let action = if event.id == wiring.open { TrayAction::Open } else if event.id == wiring.exit { TrayAction::Exit } else { return None };
```
Extend `Wiring` to a map `MenuId -> TrayAction`; `TrayAction` (lib.rs:54-59, currently Open/Exit) gets the new variants; `TrayLabels` (lib.rs:63-68) is replaced by the `ItemSpec` list from the pure `TrayMenuModel` (unit-test each UI-SPEC row, " (Paused)"/" (Closed)", "All" for several monitors). `Tray::apply` diffs by id with `set_text`/`set_enabled`. All menu mutation on the loop thread. Replace constants `OPEN_LABEL`, `CLOSE_APPLICATIONS_LABEL`, `EXIT_LABEL`, `exit_label(app_exit)` (lifecycle.rs:100-110) with service locale keys. Handler routing in `service.rs:2613,2634` (`Event::Tray(...)`), build at `service.rs:1546 build_tray`.

### Portal settings rows (`settings/general.rs`, `wallpaper.rs`, `other.rs`)
Analog general.rs: `startup_options()` (:256-290) returns `Vec<Choice<StartupMode>>` with i18n keys and a `LATER` tip for unavailable modes (remove for Priority/Scheduler, add the confirm dialog); `startup_note(mode, entry_present, legacy, disabled)` (:292-311) pushes `tr("Portal.GeneralSettingPage.ApplicationStartup.<Note>")` lines (add `SchedulerFailed`, `UacRefused`, scheduler/userinit states from the extended `StartupInfo`). Row rules in `row.rs`: a control shows only the value the service broadcast; change is sent as `PortalRequest`/`SettingChange`; a rejection reverts. Constants `SELECT_WIDTH`, `ROW_RADIUS`. Hide-icons row shows live state (not stored); Application Language row is a select over the 25 native names. Add `SETTING_ROWS` (page, legacy key, owner round, status) + a test that every row with owner <= current round is registered through the page's `RowSpec` list.

### `exp/LockScreen/Sucrose.LockScreenSpike/` (exp)
No Rust analog for credential providers. Copy only the experiment layout of `exp/GPUI/Sucrose.Portal`: own `Cargo.toml`, own `Cargo.lock`, excluded from the workspace; plus `crate-type=["cdylib"]`, `+crt-static` in its own `.cargo/config.toml`. Use RESEARCH T7 and `docs/legacy/lock-screen.md`. Must restore originals and never crash LogonUI. Zero product-code edits.

## Shared Patterns
- **unsafe isolation:** only in `sucrose-platform`; every block has `// SAFETY:`; crate has `#![warn(clippy::undocumented_unsafe_blocks)]` (lib.rs:5-7). Source: autostart.rs Key::drop.
- **Errors:** `thiserror` enums in libs (`PlatformError::{Os,Failed,Unsupported}`), `anyhow` in binaries, `tracing::warn!(%error, "...")` structured; no unwrap on I/O/FFI.
- **OS seam:** trait + `SystemX` struct + fake in tests (`StartupOs`/`SystemStartup`, startup.rs:17-41). Use for scheduler, userinit, desktop icons, wallpaper, keep awake so service logic tests need no registry.
- **Capabilities:** every OS feature reported in `Capabilities`, stubs in `unsupported.rs`.
- **IPC:** append requests/events at the end of `PortalRequest`; bump `PORTAL_PROTOCOL_VERSION` (13, portal.rs:21) once per round.
- **i18n:** every user string through `tr()`; new key in yml + `REQUIRED_KEYS`.
- **Tests:** unit tests beside code; fixtures under `tests/fixtures/`; end with fmt, clippy -D warnings, test.

## Later Rounds (one line each, no excerpts)
- B: `crates/sucrose-store` -> analog `crates/sucrose-config` + `sucrose-http`; `apps/sucrose/src/store_ops.rs` -> `library_ops.rs`; Portal `store/` -> `apps/sucrose-portal/src/library/`; ThemeReport dialog -> `apps/sucrose-portal/src/dialogs/`; `sucrose-core/store_marker.rs` -> `sucrose-core/compatible.rs`.
- C: `sucrose-core/{archive,author}.rs` -> `library.rs`/`compatible.rs`; Portal dialogs -> `dialogs/`; `card.rs` menu -> `library/` card; preview GIF -> `sucrose-engine-mf`/`sucrose-engine-gif`.
- D: `apps/sucrose/{cycling,discord,telemetry,logs,backup}.rs` -> `modules.rs` + `settings_host.rs`; Portal System page -> `settings/other.rs`; crash dialog -> `dialogs/`; `sucrose-http/posts` -> sucrose-http (A).
- E: `crates/sucrose-update` -> `install.rs` (download+verify steps); `apps/sucrose-setup` -> `apps/sucrose/src/main.rs`; `xtask/{keys,package,sign,sandbox}` -> `xtask/src/fetch_engines.rs`.
- F: `crates/sucrose-lockscreen` (cdylib) -> A spike + `sucrose-engine-*` FFI crates; elevate verbs -> A `elevate.rs`; Portal Lock Screen dialog -> `dialogs/`.

## No Analog Found
| File | Role | Reason |
|---|---|---|
| Task Scheduler COM wrapper | platform | no COM interface wrapper exists yet; use `windows` crate feature `Win32_System_TaskScheduler` per RESEARCH T4 |
| `IDesktopWallpaper` / WinRT XAML bindings (spike) | platform/exp | no COM/WinRT use yet; RESEARCH T5/T7 |
| Lock-screen credential provider | exp | nothing similar in repo |

## Metadata
**Analog search scope:** apps/sucrose, apps/sucrose-portal, crates/sucrose-platform, crates/sucrose-core, xtask, exp.
**Files scanned:** about 30 listed, 12 read.
**Pattern extraction date:** 2026-12-03

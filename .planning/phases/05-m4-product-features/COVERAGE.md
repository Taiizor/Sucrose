# API Coverage — Phase 5 Round A (Windows system APIs, the shared HTTP client, the Soferity v8 API surface)

> Full coverage by default. Opt-outs are explicit, reasoned decisions. Round A covers 05-01..05-20; Rounds B–F add the rows of their APIs (Soferity store, telemetry, report, upload, release; Discord IPC; the updater and installer) and turn the "not needed yet" rows below into decisions of their own.

| capability | decision | reason |
|---|---|---|
| ureq: one agent with platform roots, https only, timeouts, caps | INTEGRATE | 05-05 |
| ureq: disable_verification | OPT-OUT | explicitly out of scope: SEC-01 and D-40 forbid it; a policy test fails on any use |
| ureq: native-tls backend | OPT-OUT | explicitly out of scope: rustls only (TLS 1.2 and 1.3), no SSL2 or SSL3 (SEC-01) |
| ureq: system proxy discovery | OPT-OUT | not decided yet: ureq 3.5.2 reads a static Windows system proxy only with its feature win-system-proxy, off in the workspace; the maintainer chooses; until then HTTPS_PROXY (FEATURES, 05-05) |
| soferity v8: Kernel/Release read | INTEGRATE | the live TLS test of 05-05 |
| soferity v8: Store.json, Kernel/Pattern, Kernel/File, downloads | OPT-OUT | not needed yet: the store arrives in Round B (STOR-01..05, FMT-05) |
| soferity v8: Optional/Report and Report/Check | OPT-OUT | not needed yet: the theme report arrives in Round B (STOR-05) |
| soferity v8: Optional/Upload/Theme and Check | OPT-OUT | not needed yet: publishing arrives in Round C (THEM-05) |
| soferity v8: Telemetry posts and Exception/Throw | OPT-OUT | not needed yet: Rounds B and D (SVC-05, SVC-06); the opt-outs gate the first write |
| soferity v8: Optional/Feedback | OPT-OUT | explicitly out of scope: the legacy Send Feedback was always disabled and is not ported (UI-SPEC) |
| Win32: GetUserPreferredUILanguages | INTEGRATE | the default language, 05-01 |
| tray-icon/muda: menu, submenu, set_text, set_enabled, set_menu | INTEGRATE | 05-06, 05-07 |
| tray-icon/muda: menu icons and check marks | OPT-OUT | explicitly out of scope: text-only native menu (UI-SPEC Tray menu) |
| Win32: WS_EX_LAYOUTRTL on the tray window | INTEGRATE | 05-07 |
| Win32: ShellExecuteExW open for the issue page | INTEGRATE | 05-06 |
| Task Scheduler COM: logon task with a limited-token principal | INTEGRATE | 05-08 (ITaskService, ITaskFolder, logon trigger, exec action) |
| Task Scheduler COM: highest privileges, stored passwords | OPT-OUT | explicitly out of scope: a per-user logon task with a limited token only (D-35) |
| Win32: ShellExecuteExW runas for typed elevated verbs | INTEGRATE | 05-09 |
| Win32: HKLM Winlogon Userinit read, backup, write, read-back | INTEGRATE | 05-09 (D-36) |
| Win32: SHGetSetSettings and the DefView 0x7402 toggle | INTEGRATE | 05-11 |
| Win32: SetThreadExecutionState, SystemExecutionState read | INTEGRATE | 05-11 |
| Win32: powercfg /requestsoverride | OPT-OUT | not decided yet: out of scope until a measurement shows the Rust CEF or WebView2 engines keep the display on while Stay Awake is off (05-RESEARCH T5 and A10); 05-18 took that measurement as its informational step A10 (2026-12-04): with Stay Awake off and a web video playing, CEF (the release `sucrose.exe`) and WebView2 (`msedgewebview2.exe`) each hold a DISPLAY "Video Wake Lock", so the condition is met and the maintainer decides whether to carry the override over (an explicit elevated action) or drop it (a D-entry); nothing is written until then (`.planning/STATE.md` Pending Todos) |
| Win32: IDesktopWallpaper wallpapers, position, slideshow status | INTEGRATE | 05-12 |
| Win32: IDesktopWallpaper slideshow configuration | OPT-OUT | explicitly out of scope: Sucrose only turns the slideshow off (DESK-09) |
| WinRT: LockScreen SetImageFileAsync and OriginalImageFile | INTEGRATE | spike S0, 05-19 |
| Win32: ICredentialProvider without a tile, class factory | INTEGRATE | spike S1, 05-19 |
| WinRT XAML in LogonUI: Image, WriteableBitmap, IBufferByteAccess | INTEGRATE | spike S1, 05-19 |
| Win32: ICredentialProvider tiles, fields, serialization | OPT-OUT | explicitly out of scope: a dummy provider with no tile loads the DLL only (D-15) |

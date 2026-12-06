# API Coverage — Phase 5 Rounds A and B (Windows system APIs, the shared HTTP client, the Soferity v8 API surface)

> Full coverage by default. Opt-outs are explicit, reasoned decisions. Round A covers 05-01..05-20, Round B 05-21..05-33 (the Soferity store reads, the report and the Download and Search posts); Rounds C–F add the rows of their APIs (upload, the other telemetry, release; Discord IPC; the updater and installer) and turn the "not needed yet" rows below into decisions of their own.

| capability | decision | reason |
|---|---|---|
| ureq: one agent with platform roots, https only, timeouts, caps | INTEGRATE | 05-05 |
| ureq: disable_verification | OPT-OUT | explicitly out of scope: SEC-01 and D-40 forbid it; a policy test fails on any use |
| ureq: native-tls backend | OPT-OUT | explicitly out of scope: rustls only (TLS 1.2 and 1.3), no SSL2 or SSL3 (SEC-01) |
| ureq: system proxy discovery | OPT-OUT | not decided yet: ureq 3.5.2 reads a static Windows system proxy only with its feature win-system-proxy, off in the workspace; the maintainer chooses; until then HTTPS_PROXY (FEATURES, 05-05) |
| soferity v8: Kernel/Release read | INTEGRATE | the live TLS test of 05-05 |
| soferity v8: Store/src/Store.json and Kernel/Pattern | INTEGRATE | 05-22 (STOR-01, STOR-02, FMT-05) |
| soferity v8: Store/<Source>/<Key> SucroseInfo.json, cover and preview files | INTEGRATE | 05-22, 05-24 (STOR-02, STOR-03) |
| soferity v8: Kernel/File listing and file downloads | INTEGRATE | 05-25 (STOR-04): names, paths, origin and sizes checked |
| soferity v8: Kernel/File listing sha as an integrity check | OPT-OUT | explicitly out of scope: the sha is a hash of the size text, not of the content (05-RESEARCH T6 item 9); sizes are checked instead |
| soferity v8: Optional/Report and Report/Check | INTEGRATE | 05-29 (STOR-05); automated tests reach only the fake server (D-03) |
| soferity v8: Optional/Upload/Theme and Check | OPT-OUT | not needed yet: publishing arrives in Round C (THEM-05) |
| soferity v8: Telemetry/Download and Telemetry/Search | INTEGRATE | 05-27, 05-28 (SVC-06 partial): MD5-GUID identity, sent only with TelemetryData on (D-32) |
| soferity v8: Telemetry Analytic, Online, Update and Exception/Throw | OPT-OUT | not needed yet: Round D (SVC-05, SVC-06) and Round E (the Update post) |
| sucrose-http: POST of a JSON body | INTEGRATE | 05-27 (Client::post_json, never retried) |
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
| Win32: powercfg /requestsoverride | OPT-OUT | not decided yet: 05-18 A10 measured a display wake lock on both web engines with Stay Awake off; the maintainer decides to port or drop it (STATE Pending Todos) |
| Win32: IDesktopWallpaper wallpapers, position, slideshow status | INTEGRATE | 05-12 |
| Win32: IDesktopWallpaper slideshow configuration | OPT-OUT | explicitly out of scope: Sucrose only turns the slideshow off (DESK-09) |
| WinRT: LockScreen SetImageFileAsync and OriginalImageFile | INTEGRATE | spike S0, 05-19 |
| Win32: ICredentialProvider without a tile, class factory | INTEGRATE | spike S1, 05-19 |
| WinRT XAML in LogonUI: Image, WriteableBitmap, IBufferByteAccess | INTEGRATE | spike S1, 05-19 |
| Win32: ICredentialProvider tiles, fields, serialization | OPT-OUT | explicitly out of scope: a dummy provider with no tile loads the DLL only (D-15) |

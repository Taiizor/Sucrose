# API Coverage — Phase 5 Rounds A, B, C, D and E (Windows system APIs, the shared HTTP client, the Soferity v8 API surface, theme archives, Discord IPC, the updater, the installer, SignPath)

> Full coverage by default. Opt-outs are explicit, reasoned decisions. Round A covers 05-01..05-20, Round B 05-21..05-33 (the Soferity store reads, the report and the Download and Search posts), Round C 05-38..05-54 (theme upload, archives, the shell thumbnail, the Media Foundation frame grab, the GPUI drop target), Round D 05-55..05-75 (the Online, Analytic and Exception posts, Discord IPC, the save dialog, the crash message box), Round E 05-76..05-99 (the Update post, release downloads, the update signature, the installer and uninstaller OS calls, the Stay Awake override, SignPath, Windows Sandbox), Round F 05-109..05-122 (the lock screen: the credential provider and its registration, the XAML hook in LogonUI, Media Foundation and WASAPI playback inside the DLL, the medium pipe, the WinRT lock-screen picture); Round F adds the rows of their APIs (upload, the other telemetry, release; Discord IPC; the updater and installer) and turn the "not needed yet" rows below into decisions of their own.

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
| soferity v8: Optional/Upload/Theme/Check | INTEGRATE | 05-49 (THEM-05): the daily-limit check before a publish; tests reach only the fake server (D-03) |
| soferity v8: Optional/Upload/Theme/{guid}/{category}/{appVersion} | INTEGRATE | 05-49 (THEM-05): one multipart `file` part, application/zip, at most 90 MiB; the one real upload is 05-54 C7 |
| sucrose-http: POST of one file as multipart/form-data | INTEGRATE | 05-49 (Client::post_file, hand-built, progress and cancel, never retried; no ureq multipart feature) |
| soferity v8: Telemetry/Download and Telemetry/Search | INTEGRATE | 05-27, 05-28; 05-55: the random installation ID (D-43), the store search only (D-44), nothing before the consent answer (D-42) |
| soferity v8: Telemetry/Online | INTEGRATE | 05-57 (SVC-06): Time 1, then every 120..150 s, after the consent answer; tests reach only the fake server (D-03) |
| soferity v8: Telemetry/Analytic | INTEGRATE | 05-58 (SVC-06): the 99 legacy fields with the D-32 placeholders, until the first success, stops after 3 rejections; fake server only |
| soferity v8: Exception/Throw | INTEGRATE | 05-59 (SVC-05): the legacy report, written and sent only with reporting on and answered; fake server only |
| soferity v8: Telemetry/Update | INTEGRATE | 05-79 (SVC-06): AppVersion and UpdateAutoType at each check after the consent answer; fake server in tests; one real post at 05-98 |
| Discord IPC: handshake, SET_ACTIVITY (and a null activity to clear), close | INTEGRATE | 05-66 (SVC-02, D-34): presence only, own frame client over the discord-ipc-N pipes, Canary included |
| Discord IPC: other RPC commands (subscribe, authorize, voice, guild reads) | OPT-OUT | explicitly out of scope: Sucrose only shows a presence (D-34) |
| discord-rich-presence crate | OPT-OUT | not needed: an own client of the documented frames, testable against a fake pipe (planner proposal P5) |
| Win32: IFileSaveDialog (common item dialog) | INTEGRATE | 05-60 (TRAY-02 Create Log File from the tray, legacy SaveFileDialog) |
| Win32: MessageBoxW and MessageBeep | INTEGRATE | 05-61 (SVC-05: the crash dialog's native fallback and error sound, legacy Watchdog) |
| Win32: registry read of HKLM HARDWARE DESCRIPTION System BIOS | INTEGRATE | 05-58 (DeviceModel and ManufacturerBrand of the Analytic and Exception posts, planner proposal P10) |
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
| Win32: powercfg /requestsoverride | INTEGRATE | 05-84 (D-065): add and remove for sucrose.exe and msedgewebview2.exe through the helper, recorded under HKLM Software Sucrose PowerOverride |
| Win32: IDesktopWallpaper wallpapers, position, slideshow status | INTEGRATE | 05-12 |
| Win32: IDesktopWallpaper slideshow configuration | OPT-OUT | explicitly out of scope: Sucrose only turns the slideshow off (DESK-09) |
| WinRT: LockScreen SetImageFileAsync and OriginalImageFile | INTEGRATE | spike S0, 05-19; the still-image fallback and the previous picture, 05-116 |
| Win32: ICredentialProvider without a tile, class factory | INTEGRATE | spike S1, 05-19 |
| WinRT XAML in LogonUI: Image, WriteableBitmap, IBufferByteAccess | INTEGRATE | spike S1, 05-19; the production hook, 05-110 |
| Win32: ICredentialProvider tiles, fields, serialization | OPT-OUT | explicitly out of scope: a dummy provider with no tile loads the DLL only (D-15) |
| zip crate: read (entries, enclosed names, sizes) and write (deflate) | INTEGRATE | 05-40 (validate, extract, compress); default features off, deflate-flate2 only |
| zip crate: AES and ZipCrypto encryption, bzip2, zstd, lzma, xz, deflate64 | OPT-OUT | explicitly out of scope: legacy theme archives are plain deflate; the legacy Encrypt check was commented out |
| Win32: IShellItemImageFactory::GetImage (THUMBNAILONLY, 1024) | INTEGRATE | 05-44 (the cover of Gif and Video themes, legacy ShellObject.Thumbnail) |
| Win32: IShellItemImageFactory icons (no THUMBNAILONLY) | OPT-OUT | explicitly out of scope: legacy took thumbnails only; an icon is never a cover |
| Media Foundation: IMFSourceReader, advanced video processor (seek, scaled RGB32) | INTEGRATE | 05-45 (the generated video preview, D-26) |
| Media Foundation: sink writer / encoding | OPT-OUT | explicitly out of scope: the preview is a GIF encoded by the image crate |
| OLE IDropTarget: CF_HDROP file drops (GPUI) | INTEGRATE | 05-50 (files, .url files, archives onto the library) |
| OLE IDropTarget: CF_UNICODETEXT address drops (gpui-pre-windows patch) | INTEGRATE | 05-51 (LIB-07 URLs, legacy DataFormats.Text with IsUrl): a second crate in the Taiizor/gpui-pre repository of D-059, after the push approval |
| OLE IDropTarget: other text, HTML, FileGroupDescriptorW virtual files | OPT-OUT | explicitly out of scope: the legacy library accepted files and URL text only |
| Win32: recycle bin for a theme folder (trash crate) | INTEGRATE | 05-39 (D-27) |
| Win32: SHGetKnownFolderPath for the folder guard's known folders | INTEGRATE | 05-46 (D-25: profile, Desktop, Documents, Downloads, Program Files x64 and x86, Windows; in sucrose-platform, reported as a capability; 05-48 takes Desktop from it) |
| soferity v8: Release/<tag>/<name> asset downloads with Range | INTEGRATE | 05-80: resumable, rate-limited download (206 read on 2026-12-15 through Cloudflare) |
| soferity v8: Kernel/Download controller route | OPT-OUT | not needed: the static Release route answers Range; the controller serves the same files without range processing |
| ring: Ed25519 verify, PKCS#8 key generation and signing | INTEGRATE | 05-77, 05-78 (D-11, D-12); signing only in xtask and tests |
| sevenz-rust2: read the one installer of an update archive; write it | INTEGRATE | 05-80 (read), 05-92 (write) |
| Win32: WinVerifyTrust leaf signer of any trusted signature | INTEGRATE | 05-80 (D-11: SignPath Foundation when trusted) |
| Win32: IShellLinkW and IPersistFile shortcuts | INTEGRATE | 05-85 (D-04 takeover, D-10 removal) |
| Win32: HKCU Uninstall\Sucrose key | INTEGRATE | 05-85, 05-87, 05-90 (legacy values, removal) |
| Win32: Toolhelp32, QueryFullProcessImageNameW, TerminateProcess | INTEGRATE | 05-85 (processes by image path) |
| Task Scheduler COM: delete the C# task | INTEGRATE | 05-85, 05-87 (D-05 conversion, setup only) |
| Win32: HKCU UserGpuPreferences values by folder prefix | INTEGRATE | 05-85, 05-87, 05-90 (D-10) |
| embed-resource: VERSIONINFO and icon resources | INTEGRATE | 05-91 (the SignPath metadata condition) |
| SignPath: submit-signing-request action, its token, project and policy inputs | INTEGRATE | 05-92 (D-14): api-token, organization-id, project-slug, policy, artifact configuration, artifact id, wait, output, version; run once at 05-98 |
| SignPath: connector-url, github-token, skip-decompress and timeout inputs | OPT-OUT | not needed: the defaults fit (the GitHub.com connector, the workflow token) |
| SignPath REST API outside the action (approvals, request queries) | OPT-OUT | explicitly out of scope: every release is approved by hand in SignPath (Foundation rule) |
| GitHub Actions: upload-artifact v7 and download-artifact v8 | INTEGRATE | 05-92 |
| GitHub Releases: create or publish a release | OPT-OUT | explicitly out of scope: publishing is the maintainer's release decision (D-06) |
| Windows Sandbox: .wsb MappedFolders, LogonCommand, Networking | INTEGRATE | 05-93 (D-08), opened by the maintainer at 05-99 |
| Windows Sandbox: wsb command line (start, exec, share) | OPT-OUT | not needed: the maintainer opens the .wsb; no agent drives the Sandbox (D-08) |
| Microsoft Visual C++ Redistributable download and install | INTEGRATE | 05-89 (the setup, with the Microsoft signature check; ENG-06's address) |
| WinRT: LockScreen GetImageStream | INTEGRATE | 05-116: the previous picture when OriginalImageFile names no readable file (the D-055 defect) |
| WinRT: LockScreen SetImageStreamAsync and the image feed calls | OPT-OUT | not needed: the still picture is a file Sucrose renders; image feeds are a slideshow API |
| Win32: credential provider registration in HKLM (64-bit view) | INTEGRATE | 05-112: written last and read back by lock-apply, removed first by lock-remove |
| Win32: one-shot named pipe, identification-only client, client image check | INTEGRATE | 05-112: the medium from the service to the elevated helper, no path |
| Win32: IsWow64Process2, PE machine, MoveFileExW delay until reboot | INTEGRATE | 05-112: the architecture rule and a DLL in use at Off |
| Win32: WH_GETMESSAGE thread hook and EnumWindows inside LogonUI | INTEGRATE | 05-110 (ported from the spike and the Windhawk mod, D-19) |
| Media Foundation: source reader playback, D3D11 hardware, software fallback | INTEGRATE | 05-111 (inside the lock screen DLL) |
| Media Foundation: audio stream to float PCM | INTEGRATE | 05-111 (the sound when Mute is off) |
| WASAPI: IAudioClient shared render on the default endpoint | INTEGRATE | 05-111 (legacy AudioEngine) |
| WASAPI: exclusive mode, other endpoints | OPT-OUT | not needed: legacy played on the default device in shared mode |
| image crate: GIF decoding into frames | INTEGRATE | 05-110 (the lock screen GIF, pure Rust inside LogonUI) |
| WIC: GIF decoding inside LogonUI | OPT-OUT | explicitly out of scope: a pure-Rust decoder parses the untrusted GIF as SYSTEM (D-069) |

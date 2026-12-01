# API Coverage — Phase 4 Round A (CEF, Windows system APIs, the legacy web wallpaper JavaScript API)

> Full coverage by default. Opt-outs are explicit, reasoned decisions. Round A covers D-31 slice 1; Rounds B–E add the rows of their engines and APIs (WebView2, libVLC, Media Foundation, WASAPI, GSMTC, …) and turn the "not needed yet" rows below into decisions of their own.

| capability | decision | reason |
|---|---|---|
| cef: execute_process for subprocesses (04-01) | INTEGRATE | |
| cef: initialize and shutdown with CefSettings (04-02, 04-07, 04-08) | INTEGRATE | settings used: no_sandbox, external_message_pump, browser_subprocess_path, cache paths, log_file, locale, persist_session_cookies, remote_debugging_port, ignore_certificate_errors |
| cef: windowed child browser, WindowInfo::set_as_child (04-02) | INTEGRATE | |
| cef: external message pump (04-02) | INTEGRATE | |
| cef: windowless (off-screen) rendering | OPT-OUT | explicitly out of scope: the windowed child was chosen (no frame copy, no paint callbacks; research Alternatives Considered) |
| cef: multi_threaded_message_loop | OPT-OUT | explicitly out of scope: the external pump on the surface thread is used and the two are not mixed (research Findings 1) |
| cef: scheme handler and resource handler with Range (04-06) | INTEGRATE | |
| cef: ExecuteJavaScript on the main frame, load handler OnLoadEnd (04-09) | INTEGRATE | |
| cef: life span, download, context menu, keyboard handlers | INTEGRATE | |
| cef: ShowDevTools and the remote debugging port (04-08, 04-17) | INTEGRATE | |
| cef: command-line processing for Chromium switches (04-08) | INTEGRATE | |
| cef: SendMouseWheelEvent for forwarded input (04-19) | INTEGRATE | |
| cef: SetAudioMuted and per-browser volume | OPT-OUT | not needed yet: the per-wallpaper volume (D-06) arrives in Round B/C |
| cef: WasHidden / WasResized | OPT-OUT | not applicable: documented for windowless rendering only (research Pitfall 4) |
| cef: DevTools protocol methods (lifecycle, evaluate, scripts) | OPT-OUT | not needed yet (Page.setWebLifecycleState, Runtime.evaluate, Page.addScriptToEvaluateOnNewDocument): Heavy pause is Round D, web Duplicate sync is Round C |
| cef: OnBeforeResourceLoad Referer fill for youtube.com | OPT-OUT | not needed yet: YouTube arrives in Round B (research Findings 12) |
| cef: OnCertificateError override | OPT-OUT | explicitly out of scope: the default reject is the D-12 behaviour; only ignore_certificate_errors is used for the opt-in switch |
| cef: sandbox | OPT-OUT | explicitly out of scope: the legacy no-sandbox default is kept (D-021) and the crate's sandbox feature is off |
| cef: JS bindings, message router, host objects | OPT-OUT | explicitly out of scope: the legacy API is one-way script strings; a page-to-host channel is a research anti-pattern |
| Win32: WinVerifyTrust with the Microsoft root chain policy (04-18) | INTEGRATE | |
| Win32: ShellExecuteEx for the Microsoft installer (UAC by Windows) (04-18) | INTEGRATE | |
| Win32: RegisterRawInputDevices and GetRawInputData (04-19) | INTEGRATE | |
| Win32: registry read of the VC++ Runtimes keys (04-12) | INTEGRATE | |
| Win32: GetLocalTime and GlobalMemoryStatusEx (04-10, 04-11) | INTEGRATE | |
| PDH: Processor % Processor Time, _Total and per core (04-11) | INTEGRATE | |
| PDH: GPU Engine, Network Interface, LogicalDisk, PhysicalDisk | OPT-OUT | not needed yet: Graphic, Network and Storage groups arrive in Round D (WAPI-03) |
| WMI (wmi crate): Win32_BIOS, Win32_BaseBoard, Win32_Processor (04-11) | INTEGRATE | |
| WMI: Win32_Battery, Win32_LogicalDisk, Win32_ProcessStartTrace | OPT-OUT | not needed yet: Battery and Storage in Round D, process events in Round D (D-36 spike) |
| WASAPI loopback, GlobalSystemMediaTransportControls | OPT-OUT | not needed yet: audio spectrum and now playing arrive in Round B (WAPI-05, WAPI-06) |
| WebView2 (webview2-com) | OPT-OUT | not needed yet: slice 2, Round B |
| Legacy JS API: PropertyListener calls and filedropdown lists (04-09) | INTEGRATE | |
| Legacy JS API: the six non-data SucroseCompatible keys (04-09) | INTEGRATE | LoopMode, ThemeType, SystemTheme, ShuffleMode, StretchMode, VolumeLevel |
| Legacy JS API: Round A data keys (04-10, 04-11) | INTEGRATE | SystemDate, SystemProcessor, SystemMemory, SystemBios, SystemMotherboard |
| Legacy JS API: SucroseCompatible SystemAudio | OPT-OUT | not needed yet: Round B (WAPI-05, WAPI-06) |
| Legacy JS API: Round D data keys | OPT-OUT | SystemGraphic, SystemNetwork, SystemStorage, SystemBattery; not needed yet: Round D (WAPI-03) |
| Legacy JS API: generated-page functions | OPT-OUT | GifContent, VideoContent, YouTubeContent pages; not needed yet: generated pages arrive in Round B (WAPI-08); SucrosePause and SucrosePlay are already called when a page defines them (04-09) |

## Round B (D-31 slices 2 and 3: WebView2, Windows audio and media session APIs, Direct2D, the YouTube IFrame API)

> Same rule: full coverage by default, every opt-out reasoned. The Round A rows above stay as written; where a Round B row decides a capability that Round A marked "not needed yet", the Round B row is the decision.

| capability | decision | reason |
|---|---|---|
| webview2: runtime version for detection (04-22) | INTEGRATE | GetAvailableCoreWebView2BrowserVersionString, no WebView created |
| webview2: environment with options (04-22, 04-25) | INTEGRATE | user data folder, language, extensions and crash reporting off, AdditionalBrowserArguments |
| webview2: controller as a child of the surface (04-22) | INTEGRATE | bounds, RasterizationScale, raw-pixel BoundsMode, black background, Close |
| webview2: WebResourceRequested responses for the origin (04-22, 04-23) | INTEGRATE | AddWebResourceRequestedFilter, CreateWebResourceResponse, Range |
| webview2: request header edit for youtube hosts (04-35) | INTEGRATE | Referer filled only when missing |
| webview2: SetVirtualHostNameToFolderMapping | OPT-OUT | explicitly out of scope: one folder per host would split the D-14 single origin; media over it is documented as slow |
| webview2: Navigate and NavigationCompleted (04-22) | INTEGRATE | HttpStatusCode decides the page calls |
| webview2: ExecuteScript for the page calls (04-24) | INTEGRATE | |
| webview2: AddScriptToExecuteOnDocumentCreated | OPT-OUT | not needed yet: the web Duplicate time-base shim is Round C (D-04) |
| webview2: DevTools, context menu and accelerator settings (04-25) | INTEGRATE | AreDevToolsEnabled, AreDefaultContextMenusEnabled, AcceleratorKeyPressed |
| webview2: OpenDevToolsWindow (04-25) | INTEGRATE | only on the Portal's Open DevTools (D-13) |
| webview2: ServerCertificateErrorDetected AlwaysAllow (04-25) | INTEGRATE | only with the opt-in switch (D-12) |
| webview2: DownloadStarting cancel (04-22) | INTEGRATE | legacy |
| webview2: Input.dispatchMouseEvent for the wheel (04-25) | INTEGRATE | CallDevToolsProtocolMethod |
| webview2: TrySuspend and Resume | OPT-OUT | not needed yet: Heavy pause is Round D (D-22); Light pause runs inside the page |
| webview2: IsMuted and audio state | OPT-OUT | not needed yet: Web and URL page volume and the sound rules are Round D; generated pages set their media volume in the page |
| webview2: host objects and web messages | OPT-OUT | explicitly out of scope: the legacy API is one-way script strings; a page-to-host channel is a research anti-pattern |
| webview2: ProcessFailed handling | OPT-OUT | not needed yet: a failed browser process ends the renderer, which the Phase 2 supervisor restarts |
| cef: Referer fill in OnBeforeResourceLoad (04-35) | INTEGRATE | decides the Round A "not needed yet" row; only a missing Referer, only youtube hosts |
| cef: SetAudioMuted / browser volume, Round B decision | OPT-OUT | not needed yet: generated pages set their media volume in the page (04-33); Web and URL page volume is Round D |
| wasapi: loopback capture of the default render device (04-28) | INTEGRATE | IAudioClient loopback, IAudioCaptureClient, IMMNotificationClient device change; decides the Round A row |
| gsmtc: current media session and its change events (04-29) | INTEGRATE | media properties, playback info, timeline, thumbnail stream; decides the Round A row |
| gsmtc: playback control commands | OPT-OUT | explicitly out of scope: the legacy API only reports now-playing data; Sucrose never controls another app's playback |
| direct2d: HwndRenderTarget presenter (04-30) | INTEGRATE | D2D1CreateFactory, CreateBitmap, CopyFromMemory, DrawBitmap |
| gdi: StretchDIBits fallback presenter (04-31) | INTEGRATE | |
| image: GIF, APNG and animated WebP decoding (04-30, 04-32) | INTEGRATE | also GIF and lossless WebP encoding for the generated fixtures |
| youtube iframe api: the legacy player calls (04-35) | INTEGRATE | YT.Player with the legacy playerVars, loadPlaylist, playVideoAt, setLoop, setShuffle, setVolume, play/pause, state and error events |
| youtube iframe api: getCurrentTime and seekTo for clock sync | OPT-OUT | not needed yet: Duplicate sync is Round C (D-04) |
| youtube data api | OPT-OUT | explicitly out of scope: no API key, as in the legacy app (TYPE-05) |
| legacy js api: SucroseCompatible SystemAudio (04-28, 04-29) | INTEGRATE | decides the Round A row |
| legacy js api: GifContent, VideoContent, YouTubeContent pages (04-33, 04-35) | INTEGRATE | decides the Round A row |
| microsoft: WebView2 Evergreen Bootstrapper install (04-27) | INTEGRATE | download over HTTPS, Authenticode-verified, run with /silent /install |

## Round C (D-31 slices 4 and 5: Windows display configuration and core audio sessions, document-start scripts, the YouTube clock calls, GPUI windows, the legacy property system)

> Same rule: full coverage by default, every opt-out reasoned. The rows above stay as written; where a Round C row decides a capability an earlier round marked "not needed yet", the Round C row is the decision.

| capability | decision | reason |
|---|---|---|
| display config: QueryDisplayConfig, DisplayConfigGetDeviceInfo (04-40) | INTEGRATE | GetDisplayConfigBufferSizes and the source and target names: monitorDevicePath, the EDID ids and the friendly name for the stable monitor id (D-08, D-042) |
| windows display config: SetDisplayConfig | OPT-OUT | explicitly out of scope: Sucrose reads the monitor layout and never changes it |
| shell: SHAppBarMessage ABM_GETTASKBARPOS | OPT-OUT | not needed: the editor finds the taskbar edge where the work area is smaller than the monitor rectangle (04-48) |
| webview2: AddScriptToExecuteOnDocumentCreated (04-44) | INTEGRATE | the time-base shim of Web and URL pages in Duplicate (D-04, D-043); decides the Round B row |
| cef: CDP Page.addScriptToEvaluateOnNewDocument (04-44) | INTEGRATE | through the browser host in process; the same shim; decides the Round C part of the Round A row; Page.setWebLifecycleState and Runtime.evaluate stay with Heavy pause in Round D |
| youtube iframe api: getCurrentTime and seekTo for clock sync (04-44) | INTEGRATE | decides the Round B row |
| core audio: session enumeration and per-session volume (04-51) | INTEGRATE | IAudioSessionManager2, IAudioSessionControl2 process id, ISimpleAudioVolume volume and mute: the Sucrose set's volume and the followers' silence of Web and URL pages (D-06, D-04) |
| core audio: IAudioSessionNotification session-created events | OPT-OUT | not needed yet: a bounded 2 s re-apply runs only while a level is set; Round D may use the events for PLAY-04 |
| toolhelp: CreateToolhelp32Snapshot parent ids (04-51) | INTEGRATE | the renderer's process tree for its audio sessions |
| cef: SetAudioMuted and per-browser volume, Round C decision | OPT-OUT | the audio sessions of the renderer tree serve both web engines the same way (04-51); generated pages keep their in-page volume |
| webview2: IsMuted and audio state, Round C decision | OPT-OUT | the same reason as the CEF row |
| gpui: a second window, its bounds, the native path prompt (04-48, 04-53) | INTEGRATE | opened from the running app, bounds read back: the properties editor window (D-18) and filedropdown's Select a file |
| gpui-component: radio, stepper, popover, color_picker (04-46, 04-52) | INTEGRATE | Placement Mode, numberbox, colorpicker |
| platform: screen color picker (Eye Dropper) | OPT-OUT | not needed: no OS capability is implemented, so the button is not drawn (UI-SPEC, D-002: never faked) |
| mpv: property writes from property sets (04-50) | INTEGRATE | the legacy raw property names, except REFUSED_PROPERTIES (file writes, scripts, shaders, IPC) |
| legacy js api: live PropertyListener calls (04-48, 04-49) | INTEGRATE | over IPC instead of the legacy delta watcher files (PROP-02) |
| legacy property files: one-time import of the C# copies (04-48) | INTEGRATE | from Cache\Properties; delta files skipped, the C# folder never written (D-20) |
| legacy vlc property set | OPT-OUT | not needed yet: libVLC arrives in Round E (PROP-05) |

## Round D (D-31 slice 6: Windows session and power notifications, performance counters and system queries, the network and audio session APIs, web engine suspend and mute)

> Same rule: full coverage by default, every opt-out reasoned. The rows above stay as written; where a Round D row decides a capability an earlier round marked "not needed yet", the Round D row is the decision.

| capability | decision | reason |
|---|---|---|
| wts: WTSRegisterSessionNotification and WM_WTSSESSION_CHANGE (04-59) | INTEGRATE | lock, unlock, console and remote connect and disconnect, logon and logoff |
| wts: WTSGetActiveConsoleSessionId and SM_REMOTESESSION (04-59) | INTEGRATE | the state at start |
| power: RegisterSuspendResumeNotification, WM_POWERBROADCAST (04-59) | INTEGRATE | also reports on Modern Standby machines |
| power: RegisterPowerSettingNotification (battery saver, power source) | OPT-OUT | not needed: the legacy 1 s polls of GetSystemPowerStatus keep the legacy debounce |
| user32: SystemParametersInfo SPI_GETSCREENSAVERRUNNING (04-59) | INTEGRATE | |
| wmi: Win32_ProcessStartTrace (04-60) | INTEGRATE | the D-36 spike; when a non-elevated subscription is refused the ToolHelp snapshot row applies instead; decides the Round A row |
| toolhelp: process snapshot with executable names (04-60) | INTEGRATE | Remote and Virtual every 2 s only while armed (D-36) |
| pdh: GPU Engine wildcard counters (04-61) | INTEGRATE | per adapter LUID, 3D engines; decides the Round A row |
| dxgi: adapter description and vendor id (04-61) | INTEGRATE | |
| kernel32: GetSystemPowerStatus (04-62) | INTEGRATE | battery and battery saver rules and payload |
| powrprof: PowerGetActiveScheme; registry EnergySaverState (04-62) | INTEGRATE | the legacy Battery payload keys |
| wmi: Win32_Battery (04-62) and Win32_LogicalDisk (04-64) | INTEGRATE | decides the Round A rows |
| pdh: Network Interface counters and object items (04-63) | INTEGRATE | decides the Round A row |
| iphlpapi: IcmpSendEcho; TCP port 80 fallback (04-63) | INTEGRATE | the legacy ping |
| pdh: LogicalDisk and PhysicalDisk counters (04-64) | INTEGRATE | decides the Round A row |
| user32: PrintWindow with PW_RENDERFULLCONTENT (04-65) | INTEGRATE | the held frame of Heavy pause |
| mpv: stop and loadfile with start, exact seek (04-65) | INTEGRATE | Heavy releases the decoder and video output; measured against Light |
| mpv: dropping only the video track (vid=no) | OPT-OUT | not usable: a silent video or a follower would be left without a selected stream and mpv ends the file |
| webview2: TrySuspend and IsVisible (04-66) | INTEGRATE | Heavy; decides the Round B row |
| webview2: CapturePreview; cef: CDP Page.captureScreenshot; mpv: screenshot-raw | OPT-OUT | not needed unless PrintWindow returns a black frame for that engine (04-65 or 04-66 then integrates it) |
| cef: CDP Page.setWebLifecycleState and Emulation.setCPUThrottlingRate (04-66) | INTEGRATE | Heavy; decides the Round C row |
| cef: WasHidden | OPT-OUT | stays: documented for windowless rendering only |
| cef: SetAudioMuted (04-67) | INTEGRATE | every web mute; decides the earlier rows |
| webview2: IsMuted (04-67) | INTEGRATE | every web mute; decides the earlier rows |
| cef and webview2: per-browser volume level | OPT-OUT | the 0..100 level stays on the renderer's audio sessions (maintainer, D-045) |
| core audio: other applications' session state and volume (04-68) | INTEGRATE | the others-silent rule, read only |
| core audio: IAudioSessionNotification and session events | OPT-OUT | not needed: the legacy poll at VolumeSilentSensitivity seconds |
| legacy js api: Graphic, Network, Storage, Battery groups (04-61..04-64) | INTEGRATE | decides the Round A rows |
## Round E (D-31 slices 7 and 8: libVLC, Media Foundation's media engine, Win32 window embedding for Application wallpapers, the core audio peak meter)

> Same rule: full coverage by default, every opt-out reasoned. The rows above stay as written; where a Round E row decides a capability an earlier round marked "not needed yet", the Round E row is the decision.

| capability | decision | reason |
|---|---|---|
| libvlc: libvlc_new, release, get_version, errmsg (04-72) | INTEGRATE | the legacy options plus --ignore-config, --no-video-title-show and --quiet; a library whose major version is not 3 is refused |
| libvlc: media from a path, add_option, tracks_get (04-72, 04-74) | INTEGRATE | :input-repeat=65535 for loop, :avcodec-hw from hardware acceleration, the video frame rate for the clock |
| libvlc: media player set_hwnd, play, stop, set_pause, get_state (04-72, 04-74) | INTEGRATE | embedded in the desktop surface; stop, then play and set_time, for Heavy pause |
| libvlc: get_time, set_time, get_length, set_rate, get_rate (04-74) | INTEGRATE | the master clock and the follower correction (D-030) |
| libvlc: event manager, Vout, Playing, EndReached, Error, TimeChanged (04-72) | INTEGRATE | events only forwarded to a channel; no libVLC call inside a callback |
| libvlc: audio volume and audio track selection (04-74) | INTEGRATE | the global volume and the per-wallpaper volume; a follower's audio track off (D-02) |
| libvlc: audio output selection (04-72 binding) | INTEGRATE | bound; used only if the 04-74 measurement shows libVLC's volume moves the Windows session level |
| libvlc: audio mute | OPT-OUT | explicitly out of scope: a session mute is remembered per executable (D-045); silence is a volume or a track |
| libvlc: aspect ratio, crop geometry, scale (04-74) | INTEGRATE | the legacy stretch mapping (DESK-05) |
| libvlc: adjust filter int and float (04-75) | INTEGRATE | the legacy VLC property set (PROP-05); decides the Round C row |
| libvlc: key and mouse input off (04-72) | INTEGRATE | the legacy player settings |
| libvlc: media lists, discoverers, renderers, VLM, dialogs | OPT-OUT | not needed: one local file per wallpaper; no playlists, network discovery, casting or streaming |
| libvlc: log callback (libvlc_log_set) | OPT-OUT | not needed: --quiet and the error events give the reasons; va_list formatting would add unsafe code without a use |
| libvlc: snapshots, video callbacks, equalizer | OPT-OUT | not needed: the surface captures the held frame (D-044); the legacy had no audio processing |
| media foundation: MFStartup, IMFMediaEngineClassFactory (04-76) | INTEGRATE | the built-in video player (D-006) |
| media foundation: playback HWND or DXGI frame server (04-76) | INTEGRATE | the mode that shows a picture in the layered surface, recorded in D-048 |
| media foundation: IMFMediaEngineNotify events (04-76) | INTEGRATE | first frame, error with the codec hint, ended, seeked, loaded metadata |
| media foundation: SetSource, Play, Pause, SetLoop, SetVolume (04-76, 04-77) | INTEGRATE | |
| media foundation: GetCurrentTime, SetCurrentTime, SetPlaybackRate (04-77) | INTEGRATE | the clock (D-030), with GetDuration |
| media foundation: UpdateVideoStream, GetNativeVideoSize (04-77) | INTEGRATE | the stretch rectangles shared with the built-in GIF renderer (DESK-05) |
| media foundation: SetStreamSelection for the audio stream (04-77) | INTEGRATE | a follower opens no audio (D-02) |
| media foundation: Shutdown and re-create for Heavy pause (04-77) | INTEGRATE | the decoder and output are released, the position kept (D-044) |
| media foundation: SetMuted (04-77, 04-82) | INTEGRATE | a follower and a volume of 0 are muted with the media engine's mute and the audio stream deselected, never a session (D-045, D-048; Player::set_muted) |
| media foundation: protected content (OPM, EME, PMP) | OPT-OUT | not needed: wallpaper files are local unprotected media |
| win32: CreateProcess into a kill-on-close job for Application themes (04-78) | INTEGRATE | no shell, no elevation, Arguments as one quoted argument (D-30) |
| win32: SetWinEventHook show, create, destroy, location change (04-78, 04-79) | INTEGRATE | window discovery and the correction cap (D-29, Pitfall 13) |
| win32: SetParent, window styles, SetWindowPos, ShowWindow (04-78) | INTEGRATE | the embed without activation |
| win32: BM_CLICK on the app's own "Play!" button (04-79) | INTEGRATE | legacy compatibility (D-29) |
| win32: PostMessage of the legacy input messages to the app (04-80) | INTEGRATE | WAPI-07 |
| win32: ITaskbarList DeleteTab | OPT-OUT | not needed: an embedded child window has no taskbar button |
| win32: UserGpuPreferences for the app's executable | OPT-OUT | explicitly out of scope: the legacy wrote it for its own engine exe only; Sucrose does not change a user app's settings |
| core audio: IAudioMeterInformation peak, read-only (04-73) | INTEGRATE | cargo xtask audio-probe, measurement only |
| user32: WM_SYSCOMMAND SC_SCREENSAVE (04-81 probe) | INTEGRATE | a test probe of the S5 re-check only, never called by Sucrose |
| winmm: PlaySound in the test app (04-78) | INTEGRATE | the app-sound fixture only |
| libmpv: options and option-info/<name> properties (04-84, ignored test only) | INTEGRATE | the deny-list sweep against the pinned build (T-04-110) |
| webview2: RemoveScriptToExecuteOnDocumentCreated (04-89) | INTEGRATE | the page-volume script is registered again with the current level (FLAG-04-51) |

## 04-82 (the built-in player's frame-server mode, D-048 amendment of 2026-12-01)

> Same rule. These rows decide the 04-76 row "playback HWND or DXGI frame server" (frame server) and replace the 04-77 UpdateVideoStream row for the built-in player.

| capability | decision | reason |
|---|---|---|
| media foundation: frame-server mode, DXGI_MANAGER, VIDEO_OUTPUT_FORMAT (04-82) | INTEGRATE | MF_MEDIA_ENGINE_DXGI_MANAGER and MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT; Sucrose draws every frame, so Fill stretches (DESK-05) |
| media foundation: MFCreateDXGIDeviceManager, ResetDevice (04-82) | INTEGRATE | the player's D3D11 device shared with the media engine; ResetDevice again after a lost device |
| media foundation: OnVideoStreamTick, TransferVideoFrame (04-82) | INTEGRATE | a new frame per display refresh into a native-size frame texture |
| media foundation: UpdateVideoStream in the frame-server mode | OPT-OUT | not needed: Sucrose places and stretches the frame with sucrose_engine::fit itself |
| media foundation: MF_MEDIA_ENGINE_PLAYBACK_VISUAL (DirectComposition) | OPT-OUT | explicitly out of scope: PrintWindow cannot read it in the nested surface, the Heavy held frame broke (debug mf-stretch-placement-wrong) |
| d3d11: D3D11CreateDevice, ID3D11Multithread, CreateTexture2D (04-82) | INTEGRATE | BGRA and video support, multithread protection for the media engine, the frame texture |
| dxgi: bitblt swap chain on the player's window, Present, WaitForVBlank (04-82) | INTEGRATE | CreateSwapChainForHwnd, ResizeBuffers, GetContainingOutput, MakeWindowAssociation; paced by the display; PrintWindow reads the bitblt model |
| dxgi: SEQUENTIAL and FLIP_SEQUENTIAL swap effects (04-82) | INTEGRATE | only as the tracer's readback fallbacks; the effect that reads back is recorded in D-048 |
| direct2d: device context on DXGI surfaces, DrawBitmap (04-82) | INTEGRATE | ID2D1Factory1, CreateBitmapFromDxgiSurface; the GIF presenter's fit drawing applied to the video frame |

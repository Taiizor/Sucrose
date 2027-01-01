# API Coverage — libmpv render API (Phase 6 Round A)

> Full coverage by default. Opt-outs are explicit, reasoned decisions. The detector fired on "Apple SDK" (a build requirement, not a service); the one API surface Round A newly integrates is libmpv's render API (render.h, render_gl.h) for the macOS player of 06-06 and 06-07. No external web service is integrated in Round A.

| capability | decision | reason |
|---|---|---|
| mpv_render_context_create | INTEGRATE | |
| mpv_render_context_set_update_callback | INTEGRATE | |
| mpv_render_context_update | INTEGRATE | |
| mpv_render_context_render | INTEGRATE | |
| mpv_render_context_report_swap | INTEGRATE | |
| mpv_render_context_free | INTEGRATE | |
| MPV_RENDER_PARAM_API_TYPE opengl | INTEGRATE | |
| MPV_RENDER_PARAM_OPENGL_INIT_PARAMS | INTEGRATE | |
| MPV_RENDER_PARAM_OPENGL_FBO | INTEGRATE | |
| MPV_RENDER_PARAM_FLIP_Y | INTEGRATE | |
| MPV_RENDER_PARAM_API_TYPE sw (SW_SIZE, SW_FORMAT, SW_STRIDE, SW_POINTER) | OPT-OUT | conditional: added only when 06-PROBE.md finds no OpenGL context on macos-latest (06-07 Task 3) |
| mpv_render_context_set_parameter | OPT-OUT | not needed: Round A sets no runtime parameter (ICC profile, ambient light) on macOS |
| mpv_render_context_get_info | OPT-OUT | not needed: frames are drawn when mpv signals them; the next frame time is not used |
| MPV_RENDER_PARAM_ADVANCED_CONTROL | OPT-OUT | not needed: one view per renderer, mpv's default threading is enough |
| MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME | OPT-OUT | not needed: the default (render blocks until the frame's time) is what a wallpaper wants |
| MPV_RENDER_PARAM_DEPTH, ICC_PROFILE, AMBIENT_LIGHT | OPT-OUT | not needed in Round A: colour management on macOS is a real-Mac item, revisited with the real GPU |
| SMAppService.agent(plistName:) register, unregister, status (Round B, 06-23) | INTEGRATE | |
| SMAppService.statusForLegacyURL (Round B, 06-23) | INTEGRATE | |
| SMAppService.openSystemSettingsLoginItems (Round B) | OPT-OUT | the login items pane is opened by the fixed address of SettingsPane (06-16), which has a fallback when it does not open |
| SMAppService.mainApp, loginItem, daemon (Round B) | OPT-OUT | not needed: Sucrose starts through its own LaunchAgent label (D-07, D-34), needs no helper app and no root daemon |
| WKURLSchemeHandler start and stop with Range replies (Round C, 06-38) | INTEGRATE | |
| WKUserContentController, WKUserScript at document start (Round C, 06-38, 06-39) | INTEGRATE | |
| WKScriptMessageHandler (Round C) | OPT-OUT | not needed: every call goes from the engine to the page, and no page reports back; the YouTube test reads what the page draws (06-41) |
| WKWebsiteDataStore forIdentifier and nonPersistent (Round C, 06-39) | INTEGRATE | |
| WKNavigationDelegate policy, load end and failure (Round C, 06-38) | INTEGRATE | |
| WKNavigationDelegate server trust and content process end (Round C, 06-39) | INTEGRATE | |
| WKUIDelegate windows, dialogs, capture, motion, all refused (Round C, 06-39) | INTEGRATE | |
| WKWebView evaluateJavaScript, callAsyncJavaScript (Round C) | INTEGRATE | |
| WKWebView customUserAgent, isInspectable (Round C) | INTEGRATE | |
| WKWebView setAllMediaPlaybackSuspended (Round C, 06-39) | INTEGRATE | |
| WKWebView loadSimulatedRequest (Round C, 06-38) | OPT-OUT | conditional: used for the YouTube page only when c_webkit_youtube of 06-PROBE.md shows that the scheme page is refused |
| WKDownload (Round C) | OPT-OUT | a wallpaper page may not download: the navigation policy cancels it, as in the other web engines |
| WKWebView takeSnapshot, createPDF, find, printing, interactionState (Round C) | OPT-OUT | not needed: the held picture comes from the window server (06-11) and a wallpaper has no print or find command |
| WKContentRuleList, WKWebExtension (Round C) | OPT-OUT | not needed: no engine of Sucrose blocks content or loads extensions |
| AVQueuePlayer, AVPlayerItem, AVPlayerLayer, AVPlayerLooper (Round C, 06-42) | INTEGRATE | |
| CMTimebase of the player item (Round C, 06-42) | INTEGRATE | |
| AVPlayer volume, isMuted, rate, seek with tolerance (Round C, 06-42) | INTEGRATE | |
| AVAssetTrack nominalFrameRate, naturalSize, preferredTransform (Round C, 06-42) | INTEGRATE | |
| AVVideoComposition and Core Image filters (Round C) | OPT-OUT | the Windows built-in player has no picture controls either; the file keeps the look the system gives it |
| AVPictureInPictureController, external playback, AVPlayerView controls (Round C) | OPT-OUT | not needed: a wallpaper has no controls and is never sent to another screen |
| libvlc_media_player_set_nsobject (Round C, bound in 06-33, called in 06-44) | INTEGRATE | |
| libvlc_audio_set_volume on macOS, cube root of the level (Round C, 06-44) | INTEGRATE | |
| libvlc_video_set_callbacks and output callbacks (Round C) | OPT-OUT | not needed: libVLC draws into the NSView itself (c_vlc_draws); its own drawing keeps hardware decoding possible |
| CEF on macOS: child view, external message pump, scheme (Round C, 06-36) | INTEGRATE | |
| CEF on macOS: permission handler, lifecycle freeze (Round C, 06-36) | INTEGRATE | |
| CEF off-screen rendering and the views framework on macOS (Round C) | OPT-OUT | not needed: the browser is a child view of the surface, as it is a child window on Windows |
| CEF sandbox on macOS (Round C) | OPT-OUT | the Windows build runs without it too; the helper signing it needs is looked at with the real signature in Round E |
| CGDataProvider, CGImage, CALayer contents, CATransaction (Round C, 06-45) | INTEGRATE | |
| NSProcessInfo activity (Round C, 06-47) | OPT-OUT | conditional: built only when c_app_nap of 06-PROBE.md shows a gap above 100 ms |
| AudioHardwareCreateProcessTap and Destroy (Round D, 06-60) | INTEGRATE | |
| AudioHardware aggregate device around a tap, its IO proc (Round D, 06-60) | INTEGRATE | |
| Core Audio process object list and running output (Round D, 06-59) | INTEGRATE | |
| CATapDescription mute behaviour and device lists (Round D) | OPT-OUT | Sucrose changes nobody's sound: the tap mutes nothing and names no device |
| TCCAccessPreflight and TCCAccessRequest (Round D, 06-61) | INTEGRATE | |
| IOKit registry: graphics, storage, battery, firmware, board (Round D, 06-56) | INTEGRATE | |
| SCNetworkInterface list, kinds and names (Round D, 06-57) | INTEGRATE | |
| Unprivileged ICMP echo socket (Round D, 06-57) | INTEGRATE | |
| mediaremote-adapter stream (Round D, 06-63, 06-64) | INTEGRATE | |
| mediaremote-adapter test (Round D, 06-63, 06-64) | INTEGRATE | |
| mediaremote-adapter get (Round D) | OPT-OUT | the stream begins with the same data |
| mediaremote-adapter send, seek, shuffle, repeat, speed (Round D) | OPT-OUT | the legacy app only reads what plays; Sucrose controls no other program's player |
| NSEvent global monitors for the mouse (Round D, 06-65) | INTEGRATE | |
| CGEventTap, listen only, for the keys (Round D, 06-67) | INTEGRATE | |
| CGEventTap that changes or drops events (Round D) | OPT-OUT | Sucrose changes nobody's input: the tap only listens |
| Accessibility: trust and the Finder's focused window (Round D, 06-68) | INTEGRATE | |
| AVCaptureDevice status and request, mic and camera (Round D, 06-70) | INTEGRATE | |
| WebKit private _simulateMouseMove: (Round D, 06-66) | INTEGRATE | |
| WebKit private _setScreenCaptureEnabled: (Round D, 06-70) | INTEGRATE | |
| WebKit private _setMediaDevicesEnabled: (Round D, 06-70) | INTEGRATE | |
| WebKit private display capture delegate method (Round D, 06-70) | INTEGRATE | |
| Network.framework nw_connection, a blocked local network (Round D, 06-71) | INTEGRATE | |

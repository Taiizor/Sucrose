# Round D facts, topic D: input, desktop focus, microphone/camera, permission states (macOS 14.2+)

Source prefixes (WebKit, CEF and Chromium read from main/master on 2026-12-26, not from the branch of CEF 156 or of an OS, unless a branch is named; nothing was run):
WK = gh:WebKit/WebKit/blob/main/Source/ ; CEF = gh:chromiumembedded/cef/blob/master/ ; CR = gh:chromium/chromium/blob/main/ ; AD = https://developer.apple.com/documentation/ .
Repo paths are relative to the repository root. "AD x" is an Apple documentation page read through its JSON; "gh:o/r" is github.com/o/r.

## 0. Findings that contradict or extend the plan inputs

- WKWebView in a window that is not key drops button-less mouse moves before the DOM; the window must answer isKeyWindow = YES (section 4).
- WKWebView has no public getDisplayMedia delegate, but two private switches close it, including the empty-frame hole of deferred-items.md (section 7).
- 06-UI-SPEC "Info.plist usage descriptions" (lines 302-312) lists no NSMicrophoneUsageDescription, NSCameraUsageDescription or NSNetworkVolumesUsageDescription; the bundle plist has no CFBundleDevelopmentRegion (xtask/src/app_bundle.rs:200-240) [VERIFIED: repo].
- The LaunchAgent fallback of D-50 needs AssociatedBundleIdentifiers; grep finds it nowhere in crates/, apps/, xtask/ (section 8).
- InputEvent lacks character, modifiers and click count, which both macOS engines need (crates/sucrose-platform/src/input.rs) [VERIFIED].

## 1. Mouse: NSEvent global monitor

- The only gate Apple documents is for keys ("Key-related events may only be monitored if ... trusted for accessibility access"); no call for your own application's events; delivery is asynchronous, read-only [VERIFIED: AD appkit/nsevent/addglobalmonitorforevents(matching:handler:)].
- Measured: macOS 15.6.1, AXIsProcessTrusted=false, 438 mouseMoved events [CITED: comment on gh:cryptowizard0/perch/issues/58]. One issue claims mouse monitors need Accessibility, without a measurement [CITED: gh:expo/exact/issues/1583]. One report of no clicks at all in a macOS 27 VM [CITED: found by search, not opened]. macOS 14 and 26, and the accessory/prohibited policy: no measured report found [ASSUMED: works].
- Rate: an Apple forum thread reports that from macOS 26.2 mouse events per second are limited to the display refresh rate (seen with local monitors) [CITED: https://developer.apple.com/forums/thread/811024, via search summary]. The CEF engine already coalesces moves (crates/sucrose-engine-cef/src/engine.rs:528-545).
- Each renderer also sees events over other Sucrose processes (Portal), so InputDesktop's PressGate needs a "topmost window at this point is the desktop" test (CGWindowList) [ASSUMED].
- Events over Dock, menu bar, Mission Control: no source found [ASSUMED]. A desktop click reaches Finder (the wallpaper ignores the mouse, surface.rs:184) and the monitor [ASSUMED].
- Listen-only CGEventTap for mouse only: reports conflict on whether it needs Input Monitoring; several say a tap without the grant is created and receives nothing [CITED: https://developer.apple.com/forums/thread/857997 (bot wall, search summary only), gh:arnon-innovation/mac-mouse-controller/issues/9].

**Recommendation:** NSEvent global monitors for mouse (moved, three dragged, down/up, scroll), no tap: documented without a gate, and a tap may be gated. Position: NSEvent.mouseLocation, bottom-left origin in points; convert to the InputEvent's top-left physical pixels [ASSUMED].

**CI must print:** with NO grant for Sucrose, count per event kind received while a helper (which has Accessibility to post) posts moves over the desktop, over a window, over the Dock, at y=5 (menu bar), with Mission Control open, and one desktop click; on all three images.

## 2. Keyboard: listen-only CGEventTap

- CGPreflightListenEventAccess() and CGRequestListenEventAccess() are public, 10.15+ [VERIFIED: AD coregraphics/cgpreflightlisteneventaccess(); CGEvent.h]. In objc2-core-graphics 0.3.2 (already locked): CGPreflightListenEventAccess, CGRequestListenEventAccess, CGEvent::tap_create, tap_enable, keyboard_get_unicode_string [VERIFIED: crate source, generated/CGEvent.rs:268-552].
- Tri-state without prompting (granted/denied/unknown): IOHIDCheckAccess(listenEvent), objc2-io-kit 0.3.2 generated/hidsystem.rs:1756 [VERIFIED: crate source]; unknown = "not asked yet" for the UI-SPEC info note. It has been reported stale [CITED: https://developer.apple.com/forums/thread/809431 via search].
- The question appears on the request call (or on creating the tap) [CITED: https://developer.apple.com/forums/thread/122492, user reports]; the call returns at once and macOS asks only once [ASSUMED].
- Restart after the grant: System Settings has been seen offering "Quit & Reopen" (macOS 26.6.2); reports of a deaf running process or stale preflight [CITED: search of thread 857997 and project PRs]. Not settled.
- Disabled tap: the callback receives kCGEventTapDisabledByTimeout (0xFFFFFFFE) or ...ByUserInput (0xFFFFFFFF); re-enable with CGEventTapEnable [VERIFIED: CGEventTypes.h, CGEvent.h, github.com/phracker/MacOSX-SDKs 11.3].
- Secure input: while ANY process has secure event input on, taps get no keyboard events [VERIFIED: https://developer.apple.com/library/archive/technotes/tn2150/_index.html].
- Denied: the header says bits the process may not see are cleared and an empty mask returns NULL [VERIFIED: CGEvent.h, old text that names assistive access]; reports say recent macOS creates the tap and delivers nothing [CITED]. So never use tap creation as the permission test.
- Character: CGEventKeyboardGetUnicodeString [VERIFIED: CGEvent.h]; dead keys give an empty string (skip them, as the legacy app does) [ASSUMED]. For arrows and function keys it does not give the NS...FunctionKey code points that CEF needs; take characters / charactersIgnoringModifiers from NSEvent eventWithCGEvent: [ASSUMED], on the main thread [ASSUMED: text input source APIs assert off it], so put the tap's run loop source on the main run loop.
- macOS key code to Windows VK: Chromium's table KeyboardCodeFromKeyCode, with character-based override KeyboardCodeFromNSEvent [VERIFIED: CR ui/events/keycodes/keyboard_code_conversion_mac.mm].
- CEF on macOS (legacy SendKeyEvent): builds an NSEvent from native_key_code (the mac key code), character, unmodified_character and modifiers; windows_key_code is overwritten; character == 0 AND unmodified_character == 0 is treated as a modifier (FlagsChanged) [VERIFIED: CEF libcef/browser/key_event_util_mac.mm:41-101]. Send KEYDOWN, then CHAR for text, then KEYUP [ASSUMED]. Chromium derives DOM key/code from that NSEvent [ASSUMED].

**Recommendation:** tap in each renderer that needs keys, created only once preflight is true (poll about 1 s after the request); if it stays silent, let the service restart the renderer (a new process has a fresh TCC answer) instead of asking the user to quit [ASSUMED]; then the UI-SPEC sentence "quit and open Sucrose again" can go if CI/real Mac confirm. Carry on macOS: mac key code (scan), mapped VK, character, unmodified character, modifiers. Keep the redacting Debug impl for the new fields.

**CI must print:** preflight and IOHIDCheckAccess before the TCC.db write and after it in the SAME process; whether an already created and a newly created tap then receive a posted key; the same in a respawned renderer. A direct database write shows no System Settings dialog: that stays for 06-REAL-MAC.md.

## 3. CEF windowed browser, window ignoring the mouse and never key

- SendMouseClickEvent / SendMouseMoveEvent / SendMouseWheelEvent go straight to RenderWidgetHostView::RouteOrProcessMouseEvent / ...WheelEvent, bypassing NSView and NSWindow routing; SendKeyEvent calls ForwardKeyboardEvent. No key-window test on this path [VERIFIED: CEF libcef/browser/native/browser_platform_delegate_native_mac.mm:356-429; CR .../render_widget_host_view_mac.mm:2265-2306].
- Coordinates: CefMouseEvent x/y are view-relative, top-left, in DIP (points); screen position is derived from the parent view [VERIFIED: same CEF file, TranslateWebMouseEvent and GetScreenPoint]. So InputEvent physical pixels minus origin, divided by backingScaleFactor.
- Wheel: deltas are precise pixels, 40 px = one tick [VERIFIED: TranslateWebWheelEvent]. Windows forwards legacy 120-per-notch through send_mouse_wheel (engine.rs:720); on macOS send pixel deltas (NSEvent scrollingDeltaY, x40 for line-based mice); sign as Windows [ASSUMED].
- Drag needs CEF_EVENTFLAG_LEFT_MOUSE_BUTTON in modifiers on the move; double click needs clickCount 2 [VERIFIED: TranslateWebMoveEvent / TranslateWebClickEvent].
- SetFocus(true) on Alloy: SetActive(true) on the host view and [window makeFirstResponder:]; it does not make the window key or activate the app [VERIFIED: same file:431-443]. Sucrose's focus handler cancels only navigation focus, so a SYSTEM focus passes (crates/sucrose-engine-cef/src/browser.rs:444-446).
- Hover/mousemove in a page that is not active: no focus gate found in CR third_party/blink/renderer/core/input/event_handler.cc, unlike WebKit [ASSUMED until run]. Keys go to the focused widget; document.hasFocus() and focus styles need SetFocus(true) [ASSUMED].

**Recommendation:** SendXxx through CefBrowserHost; for keyboard wallpapers call set_focus(true) once instead of the legacy focus click at 99999. Keep the context menu handler (a forwarded right click).

**CI must print:** page log of mousemove, :hover match, mousedown/up/click (isTrusted), wheel deltaY sign and size, keydown key/code/keyCode for a letter, arrow, shift+digit and dead key, input event text, document.hasFocus() before and after set_focus(true); with another app frontmost.

## 4. WKWebView input

- WKWebView does not override mouseMoved:; moves come from a tracking area whose owner is a private observer. Calling [webView mouseMoved:] does not reach the page [VERIFIED: gh:WebKit/WebKit/pull/73299; WK WebKit/UIProcess/mac/WebViewImpl.mm:248-280].
- That tracking area is NSTrackingActiveInKeyWindow (ActiveAlways only with legacy scroll bars) [VERIFIED: WebViewImpl.mm:1463-1472].
- Private -[WKWebView _simulateMouseMove:] (macOS 13.0+) calls WebViewImpl::mouseMoved directly [VERIFIED: WK WebKit/UIProcess/API/Cocoa/WKWebViewPrivate.h:1052, API/mac/WKWebViewMac.mm:2340].
- THEN the web process drops the DOM event when the page is not active and no button is down (scrollbars only): WK WebKit/WebProcess/WebPage/WebFrame.cpp:1806; the same test is in safari-7619-branch and safari-7621-branch [VERIFIED]. "Active" = window.isKeyWindow (or NSApp.keyWindow) [VERIFIED: WK WebKit/UIProcess/mac/PageClientImplMac.mm:181-186].
- A window subclass that answers isKeyWindow = YES while canBecomeKeyWindow stays NO is what WebKit's own test does (PR 73299, class KeyWindow) and a shipping overlay does [CITED: gh:sidevoice/sidevoice-desktop/pull/141]. AppKit still routes real keys to the real key window [CITED: same].
- mouseDown:, mouseUp:, mouseDragged:, rightMouseDown:, scrollWheel:, keyDown: ARE overridden and go into WebViewImpl; no key-window test in those paths (only an internal ignore flag) [VERIFIED: WKWebViewMac.mm:566-660; WebViewImpl.mm:7145-7215, 7480-7520].
- Events: +[NSEvent mouseEventWithType:...], keyEventWithType:..., eventWithCGEvent: are in objc2-app-kit 0.3.2 [VERIFIED: generated/NSEvent.rs:911-1094]. Scroll has no NSEvent constructor: build a CGEvent scroll event; its window-less location must be chosen so locationInWindow lands right [ASSUMED].
- The surface window is a plain NSWindow today (surface.rs:167-189) [VERIFIED].
- JavaScript dispatch instead: isTrusted false, no :hover, no user activation [ASSUMED]. Plash takes input only in its "Browsing Mode" (interactive window); other wallpaper apps mostly do not forward or make a panel interactive [CITED: search results, sources not read].

**Recommendation:** native synthesized events: _simulateMouseMove: (guard with respondsToSelector), the public-selector methods for the rest, and an NSWindow subclass with isKeyWindow = YES installed before the web view enters the window (so the activity state is computed with it); makeFirstResponder for keys. It gives trusted events and :hover, which JavaScript cannot.
**Limits:** one private selector; a forwarded right click may open WebKit's context menu (suppress it) [ASSUMED]; no cursor changes, drag and drop or IME [ASSUMED]; isKeyWindow override also affects CEF's window if shared [ASSUMED].

**CI must print:** the same page log as section 3, once with and once without the override, on 15 and 26.

## 5. Desktop focus with Accessibility (D-13)

- AXIsProcessTrustedWithOptions with kAXTrustedCheckOptionPrompt: returns the current state at once; the prompt is asynchronous and does not change the return value [VERIFIED: AD applicationservices/1459186-axisprocesstrustedwithoptions].
- With the desktop focused, Finder answers AXFocusedWindow with the desktop's AXScrollArea, not a window (macOS 15.7.9) [CITED: gh:lahfir/agent-desktop/issues/236]; another project checks role/subrole AXDesktop on the focused element [CITED: gh:anomalyco/spaceman/pull/992, not live-tested]. macOS 14 and 26: no report read.
- Rule to plan: desktop focused = frontmost app is Finder AND AXFocusedWindow is absent/error OR its AXRole is not AXWindow; log the role seen [ASSUMED].
- Grant without restart: most reports say AXIsProcessTrusted turns true in the running process, some say it is cached or calls still fail; verify with a real attribute call [CITED: gh:mecejus/whisprgo/pull/4, gh:Kareeme246/OpenRize/pull/150].
- Cost: an IPC call into Finder only while Finder is frontmost. Clicking between desktop and a Finder window raises no NSWorkspace activation, so poll (the legacy 1 s) and set AXUIElementSetMessagingTimeout [ASSUMED].
- New crate: objc2-application-services 0.3.2, "Zlib OR Apache-2.0 OR MIT", 657,689 downloads, gh:madsmtm/objc2 [VERIFIED: crates.io API and crate source]. Feature HIServices: AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt, AXUIElement::new_application / copy_attribute_value / set_messaging_timeout [VERIFIED: crate source]. No constant for AXFocusedWindow/AXRole/AXSubrole was found in it: create the CFStrings. The package-legitimacy seam was not run.

**CI must print** (Accessibility granted by TCC.db): role, subrole and AXError of Finder's AXFocusedWindow with (a) desktop clicked, no Finder window, (b) desktop clicked while a Finder window is open, (c) Finder window focused; and trusted-flag plus call result in a process started before the grant.

## 6. Click wallpaper to reveal desktop

- Domain com.apple.WindowManager, key EnableStandardClickToShowDesktop, bool: true = Always, false = Only in Stage Manager [CITED: https://derflounder.wordpress.com/2023/09/26/managing-the-click-wallpaper-to-reveal-desktop-setting-in-macos-sonoma/, gh:nix-darwin/nix-darwin/blob/master/modules/system/defaults/WindowManager.nix].
- Default "Always" on Sonoma [CITED: Der Flounder]; nix-darwin states default true without a version [CITED]. Treat absent as true; unchanged on 15 and 26 [ASSUMED]. Read with CFPreferencesCopyAppValue [ASSUMED].

**CI must print:** `defaults read com.apple.WindowManager EnableStandardClickToShowDesktop` (expected absent) and, with a window open, its on-screen position before and after a posted desktop click, on 15 and 26.

## 7. Microphone and camera (D-61)

### CEF
- Alloy always asks through OnRequestMediaAccessPermission (not handled = denied) [VERIFIED: CEF libcef/browser/alloy/alloy_browser_host_impl.cc:1102-1110 (default_disallow=true), media_access_query.cc:361-410].
- Bits: 1<<0 device audio, 1<<1 device video, 1<<2 desktop audio, 1<<3 desktop video (desktop bits cover getDisplayMedia and chromeMediaSource getUserMedia) [VERIFIED: include/internal/cef_types.h:3859-3886, media_access_query.cc]. For getUserMedia, Continue must equal the requested bits, else INVALID_STATE: no partial grant; with one device refused, cancel [VERIFIED: media_access_query.cc GetAllowedMediaDevices].
- `--enable-media-stream` grants EVERYTHING requested, screen included, without calling the handler [VERIFIED: media_access_query.cc:345-374]. Sucrose already drops it, use-fake-ui-for-media-stream and both usermedia-screen-captur* switches on macOS (crates/sucrose-engine-web/src/args.rs:53-59). Keep them dropped.
- enable-usermedia-screen-capture(-ing) and auto-select-desktop-capture-source are not read in that path; a desktop request arrives with desktop bits and Cancel refuses it [VERIFIED for media_access_query.cc; that no other Chromium path bypasses it: ASSUMED]. auto-select-desktop-capture-source is not in the drop list; adding it is harmless.
- The handler today refuses all on macOS (browser.rs:1111-1130). Round D: any desktop bit -> cancel; else AVCaptureDevice authorizationStatusForMediaType, requestAccessForMediaType when undetermined (objc2-av-foundation, locked), then cont(requested) or cancel on the UI thread.
- WHICH process opens the device: Chromium's audio/video service helpers; macOS attributes it to the responsible app [ASSUMED]. Asking AVCaptureDevice ourselves first makes the question come from Sucrose and makes refusal deterministic.
- Usage keys: in Sucrose.app's Info.plist only; Chrome's and cefsimple's helper plists have no usage strings [VERIFIED: CR chrome/app/helper-Info.plist, CEF tests/cefsimple/mac/helper-Info.plist.in]; xtask already asserts the helpers have none (xtask/src/engines_mac.rs:643).
- getUserMedia without deviceId: CEF adds a device only when the requested id list is non-empty; Chromium is expected to fill it [ASSUMED: CI must see a track].

### WKWebView
- sucrose-wallpaper:// is potentially trustworthy because it has a scheme handler, so mediaDevices (SecureContext) is exposed [VERIFIED: WK WebCore/page/SecurityOrigin.cpp:90-112, Modules/mediastream/MediaDevices.idl].
- MediaDevicesEnabled is set at init from the presence of either usage string in the main bundle [VERIFIED: WK WebKit/UIProcess/Cocoa/WebPreferencesCocoa.mm:152, MediaPermissionUtilities.mm:223-237].
- Order: WebKit first checks AVCaptureDevice status and ITSELF requests access when undetermined (our renderer process), then calls webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler: [VERIFIED: UserMediaPermissionRequestManagerProxy.cpp:861-875, Cocoa/UserMediaPermissionRequestManagerProxy.mm:172-210]. Return Grant for a page that may (Prompt shows WebKit's own sheet) [VERIFIED: Cocoa/UIDelegate.mm:1438-1482]. Objective-C method exists in objc2-web-kit 0.3.2 and in host/macos.rs:439.
- getUserMedia needs no user gesture; it waits until the document is visible (GetUserMediaRequiresFocus, default true), so a covered wallpaper pends [VERIFIED: MediaDevices.cpp:151-215, UnifiedWebPreferences.yaml]. getDisplayMedia needs a gesture (MediaDevices.cpp:301), which forwarded clicks provide.
- Screen, switch 1: `_setScreenCaptureEnabled:NO` on WKPreferences (SPI, 10.13.4+). getDisplayMedia is [EnabledBySetting=ScreenCaptureEnabled], so the method does not exist in any document of the view, the empty new frame included; macOS default is true [VERIFIED: WKPreferencesPrivate.h:128, MediaDevices.idl (also safari-7619), UnifiedWebPreferences.yaml].
- Screen, switch 2: implement the private delegate `_webView:requestDisplayCapturePermissionForOrigin:initiatedByFrame:withSystemAudio:decisionHandler:` (macOS 13+) and answer Deny (0). It IS reached on macOS: canRequestDisplayCapturePermission is false while RequireUAGetDisplayMediaPrompt is true (default) on safari-7618/7619/7621/7624, and false outside mock devices on main [VERIFIED: those branches' UIProcess/mac/UserMediaPermissionRequestProxyMac.mm, Cocoa/UIDelegate.mm, UnifiedWebPreferences.yaml 7619/7624]. Without it WebKit prompts with its own picker.
- `_setMediaDevicesEnabled:NO` (SPI, 10.13+) removes navigator.mediaDevices for a whole view [VERIFIED: WKPreferencesPrivate.h:126]: use it for views that may not ask (which closes hole (1) of deferred-items.md for them).

**Recommendation:** in every view set ScreenCapture off and implement the display delegate; MediaDevices off except for web wallpapers allowed to ask; NO_SCREEN_CAPTURE (host.rs:40) stops refusing getUserMedia for those. Two private layers, each checked with respondsToSelector. Planner must state which theme types count as "web wallpaper" (D-61); URL and YouTube load remote pages.

**CI must print:** `typeof navigator.mediaDevices?.getDisplayMedia` in the page and in a fresh iframe (expect undefined), delegate calls, getUserMedia outcome with TCC granted and denied, `system_profiler SPAudioDataType SPCameraDataType` (runners may have no camera/input). Without hardware: CEF takes `use-fake-device-for-media-stream` as a test switch [ASSUMED]; WebKit mock devices skip the TCC check (Cocoa/UserMediaPermissionRequestManagerProxy.mm:172-180) [VERIFIED], so they do not prove the permission.

## 8. Permission notes of the Portal

### URLs
Base `x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?`.

| Pane | URL tail / id | Evidence |
|---|---|---|
| Accessibility, Microphone, Camera | Privacy_Accessibility, Privacy_Microphone, Privacy_Camera | [VERIFIED: CR base/mac/mac_util.mm, "tested on macOS 13, 14, 15, and 26"] |
| System Audio Recording Only | Privacy_AudioCapture | [CITED: gh:jaywcjlove/PermissionFlow SystemSettingsDestination.swift]; lands on the right list on 14-26: unverified |
| Input Monitoring | Privacy_ListenEvent | [CITED: PermissionFlow; gh:arpitagarwal1301/PermissionPilot] |
| Files and Folders | Privacy_FilesAndFolders | [CITED: PermissionFlow] |
| Local Network | Privacy_LocalNetwork (15+; none on 14) | [CITED: PermissionPilot] weakest |
| Login Items | x-apple.systempreferences:com.apple.LoginItems-Settings.extension | [CITED: gh:paralevel/macos-settings-urls, PermissionFlow] |
| Desktop & Dock | x-apple.systempreferences:com.apple.Desktop-Settings.extension | [CITED: paralevel] |

**CI must print:** `open <url>` for each on 15 and 26, then a screenshot of System Settings (and its window title).

### State without a question
| State | Call |
|---|---|
| System audio | private TCCAccessPreflight("kTCCServiceAudioCapture"): 0 granted, 1 denied, else unknown [VERIFIED: gh:insidegui/AudioCap AudioRecordingPermission.swift]; reported cached per process [CITED] |
| Input Monitoring | IOHIDCheckAccess / CGPreflightListenEventAccess |
| Accessibility | AXIsProcessTrusted |
| Microphone, camera | AVCaptureDevice authorizationStatusForMediaType |
| Login item | SMAppService status (requiresApproval); crate already present |
| Reveal desktop | read the preference (section 6) |
| Local network | no API [VERIFIED: TN3179] |
| Protected folders | no API found; only the file call's error [ASSUMED] |

Let the process that uses a permission report it over IPC rather than the Portal preflighting [ASSUMED].

### Local Network
- [VERIFIED: https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy] macOS 15+; no general status API; launchd DAEMONS, root and Terminal/SSH tools are exempt, launchd AGENTS are not; a spawned helper counts as its app; an agent plist not installed with SMAppService should set AssociatedBundleIdentifiers; an alert may not show for a very short-lived process; the privilege cannot be reset before macOS 27.2; ad hoc/self-signed identity may be tracked unreliably (Apple asks for an Apple-issued identity); the techniques it offers to detect a denial are Bonjour errors and an NWConnection waiting with path unsatisfied reason localNetworkDenied.
- CEF: a blocked socket is expected to show as net::ERR_ADDRESS_UNREACHABLE (-109) [CITED: Chrome user reports, https://issuetracker.google.com/issues/525093267]; EHOSTUNREACH/ENETUNREACH map to it [VERIFIED: CR net/base/net_errors_posix.cc].
- WKWebView: NSURLErrorDomain -1009 "Local network prohibited" in logs [CITED: gh:home-assistant/iOS/issues/6482, search summary]. Whether WKWebView is subject at all has one contrary blog claim.
- Both codes also mean a real outage. **Recommendation:** on -109/-1009 for a private, link-local or .local host on 15+, confirm with one nw_connection (small FFI to Network.framework) and toast only when it says denied. A runner likely cannot produce a denial (not a TCC grant) [ASSUMED]: 06-REAL-MAC.md.

### Protected folders
- Mandatory access control denial = EPERM, plain permissions = EACCES [CITED: Apple DTS "On File System Permissions", https://developer.apple.com/forums/thread/678819, via search summary]. Rust maps both to PermissionDenied: test raw_os_error() == 1.
- Keys: NSDesktopFolderUsageDescription, NSDocumentsFolderUsageDescription, NSDownloadsFolderUsageDescription, NSRemovableVolumesUsageDescription, NSNetworkVolumesUsageDescription, 10.15+, "optional, but highly recommended"; the first access prompts and the choice is remembered; files picked in an open panel are allowed implicitly [VERIFIED: AD bundleresources/information-property-list/<key>].

### Responsible process
- A spawned helper is attributed to the app (TN3179, local network) [VERIFIED]; posix_spawn children inherit TCC responsibility unless the spawner sets responsibility_spawnattrs_setdisclaim [CITED: https://www.qt.io/blog/the-curious-case-of-the-responsible-process]. So service, Portal, renderers and CEF helpers count as Sucrose.app when the service was started by launchd or LaunchServices [ASSUMED for CEF helpers].
- Started from a shell (a CI step), the responsible process is the shell/runner, not Sucrose.app [CITED: same].
- D-50 fallback: add AssociatedBundleIdentifiers = dev.sucrose.Sucrose to the plist (crates/sucrose-platform/src/autostart.rs).

**CI must print:** `sudo launchctl procinfo <pid>` (responsible pid/path) for service, Portal, renderer and each CEF helper, started with `open` and by the agent; D-62 rows must name what that prints.

## 9. Usage keys and localisation

| Key | Exists / shown |
|---|---|
| NSAudioCaptureUsageDescription | documented, 14.2+ [VERIFIED: AD] |
| NSMicrophoneUsageDescription, NSCameraUsageDescription | documented, 10.14+, required [VERIFIED: AD] |
| NSLocalNetworkUsageDescription | documented, macOS 11+ (effective 15+) [VERIFIED: AD, TN3179] |
| the five folder/volume keys | documented, shown, optional [VERIFIED: AD] |
| NSInputMonitoringUsageDescription | no documentation page found (404 on AD): whether macOS shows its text is [ASSUMED no]; some projects say it is needed for the app to be listed, others not [CITED: search]. Keep it: harmless |
| NSAccessibilityUsageDescription | no page found; not in the UI-SPEC list; do not add [ASSUMED] |

- Localised values come from <lang>.lproj/InfoPlist.strings in Contents/Resources, chosen by the user's language preferences, falling back to the Info.plist value [VERIFIED: Apple archive, AboutInformationPropertyListFiles.html]. CFBundleDevelopmentRegion is the language used when none matches [VERIFIED: AD .../cfbundledevelopmentregion]. UI-SPEC line 154: 25 folders, zh-Hans, nb, others as is; add CFBundleDevelopmentRegion=en and put the English text in the plist itself too.
- TCC prompts follow the system (or per-app) language, not Sucrose's setting (UI-SPEC line 154); that tccd reads the same lproj is [ASSUMED]. CI: print the bundle's preferredLocalizations under `-AppleLanguages "(de)"`, and screenshot one prompt if a runner shows it.

# Phase 6: macOS probe verdict (plan 06-01)

Date: 2026-12-22. Both runs are of commit 9c332127 on develop-rust: "macOS probe" 51064149715 and "Rust" 51064149652. A verdict here is a statement about the hosted images of that day.

| Runner label | Image | macOS (sw_vers) | Architecture |
|---|---|---|---|
| macos-latest | macos26 20261215.0569.1 | 26.7.3 (25G342) | arm64 |
| macos-15 | macos15 20261215.0602.1 | 15.8.3 (24H241) | arm64 |
| macos-15-intel | macos15 20261215.0925.1 | 15.8.3 (24H241) | x86_64 |
| macos-26-intel | macos26 20261215.0952.1 | 26.7.3 (25G342) | x86_64 |

## Verdict

```
run_probe: 51064149715
run_rust: 51064149652
window_server: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
level: desktop
capture: macos-latest=a macos-15=a macos-15-intel=a macos-26-intel=a
gl_context: macos-latest=software macos-15=software macos-15-intel=software macos-26-intel=software
deployment_target_macos_latest: minos 14.2
deployment_target_macos_15_intel: minos 14.2
deployment_target_macos_26_intel: minos 14.2
intel_legs: macos-15-intel=success macos-26-intel=success
early_real_mac_question: no
```

## Evidence

The values are from the four `probe.json` files (`target/macos-probe/51064149715/probe-<os>/`, not committed).

### window_server

On all four images: `session.cg_session` true, `session.on_console` true, `session.screen_count` 1.

### level and capture

The same on all four images:

| Level | CGWindowList layer | onscreen | capture_status | colour at the centre | colour_visible |
|---|---|---|---|---|---|
| icon-minus-one | -2147483604 | true | ok | red | true |
| desktop | -2147483623 | true | ok | green | true |
| icon | -2147483603 | true | ok | blue | true |

- Capture timeouts: none. Colour mismatches: none. The baseline capture after the probe ended with exit 0 on every image.
- `centre_rgb` is the expected primary within 0.012 in every channel.
- `level` is `desktop` by the plan's rule: it is the lowest level whose window was onscreen and visible on every image.

Window order, front to back, from `on_screen_windows` (owner and layer; the same on all four images; the menu bar items and the Dock's layer-20 window are above all three):

| Level of the probe window | Order around it |
|---|---|
| desktop | Finder -2147483603, **probe -2147483623**, Dock -2147483624, Window Server -2147483626 |
| icon-minus-one | Finder -2147483603, **probe -2147483604**, Dock -2147483624, Window Server -2147483626 |
| icon | **probe -2147483603**, Finder -2147483603, Dock -2147483624, Window Server -2147483626 |

06-RESEARCH Pitfall 2 warned that a window at the plain desktop level may sit behind Apple's wallpaper. The probe did not show that on macOS 15.8.3 or 26.7.3: the desktop-level window is in front of the Dock's full-screen window at -2147483624 and the Window Server's at -2147483626, and the capture shows its colour. What this does not cover:

- The runners' desktop (`baseline.png`, all four viewed) is solid black, with no wallpaper picture and no desktop icons. That the Dock window at -2147483624 is what draws the wallpaper is an inference from its owner, size and layer.
- The relation to the Finder icons rests on the window order above: Finder's window is in front of the probe at `desktop` and `icon-minus-one`, and behind it at `icon`.
- macOS 14.x, the supported minimum, is not observed. The real-Mac session should check the level.
- 2026-12-22 (06-08, CI run 51140744510): in both tracer screenshots of macos-15-intel (macOS 15.8.3) the Finder icon of a mounted volume lies above the wallpaper window at `level: desktop`, so on macOS 15 the icons are over the window, seen in a capture. Icons on macOS 26, a real wallpaper picture and macOS 14.x stay open.

### gl_context

The same on all four images:

- `accelerated`: `pixel_format` false, no context. There is no accelerated OpenGL on these runners.
- `software`: `context` true, `renderer` "Apple Software Renderer", `version` "4.1 APPLE-23.1.1" (macOS 26) or "4.1 APPLE-21.1.1" (macOS 15), `gl_error` 0.
- Read-back: `readback_ok` true (the view of the hidden window, `default_framebuffer_status` 36053, complete) and `fbo_readback_ok` true (offscreen), both reading [64, 128, 191, 255].
- `metal`: one device, "Apple Paravirtual device", `low_power` false.

### Screens

One screen per image with `backing_scale` 1: 1024 x 768 points on the arm64 images, 1920 x 1080 on the Intel ones. CGDisplayCreateUUIDFromDisplayID returned a UUID string on each. No image has a backing scale above 1, so Retina scaling cannot be observed on a hosted runner.

### Session facts (`probe.log`)

`launchctl managername` is Aqua, System Integrity Protection is disabled, and the TCC database of each image already allows screen capture for `/bin/bash` and the runner's own agents. No consent dialog or timeout occurred in four captures per job.

### deployment_target

"Check the macOS deployment target (D-09)" in run 51064149652 printed `LC_BUILD_VERSION`, `platform 1`, `minos 14.2` on all three macOS legs (sdk 26.5 on macos-latest and macos-26-intel, 15.5 on macos-15-intel). After that run the step stopped rebuilding the binary (commit 5ccd5bbb); the changed step has not run on a runner yet.

## Intel and macOS leg failures

none

The three macOS legs each report 4266 tests passed and 0 failed in 100 test summaries. With cold caches the jobs took about 11 min (macos-latest), 25 min (macos-15-intel) and 45 min (macos-26-intel).

## Round B verdict (plan 06-09)

Date: 2026-12-23. "macOS probe" run 51208480858 of commit d526121c on develop-rust (push 1 of Round B, green on the first try; all eight jobs success). The images are those of the table above (the same image versions). A verdict here is a statement about these images on that day: one paravirtual display at 1x plus, in two checks, a virtual one, no GPU for OpenGL, System Integrity Protection disabled. macOS 14.x and a real second monitor stay in `06-REAL-MAC.md`.

```
b_run_probe: 51208480858
b_virtual_display: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
b_virtual_display_2x: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
b_display_notification: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
b_separate_spaces: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
b_span_one_window: macos-latest=no macos-15=no macos-15-intel=no macos-26-intel=no
b_span_slices: macos-latest=both macos-15=both macos-15-intel=both macos-26-intel=both
b_fullscreen_native: macos-latest=covers macos-15=covers macos-15-intel=covers macos-26-intel=not-reached
b_menu_bar_window: macos-latest=layer24 macos-15=layer24 macos-15-intel=layer24 macos-26-intel=layer24
b_own_capture: macos-latest=both macos-15=both macos-15-intel=both macos-26-intel=both
b_screen_saver: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
b_dirhelper: macos-latest=file macos-15=file macos-15-intel=file macos-26-intel=file
b_finder_restart: macos-latest=0.9 macos-15=0.6 macos-15-intel=1.2 macos-26-intel=no
b_desktop_picture: macos-latest=roundtrip macos-15=roundtrip macos-15-intel=roundtrip macos-26-intel=no
b_login_adhoc: macos-latest=enabled macos-15=enabled macos-15-intel=enabled macos-26-intel=enabled
b_login_selfsigned: macos-latest=enabled macos-15=enabled macos-15-intel=enabled macos-26-intel=enabled
b_login_arguments: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
b_login_child_survives: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
b_reopen_target: macos-latest=main macos-15=main macos-15-intel=main macos-26-intel=main
```

### Evidence

The values are from `round-b.json` and the job logs of the four `round-b-<os>` artifacts (`target/macos-ci/51208480858/`, not committed). "arm64" is macos-latest and macos-15, "Intel" the two `-intel` images.

The order of the checks matters for reading them: virtual display, Span, fullscreen, capture, screen saver, desktop picture, login item, reopen, Finder, temp folder. **The screen saver check left the session locked** (see `b_screen_saver`), and nothing unlocked it, so every later check is taken to have run in a locked session (the lock state was not read again).

- **b_virtual_display, b_virtual_display_2x:** the four classes exist, every descriptor and settings key was accepted and `applySettings:` answered yes. `initWithWidth:height:refreshRate:` has the type encoding `@32@0:8I16I20d24` (two unsigned 32-bit integers and a double). A 1920 x 1080 display appeared and went away again when its object was released. With `hiDPI` 1, `maxPixelsWide`/`High` 3840 x 2160 and the one mode 1920 x 1080 it reported `backingScaleFactor` 2 as made; no mode switch was needed. On the arm64 images the main display changed from 1024 x 768 to 1920 x 1080 points while the virtual display existed (and was 1024 x 768 again in the next check).
- **b_display_notification:** `NSApplicationDidChangeScreenParametersNotification` arrived for every add and every removal: 2 per add and 3 per removal on arm64, 1 and 1 on Intel.
- **b_separate_spaces:** `NSScreen.screensHaveSeparateSpaces` was true on all four.
- **b_span_one_window:** one borderless desktop-level window over both displays showed red on the main display; the second stayed black, in `screencapture` and in the window server's composition.
- **b_span_slices:** two windows, one per display, each with a view as large as the union at a negative offset, showed red on the main display and blue on the second, both with layers and with an `NSOpenGLContext` (software renderer, `glGetError` 0). On the arm64 images the two displays were uneven (1920 x 1080 beside 1024 x 768, tops aligned), on Intel equal (1920 x 1080 each). Only side-by-side displays at 1x were tried.
- **b_fullscreen_native:** on the three `covers` images the child entered fullscreen, was frontmost, had a layer-0 window with exactly the display's bounds and no layer-24 window was listed. The same process had a second layer-0 window with alpha 0 above the display (y -32 on macos-latest, -44 on macos-15 and macos-15-intel). On macos-26-intel `didEnterFullScreenNotification` did not arrive within 12 s, the menu bar window stayed listed, although the window's bounds were the whole display. A borderless normal-level window covered the display on all four (the menu bar window still listed); a zoomed window did not cover it (its top was at y 31 on macOS 26 and 25 on macOS 15, its bottom above the Dock). `safeAreaInsets.top` was 0 everywhere.
- **b_menu_bar_window:** with no app fullscreen, a layer-24 window of the window server (no owning bundle) was on the main display, 30 points high on macOS 26 and 24 on macOS 15. The front application was the Finder, with its desktop window at -2147483603 and no layer-0 window.
- **b_own_capture:** `CGWindowListCreateImage` (found with `dlsym`) returned the green picture of the process's own layer window and own OpenGL window. `CGPreflightScreenCaptureAccess()` was true, so this does not show the behaviour without the screen recording permission.
- **b_screen_saver:** `com.apple.screensaver.didstart` arrived and `com.apple.screenIsLocked` right after it, both sent by macOS itself, to the observer with `.deliverImmediately` and to the one with the default behaviour. **`com.apple.screensaver.didstop` did not arrive on any image** in the 11 s after the workflow ended `ScreenSaverEngine` with `killall` (the engine was running just before), and `CGSSessionScreenIsLocked` was still true at the end of the check. `yes` means the start was announced, not the end. No `NSWorkspace` session or sleep notification arrived. Whether `didstop` is posted when a person dismisses the screen saver is not shown (RM-13).
- **b_dirhelper:** run as the launchd job (`launchctl kickstart -k system/com.apple.bsd.dirhelper`; `runs = 2`, running afterwards), it removed the old plain file, in the `0700` folder and beside it. It kept the old locked file (`flock` held by a live process), the old bound and listening socket and all six fresh entries. "Old" means access and modification time set 10 days back; the change time stayed current. The plist has `CLEAN_FILES_OLDER_THAN_DAYS` 3, `RunAtLoad` and a daily run at 3:35. The program did not have to be run directly. A socket without a live listener, an unlocked lock file that a live process merely holds open and an old folder were not tried.
- **b_finder_restart:** the value is the time from restoring `CreateDesktop` and ending Finder until Finder's desktop window was listed again. With `CreateDesktop` false the new Finder ran after 0.15 s (macos-latest), 0.33 s (macos-15), 1.40 s (macos-15-intel) and 1.87 s (macos-26-intel) and had no desktop window. After the restore the process ran after 0.51, 0.26, 0.71 and 1.31 s. On macos-26-intel no desktop window came back within 20 s (`no`); the check ran in a locked session, and whether the lock or the image is the reason is not known.
- **b_desktop_picture:** on the three `roundtrip` images `desktopImageURL` answered the new PNG after the set and `Solid Colors/Black.png` after the restore. On macos-26-intel it answered `/System/Library/CoreServices/DefaultDesktop.heic` before and after the set, with no error and empty options (`no`); the check ran in a locked session (the three other images did their round trip locked too), and whether the lock or the image is the reason is not known.
- **b_login_adhoc, b_login_selfsigned:** `SMAppService.agent(plistName:).register()` threw no error and the status became 1 (enabled) with both signatures; launchd started the program. `codesign` and `codesign --verify --strict` exited 0. The status was 3 (not found) before the first registration on an image and 0 (not registered) after `unregister()`. The designated requirement of the self-signed build is `identifier "dev.sucrose.probe" and certificate leaf = H"..."` (the certificate made in the job was not trusted); the ad hoc one is a `cdhash`. The runners have System Integrity Protection disabled.
- **b_login_arguments:** launchd ran the program with `["probe", "--login"]` and parent pid 1.
- **b_login_child_survives:** `sleep 60`, started with `POSIX_SPAWN_SETSID` by the `--login` run that had already exited, was still running after `unregister()` (plist with `AbandonProcessGroup` true). Ending a still running agent with its child was not tried.
- **b_reopen_target:** with a main process and a `--child` process of the same bundle both running an `NSApplication`, the second `open` gave `applicationShouldHandleReopen` to the main process only (`visible_windows=false`), also on images where the child finished launching first.

### What it means for the plans of Round B

- **b_run_probe:** later plans cite run 51208480858 for these lines.
- **b_virtual_display:** 06-11 and 06-13 can make a second display on all images (release the object to remove it), and must read the display rectangles again afterwards, because the arm64 main display changes its size.
- **b_virtual_display_2x:** the 2x proofs of 06-11 and 06-13 can run on the images, with a mode given in points and twice the maximum pixels.
- **b_display_notification:** 06-10 uses the AppKit notification; several can arrive for one change, which the existing debounce takes as one.
- **b_separate_spaces:** 06-14 meets the case it was written for on every image.
- **b_span_one_window:** one window cannot span, so 06-14 builds one renderer per monitor (D-52 item 1).
- **b_span_slices:** 06-14 shows each part with an oversized view clipped by the window, for layers and for OpenGL alike.
- **b_fullscreen_native:** 06-12 ignores windows with alpha 0; its runner check prints "not reached" on macos-26-intel, and 06-13 adds that row to `06-REAL-MAC.md`.
- **b_menu_bar_window:** 06-12 may use a listed layer-24 window as "no native fullscreen on that display" for its notch rule, as planned.
- **b_own_capture:** 06-11 can hold the frame of an OpenGL and of a layer window with this call on these images; the case without the permission is RM-14.
- **b_screen_saver:** 06-10 must not rely on `didstop` to clear the screen saver state (read the process again, and take `screenIsUnlocked` as an end too), and the screen saver test of 06-13 must be the last thing its job does, because it leaves the runner's session locked and may see no end.
- **b_dirhelper:** only an old plain unlocked file was removed; the old listening socket and the old locked file were kept without any renewal. 06-24 still renews the socket, the lock file and the folder as planned, because one cleaning run does not show what an old folder or a lock file without a lock would meet.
- **b_finder_restart:** 06-18's 10 s wait for a new Finder process is enough on these images; a test there that waits for desktop icons must run in an unlocked session, and on macos-26-intel may not see them.
- **b_desktop_picture:** 06-19 reads the picture back after setting it (it can stay unchanged without an error) and runs its round trip in an unlocked session; macos-26-intel is to be tried again there and in 06-25.
- **b_login_adhoc:** 06-23 can expect the bundled registration to work on the images even ad hoc; the file fallback of D-50 stays for a Mac that refuses it.
- **b_login_selfsigned:** 06-23 tries the bundled registration first; what a user's Mac answers stays a real-Mac fact.
- **b_login_arguments:** the bundled plist carries `--login`; 06-23 needs no `getppid()` rule.
- **b_login_child_survives:** the short `--login` helper (D-52 item 4) can start the service in a session of its own and turning startup off leaves the service running.
- **b_reopen_target:** the first process got it here; 06-22 keeps the handler in the renderer and the Portal too, as planned, because only one launch order was tried.

## Round C verdict (plan 06-31)

Date: 2026-12-25. "macOS probe" run 51661443686 of commit f2e2572e on develop-rust (push 1 of Round C, its first repeat; all four `round_c` jobs success, no failed step). Run 51651732586 of commit 02cb6e8e was the first try of the same push; where it is cited, it is named. The images are the four of the tables above. A verdict here is a statement about these images on that day: one paravirtual display at 1x, no accelerated OpenGL, System Integrity Protection disabled. macOS 14.x and a real GPU stay in `06-REAL-MAC.md`.

```
c_run_probe: 51661443686
c_webkit_origin: macos-latest=ok macos-15=ok macos-15-intel=ok macos-26-intel=ok
c_webkit_secure: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_webkit_wasm_webgl: macos-latest=wasm+webgl2+webgl1 macos-15=wasm+webgl2+webgl1 macos-15-intel=wasm macos-26-intel=wasm
c_webkit_storage: macos-latest=kept macos-15=kept macos-15-intel=kept macos-26-intel=kept
c_webkit_range: macos-latest=ranged macos-15=ranged macos-15-intel=ranged macos-26-intel=ranged
c_webkit_sound: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_webkit_themes: macos-latest=3of6:2,3,4 macos-15=6of6 macos-15-intel=2of6:1,2,3,4 macos-26-intel=3of6:2,3,4
c_webkit_youtube: macos-latest=scheme:error153+simulated:error150 macos-15=scheme:error153+simulated:error150 macos-15-intel=scheme:error153+simulated:error150 macos-26-intel=scheme:error153+simulated:error150
c_webkit_store: macos-latest=kept+shared macos-15=kept+shared macos-15-intel=kept+shared macos-26-intel=kept+shared
c_webkit_covered: macos-latest=0f+1t macos-15=0f+1t macos-15-intel=0f+1t macos-26-intel=0f+1t
c_cef_covered: macos-latest=0f+1t macos-15=0f+1t macos-15-intel=0f+0t macos-26-intel=0f+0t
c_avf_covered: macos-latest=plays macos-15=plays macos-15-intel=plays macos-26-intel=plays
c_app_nap: macos-latest=210 macos-15=200 macos-15-intel=196 macos-26-intel=183
c_avf_plays: macos-latest=h264:yes+avi:yes+webm:no macos-15=h264:yes+avi:yes+webm:no macos-15-intel=h264:yes+avi:yes+webm:no macos-26-intel=h264:yes+avi:yes+webm:no
c_avf_loop: macos-latest=looper:141+seek:170 macos-15=looper:168+seek:177 macos-15-intel=looper:236+seek:235 macos-26-intel=looper:363+seek:688
c_capture_webkit: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_capture_avf: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_capture_vlc: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_capture_cef: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_vlc_draws: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_vlc_stop: macos-latest=main:ok+thread:ok macos-15=main:ok+thread:ok macos-15-intel=main:ok+thread:ok macos-26-intel=main:ok+thread:ok
c_cef_starts: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_cef_layout: macos-latest=copy macos-15=copy macos-15-intel=copy macos-26-intel=copy
c_cef_protocol: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_cef_gl: macos-latest=ANGLE-Metal macos-15=ANGLE-Metal macos-15-intel=none macos-26-intel=none
c_cef_keychain: macos-latest=silent macos-15=silent macos-15-intel=silent macos-26-intel=silent
c_cef_end: macos-latest=0.21 macos-15=0.2 macos-15-intel=0.17 macos-26-intel=0.21
```

**Stops:** A (page origin) is met by `c_webkit_themes` under 4of6 on three images and by nothing else; it is answered by 06-CONTEXT D-58 (go on with `sucrose-wallpaper://`). B is not met: CEF started on all four, `c_vlc_draws` is `yes` on all four (from the run with the interposed renderer, see its line) and no keychain window appeared. C is not met: no covered check says `uncovered-too`.

### Evidence

The values are from `round-c.jsonl`, the check logs and the pictures of the four `round-c-<os>` artifacts of run 51661443686 (`target/macos-ci/51661443686/`, not committed). "arm64" is macos-latest and macos-15, "Intel" the two `-intel` images.

- **c_run_probe:** run 51661443686, `round-c.jsonl` of the four artifacts.
- **c_webkit_origin:** `origin`, `words.origin`: location, fetch, static and dynamic import and the module worker on all four.
- **c_webkit_secure:** `origin`, `words.secure`; the page also reports `crypto.subtle`.
- **c_webkit_wasm_webgl:** `origin`, `words.wasm_webgl`. On arm64 the triangle of both WebGL contexts reads back. On Intel `getContext` of WKWebView returns a context that cannot compile a shader (`page_webgl1`/`page_webgl2` of `check-round-c-web-origin.log`).
- **c_webkit_storage:** the second `origin` line, `words.storage_before` holds the value of the first.
- **c_webkit_range:** `origin`, `words.range`.
- **c_webkit_sound:** `origin`, `words.sound`; every image had an audio output device.
- **c_webkit_themes:** `themes`, `themes[].shown` with both routes (the own window's copy and `screencapture`; a covered screen does not count), after pointer events made in the page on the themes with a canvas. All six themes were fetched on all four (no retry). The screen was covered on arm64 by the local network question (see `c_cef_keychain`), so those images were measured from the own window. The control canvas cleared to green by WebGL (`webgl_control`) is `held` by both routes on macos-15 and `black` by both on macos-latest, macos-15-intel and macos-26-intel; the same canvas in CEF is `held` on macos-latest (`words.webgl_own`, `webgl_screen`). So on macos-latest the themes stay black because WKWebView shows no WebGL there, not because of the scheme. What counts as shown under WebGL-less WKWebView is not WebGL: `AudiOrbits-1` shows its intro text on macos-latest and its warning text on macos-26-intel. In run 51651732586 the counts were 3of6, 5of6, 2of6 (one theme not fetched) and 3of6, measured by one route without pointer events; `Fluid Simulation-1` draws its first splats and fades, so it showed only with the pointer events. Errors per theme (`themes[].errors`, `calls.failures`):
  - 1 `AudiOrbits-1`: all images, an image resource without a source; Intel, `getShaderPrecisionFormat` is null (`three.min.js`).
  - 2 `Living Room-1`: arm64, none (the property call `imgSelect` had no answer in 3 s on macos-15); Intel, `getShaderPrecisionFormat` is null (`three.module.js`).
  - 3 `Fluid Simulation-1`: arm64, none; Intel, `shaderSource` needs a `WebGLShader` (`script.js`), then variables used before their initialization, and 6 property calls fail for that reason.
  - 4 `Fluid Simulation-2`: arm64, none; Intel, `shaderSource` needs a `WebGLShader` (`GLFluid.js`).
  - 5 `Neo Matrix-1`: all four, `SucroseAudioData` is not defined (the compatible `SystemAudio` call names a function the page lacks), one rejection and a missing `project.json`; it shows.
  - 6 `Flip Clock-1`: none.
- **c_webkit_youtube:** `youtube`, both ways: `onReady`, then `onError` 153 from the scheme and 150 from the simulated https address. Every `youtube-simulated.png` shows YouTube's "Sign in to confirm you're not a bot", so the 150 says nothing about a person's network. In run 51651732586 macos-15 answered `ready` from the https address, with the same picture.
- **c_webkit_store:** `stores`, `words`. Two processes open the store at once, but neither saw what the other wrote while both lived (`second_saw_first`, `first_saw_second` false). In run 51651732586 `stores` crashed (signal 11) on all four after its words, at the first class method of `WKWebsiteDataStore` in a process that had made no store; with a store made first (this run) it ends normally.
- **c_webkit_covered:** `covered` of `round-c-video`: 0 frames and about one timer tick a second while fully covered, the same with sound (`full_*`) and without (`full_silent_*`, the values written); uncovered and half covered at the full rate, `visibilityState` hidden only when fully covered. The audio context stays `running`.
- **c_cef_covered:** `covered` of `round-c-cef`: the same pattern; on Intel the hidden page's timer ran 0.03 and 0.1 times a second (written `0t`).
- **c_avf_covered:** `covered`, `words.avf`: the player's time goes on while fully covered.
- **c_app_nap:** `covered`, `words.app_nap_gap_silent_ms` (written, a wallpaper is usually silent) and `app_nap_gap_ms` with sound (191, 190, 194, 191). Uncovered, the longest gap of the same 50 ms timer was 58, 57, 116 and 105 ms. **`beginActivity(.userInitiatedAllowingIdleSystemSleep)` did not change it:** the silent covered phase with the activity had gaps of 204, 202, 197 and 237 ms and fired 10 to 12 times a second instead of 20, as without it (`full_silent_with_activity`; run 51651732586 the same).
- **c_avf_plays:** `avf`, `words`, a file counts only with its picture ready. A bare WebM header fails with `AVFoundationErrorDomain` -11828, the same bytes named `.mp4` with -11829.
- **c_avf_loop:** `loop`, `longest_gap_ms` of `looper` and `seek`. Ending a looper and starting the next on a playing queue kept an item on screen; its longest gap was 168, 164, 260 and 884 ms (`new_looper`).
- **c_capture_webkit:** `capture`, `web.verdict`; a hidden view reads `black`.
- **c_capture_avf:** `capture`, `player.verdict`; after the item is removed it reads `black`.
- **c_capture_vlc:** `play` of `tone.mp4` with `words.gl` = `software-interposed`, `words.capture`. As the images are, the copy is `black`.
- **c_capture_cef:** `host` with the copied helper, `words.capture`; the green WebGL canvas is also in the copy on arm64.
- **c_vlc_draws:** **not as the images are.** Both video outputs of libVLC 3.0.24 for macOS demand accelerated OpenGL (`caopengllayer` and `macosx`: "Failure to create CGL context", "Initialization of open gl view failed"), so `words.draws` is `no` on all four for `tone.mp4` and `tone.avi` as the images are. With `RoundCSoftGl.c` inserted into the probe program, which asks for Apple's software renderer when the accelerated format is refused, `caopengllayer` draws both colours by both routes on all four: that run is the `yes`. The player reaches Playing and reads volume 30 back in every run, and the five `libvlccore` functions are found. No library of the dmg needed a new signature. The first `libvlc_new` took 0.07 to 0.16 s.
- **c_vlc_stop:** `stop-main` and `play` of the runs with a video output (`drawn_before_stop` true). Without a video output the stop on the main thread did not return within 10 s on either Intel image (`main:hang` as the images are) and returned on arm64.
- **c_cef_starts:** `host` with the copied helper: CEF 156.0.31 accepted its start, the load end came after 2.7 to 6.8 s and both routes saw the two colours, at 60 (arm64) and 30 (Intel) frames a second.
- **c_cef_layout:** the copied helper. The linked one cannot work: CEF resolves `browser_subprocess_path` with `realpath` (`libcef/browser/context.cc`), so the helper starts as the program itself, outside the helper app, and its log says "the framework did not load" (`check-round-c-cef-host-2.log`).
- **c_cef_protocol:** `host`, `words.protocol`. Not refuted rather than proven: the program registers the three protocols itself, and with the external message pump CEF does not run the Chromium code that chooses a pump by protocol (`browser_message_loop.cc`).
- **c_cef_gl:** `host`, `page.renderer`: "ANGLE (Apple, ANGLE Metal Renderer: Apple Paravirtual device, ...)" on arm64; no WebGL context on Intel.
- **c_cef_keychain:** `words.keychain` of every CEF run: no window of SecurityAgent or CoreAuthUI. **Another question did appear:** on macos-latest and macos-15 macOS asked whether "hosted-compute-" (the runner's agent, which answers for every program started from its shell) may find devices on local networks, during the first CEF start (`words.notice` = `shown`, `cef-screen-copy-*.png`); Intel did not. Run 51651732586 had it on macos-15. Cast discovery (`MediaRouter`) was switched off in this run, so Cast is not the cause. Most probable, not proven (read in the sources, nothing run on a Mac): Chromium's own DNS client (feature `AsyncDns`, on by default on macOS) sends to the system's DNS server itself.
- **c_cef_end:** `end`: no helper was left that many seconds after the host was killed with SIGKILL.

### What it means for the plans of Round C

- **c_run_probe:** 06-32 and the later plans cite run 51661443686 for these lines.
- **c_webkit_origin:** 06-38 builds the shared web core on `sucrose-wallpaper://`; no loopback server (D-58).
- **c_webkit_secure:** 06-38 and 06-39 build nothing around it; the pages have `crypto.subtle`.
- **c_webkit_wasm_webgl:** 06-38 and 06-39: WebAssembly works; claim nothing about WebGL from the images (RM-63 decides).
- **c_webkit_storage:** 06-38 and 06-39 can keep page data in a lasting store.
- **c_webkit_range:** 06-38 expects 206 answers to a media element.
- **c_webkit_sound:** 06-39 can play a page's sound without a gesture.
- **c_webkit_themes:** 06-38 goes on by D-58; 06-39 writes into `docs/FEATURES.md` that WebGL themes in WKWebView are not proven (RM-63), and can give a theme the error lines above to compare with.
- **c_webkit_youtube:** 06-38: its rule for D-57 (4) is met (no `scheme:ready`, and the simulated word is another error number), so Sucrose's own YouTube page is loaded under its https address. Whether YouTube then plays is real Mac only: 06-41 names the error so, RM-66 decides.
- **c_webkit_store:** 06-39 opens the lasting store in one renderer; nothing relies on two processes seeing each other's writes. It makes a data store before it calls a class method of `WKWebsiteDataStore`.
- **c_webkit_covered:** 06-47: a fully covered web wallpaper rests by itself (D-57 (9)); FEATURES records the difference from Windows.
- **c_cef_covered:** 06-47: the same for CEF; a timer in a covered page may all but stop.
- **c_avf_covered:** 06-47 needs no rule to bring the player back.
- **c_app_nap:** a gap is measured, so D-57 (10) applies and 06-47 asks macOS not to slow a playing wallpaper; **on the images that asking left the gap at about 200 ms**, so 06-47 measures the effect in its own test, claims none, and FEATURES says that the timers of a covered wallpaper's process can run late.
- **c_avf_plays:** 06-42 and 06-43: the built-in player plays H.264 and the tone AVI; a file it cannot open plays with mpv for that run (D-57 (2)).
- **c_avf_loop:** 06-42 takes the looper; its gaps over 100 ms go into FEATURES, and a change of Loop Mode can stall the picture for longer.
- **c_capture_webkit:** 06-39 can hold the frame of a web view for a Heavy pause.
- **c_capture_avf:** 06-42 can hold the player's frame.
- **c_capture_vlc:** 06-44 can hold the frame where libVLC draws.
- **c_capture_cef:** 06-36 can hold the frame of a CEF browser.
- **c_vlc_draws:** 06-44 builds libVLC. A test of 06-44 or 06-46 on a hosted image sees a picture only with the same interposer in test code; else the drawing stays a real-Mac row (RM-68).
- **c_vlc_stop:** 06-44 stops on a helper thread, as planned for either answer.
- **c_cef_starts:** 06-36 builds CEF on all four images.
- **c_cef_layout:** 06-33, 06-35 and 06-37: the helper is a copy of the program, never a link.
- **c_cef_protocol:** 06-35 keeps all three protocols and both methods.
- **c_cef_gl:** 06-36: claim no WebGL from the Intel images; RM-64 decides.
- **c_cef_keychain:** 06-36 keeps `use-mock-keychain`. For the network question it appends `MediaRouter,AsyncDns` to the `disable-features` value on macOS and sets the request context preference `alternate_error_pages.enabled` to false (Chromium probes DNS with its own client after a failed main frame even with `AsyncDns` off); 06-37 tests that no question of the kind appears, where a runner can show one. Both are most probable, not proven. A page on a device of the home network, or a `.local` name, still raises the question, because the connection itself needs the permission: that is what Round D words (`NSLocalNetworkUsageDescription`, D-18). RM-67 checks an ordinary web theme.
- **c_cef_end:** 06-37 keeps the 10 s of its test; helpers end by themselves.

Further facts for these plans:

- 06-36: a CEF browser on macOS closes when its `NSView` is deallocated (`browser_platform_delegate_native_mac.mm`). The probe answered `DoClose` with true and removed the view; an array or anything autoreleased that still holds the view keeps the browser alive. The browser closed on all four.
- 06-36: `CreateBrowserSync` gives nothing before `OnContextInitialized`.
- 06-33 and 06-35: all helpers are one app, "Sucrose Helper"; none showed in the Dock. The framework was laid out versioned (`Versions/A`, as Xcode 26 wants) and signed ad hoc; the wrapper is built for macOS 13.0 and took 85 to 254 s on the runners.
- 06-39: without a refusal, a page's request for the microphone raises macOS's own question (`asks` and `asks.png`; on macos-26-intel the check ran into its limit there), which D-57 (1) refuses.

**Addendum (2026-12-25, plan 06-37):** in CI run 51703266066 (rust.yml, push 2) CEF ran with `MediaRouter` and `AsyncDns` off and `alternate_error_pages.enabled` false on macos-latest, macos-15-intel and macos-26-intel, from the side bundle and from `Sucrose.app` (its own responsible process), and no `UserNotificationCenter` window appeared on any of them. The probe had the local network question on both arm64 images with `AsyncDns` on (`c_cef_keychain` evidence above), so this supports `AsyncDns` as the cause; it does not prove it. RM-67 stays.

**Addendum (2026-12-26, plan 06-51):** run 51911142716 (rust.yml, push 6) used the same image versions on its three macOS legs as this verdict (macos-latest, macos-15-intel, macos-26-intel; the macos-15 arm64 image is not a leg of that workflow). The engines answered otherwise than the probe in two places. `c_webkit_youtube` read an error number from the page; the product's WKWebView test sees a black picture on all three legs (`youtube error 0`), since 06-41 hides the player's message there. And the copy of the built-in player's window came back empty once on macos-26-intel (run 51901469026, `c_avf_plays` and `c_capture_avf` had found it usable); a black copy is now looked at again (0591b7ca, D-044).

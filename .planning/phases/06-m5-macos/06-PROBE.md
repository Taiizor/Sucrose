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

## Round D verdict (plan 06-54)

Date: 2026-12-26. "macOS probe" run 51989344290 of commit 274ed77cb905714a8a27f8e4cf0d88cbc1638faa on develop-rust (push 1 of Round D; all four `round D` jobs success in 18.0 to 24.1 minutes, no failed step) is the run of the values. Its one repeat, run 51997365085 of commit 607c0cb8ddbc6ffe2837548cd2721ef24e3a353f (success on all four in 21.1 to 29.4 minutes), read desktop focus with a trusted process and posted notifications after new rows; where it changed or disagreed with an answer, the evidence line names it. The images: macos-latest is macOS 26.7.3 arm64, macos-15 is 15.8.3 arm64, macos-15-intel is 15.8.3 x86_64, macos-26-intel is 26.7.3 x86_64, all with System Integrity Protection disabled. A verdict here is a statement about these virtual machines on that day. Every permission in both runs was given or refused by writing a row into the permission database and restarting `tccd`, never in System Settings; the second run also posted the names that `tccd` holds for a changed access and the distributed notification of Accessibility, which is closer to the switch but not the switch. So what a running process noticed (d_preflight_live, d_keys_live, d_focus_live) may differ for a person who flips it. Artifacts: `round-d-<os>` of each run.

```
d_run_probe: 51989344290
d_tcc_client: macos-latest=app+agent macos-15=app+agent macos-15-intel=app+agent macos-26-intel=app+agent
d_responsible: macos-latest=app:self+shell:/opt/hca/hosted-compute-agent macos-15=app:self+shell:/opt/hca/hosted-compute-agent macos-15-intel=app:self+shell:/opt/hca/hosted-compute-agent macos-26-intel=app:self+shell:/opt/hca/hosted-compute-agent
d_preflight_live: macos-latest=stale macos-15=stale macos-15-intel=stale macos-26-intel=stale
d_tap_hears: macos-latest=201 macos-15=204 macos-15-intel=233 macos-26-intel=200
d_tap_quiet: macos-latest=runs macos-15=runs macos-15-intel=runs macos-26-intel=runs
d_tap_denied: macos-latest=zeros macos-15=zeros macos-15-intel=zeros macos-26-intel=zeros
d_tap_writeback: macos-latest=same macos-15=same macos-15-intel=same macos-26-intel=same
d_tap_unasked: macos-latest=kAudioTapPropertyDescription-set:30.0+question:yes+others:stuck macos-15=kAudioTapPropertyDescription-set:30.0+question:yes+others:stuck macos-15-intel=kAudioTapPropertyDescription-set:30.0+question:yes+others:stuck macos-26-intel=kAudioTapPropertyDescription-set:30.0+question:not-seen+others:stuck
d_tap_slowest: macos-latest=117 macos-15=65 macos-15-intel=259 macos-26-intel=308
d_tap_rates: macos-latest=tap:48000+device:48000 macos-15=tap:48000+device:48000 macos-15-intel=tap:44100+device:44100 macos-26-intel=tap:48000+device:48000
d_tap_kill: macos-latest=hears macos-15=hears macos-15-intel=hears macos-26-intel=hears
d_tap_device: macos-latest=unknown macos-15=unknown macos-15-intel=single macos-26-intel=single
d_tap_pids: macos-latest=hears macos-15=hears macos-15-intel=hears macos-26-intel=hears
d_sound_list: macos-latest=free macos-15=free macos-15-intel=free macos-26-intel=free
d_sound_own: macos-latest=webkit:responsible+av:own macos-15=webkit:responsible+av:own macos-15-intel=webkit:responsible+av:own macos-26-intel=webkit:responsible+av:own
d_sound_beep: macos-latest=systemsoundserverd macos-15=systemsoundserverd macos-15-intel=systemsoundserverd macos-26-intel=systemsoundserverd
d_sound_paused: macos-latest=7 macos-15=7 macos-15-intel=7 macos-26-intel=7
d_media_test: macos-latest=0+0.8s macos-15=0+0.7s macos-15-intel=0+0.7s macos-26-intel=0+0.9s(run-1:4+2.0s)
d_media_stream: macos-latest=tool:Probe+app:Probe macos-15=tool:Probe+app:Probe macos-15-intel=tool:Probe+app:Probe macos-26-intel=tool:Probe+app:Probe
d_media_own: macos-latest=com.apple.WebKit.GPU(1of2) macos-15=com.apple.WebKit.GPU(2of2) macos-15-intel=com.apple.WebKit.GPU(1of2) macos-26-intel=com.apple.WebKit.GPU(1of2)
d_media_orphan: macos-latest=stays macos-15=stays macos-15-intel=stays macos-26-intel=stays
d_mouse_free: macos-latest=moved:11+down:3+wheel:2 macos-15=moved:11+down:3+wheel:2 macos-15-intel=moved:11+down:3+wheel:2 macos-26-intel=moved:10+down:3+wheel:2
d_mouse_where: macos-latest=desktop+window+dock+menubar+outside macos-15=desktop+window+dock+menubar+outside macos-15-intel=desktop+window+dock+menubar+outside macos-26-intel=desktop+dock+menubar+outside
d_keys_live: macos-latest=stale macos-15=stale macos-15-intel=stale macos-26-intel=stale
d_keys_newproc: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
d_focus_desktop: macos-latest=AXScrollArea/none macos-15=AXScrollArea/none macos-15-intel=AXScrollArea/none macos-26-intel=AXScrollArea/none
d_focus_window: macos-latest=AXWindow/AXStandardWindow macos-15=AXWindow/AXStandardWindow macos-15-intel=AXWindow/AXStandardWindow macos-26-intel=AXWindow/AXStandardWindow
d_focus_live: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
d_wk_input: macos-latest=click+contextmenu+drag+dragmove+hover+keydown+keyup+mousedown+mousemove+mouseover+mouseup+wheel/click+contextmenu+drag+dragmove+keydown+keyup+mousedown+mouseover+mouseup+wheel macos-15=click+contextmenu+drag+dragmove+hover+keydown+keyup+mousedown+mousemove+mouseover+mouseup+wheel/click+contextmenu+drag+dragmove+keydown+keyup+mousedown+mouseover+mouseup+wheel macos-15-intel=click+contextmenu+drag+dragmove+hover+keydown+keyup+mousedown+mousemove+mouseover+mouseup+wheel/click+contextmenu+drag+dragmove+keydown+keyup+mousedown+mouseover+mouseup+wheel macos-26-intel=click+contextmenu+drag+dragmove+hover+keydown+keyup+mousedown+mousemove+mouseover+mouseup+wheel/click+contextmenu+drag+dragmove+keydown+keyup+mousedown+mouseover+mouseup+wheel
d_wk_screen: macos-latest=gone macos-15=gone macos-15-intel=gone macos-26-intel=gone
d_wk_media: macos-latest=audio:track+video:no-device/audio:refused+video:no-device macos-15=audio:track+video:no-device/audio:refused+video:no-device macos-15-intel=audio:track+video:no-device/audio:refused+video:no-device macos-26-intel=audio:track+video:no-device/audio:refused+video:no-device
d_cef_media: macos-latest=audio:track+video:no-device+screen:refused/audio:track+video:no-device macos-15=audio:track+video:no-device+screen:refused/audio:track+video:no-device macos-15-intel=audio:track+video:no-device+screen:refused/audio:track+video:no-device macos-26-intel=audio:track+video:no-device+screen:refused/audio:track+video:no-device
d_panes: macos-latest=Accessibility+Microphone+Camera+AudioCapture+ListenEvent+FilesAndFolders+LoginItems+Desktop macos-15=Accessibility+Microphone+Camera+AudioCapture+ListenEvent+FilesAndFolders+LoginItems+Desktop macos-15-intel=Accessibility+Microphone+Camera+AudioCapture+ListenEvent+FilesAndFolders+LoginItems+Desktop macos-26-intel=unknown
d_reveal: macos-latest=absent+still macos-15=absent+still macos-15-intel=absent+still macos-26-intel=absent+still
d_lproj: macos-latest=de+zh-Hans+nb macos-15=de+zh-Hans+nb macos-15-intel=de+zh-Hans+nb macos-26-intel=de+zh-Hans+nb
d_zone: macos-latest=fresh macos-15=fresh macos-15-intel=fresh macos-26-intel=fresh
d_memory: macos-latest=0.3%+rosetta:same macos-15=0.2%+rosetta:same macos-15-intel=0.0%+rosetta:none macos-26-intel=0.1%+rosetta:none
d_gpu: macos-latest=none+id:same macos-15=none+id:same macos-15-intel=none+id:same macos-26-intel=none+id:same
d_ping: macos-latest=loop:0.1+out:2.9 macos-15=loop:0.1+out:11.2 macos-15-intel=loop:0.2+out:10.9 macos-26-intel=loop:0.1+out:1.7
d_counters: macos-latest=32bit macos-15=32bit macos-15-intel=32bit macos-26-intel=32bit
d_interfaces: macos-latest=en0+en1 macos-15=en0+en1 macos-15-intel=en0 macos-26-intel=en0
d_volumes: macos-latest=/+/Volumes/SucroseProbe+tcc:silent macos-15=/+/Volumes/SucroseProbe+tcc:silent macos-15-intel=/+/Volumes/SucroseProbe+tcc:silent macos-26-intel=/+/Volumes/SucroseProbe+tcc:silent
d_disks: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
d_firmware: macos-latest=model+manufacturer+serial+version+date macos-15=model+manufacturer+serial+version+date macos-15-intel=model+manufacturer+serial+version+date+vendor macos-26-intel=model+manufacturer+serial+version+date+vendor
d_processes: macos-latest=all:596+own:332+4.1ms macos-15=all:545+own:302+5.0ms macos-15-intel=all:521+own:284+4.1ms macos-26-intel=all:580+own:322+4.3ms
d_tcp: macos-latest=match macos-15=match macos-15-intel=match macos-26-intel=match
d_screen_sharing: macos-latest=process:yes+root:yes macos-15=process:yes+root:yes macos-15-intel=process:yes+root:yes macos-26-intel=process:yes+root:yes
d_apple_names: macos-latest=ScreensharingAgent+remotemanagementd+screensharingd macos-15=ScreensharingAgent+remotemanagementd+screensharingd macos-15-intel=ScreensharingAgent+remotemanagementd+screensharingd macos-26-intel=ScreensharingAgent+remotemanagementd+screensharingd
```

### Evidence

- **d_tcc_client:** `facts.log` of the four: "heard with only the bundle id of ProbeD: yes" and "heard with only the runner agent: yes"; the path of the program inside ProbeD, the path of the program run from the shell and `/bin/bash`: "no", each of those three taps still waiting at `kAudioTapPropertyDescription set` after 30 s (`round-d.jsonl`, check `tap`, `preflight_before` 2).
- **d_responsible:** `round-d.jsonl`, check `responsible`: the app and its child name the app; the shell's program, its parent and its child name `/opt/hca/hosted-compute-agent`.
- **d_preflight_live:** `round-d.jsonl`: in one running ProbeD the answer stayed 2 for 20 s after the allowing row (first change failed), and stayed 1 after the row went from refused to allowed, 20 looks in check `look` (second change failed); the tap made afterwards in that process heard the tone (`peak_thousandths` 200 or 201), so that part passed. The rows were written into the database by the step, not switched in System Settings. Run 51997365085: the same with the row alone, and in a further run started without a row the answer stayed 2 for all 45 looks although the row was written and the three names of `tccd` were posted after it.
- **d_tap_hears:** `round-d.jsonl`, the highest `peak_thousandths` of the taps with a row (the tone is 200). Run 51997365085 heard too: 200, 203, 228 and 235. Read again in the review of plan 06-60 (2026-12-27): on macos-26-intel 5 of the 15 taps that heard the tone in the runs 51989344290, 51997365085 and 52011350663 fell from 200 to exactly 0 after 1 to 6 s (`seconds`), with the callbacks going on at about 94 a second, and stayed there; the next tap heard the same looping player from its first second. On the other three images none of 45 did.
- **d_tap_quiet:** `round-d.jsonl`, "tap on a silent Mac": 543 to 631 callbacks in about 7 s on the four (about 93 a second on the 48 kHz images, 86 at 44.1 kHz), peak 0.
- **d_tap_denied:** `round-d.jsonl`, "refused: preflight and tap of ProbeD": preflight 1, every call but the write returned 0, callbacks ran (524 to 569), peak 0.
- **d_tap_writeback:** `round-d.jsonl`, check `look`: writing the description back returned 560492391 (`!hog`) while refused and still did after the row allowed it, also for the tap made then, which heard the tone. In a new process with the permission the write returned 0.
- **d_tap_unasked:** `round-d.jsonl`, the tap of ProbeN: `kAudioTapPropertyDescription set` came back after 30.0 s with 268451843 (`MACH_RCV_TIMED_OUT`), then `AudioHardwareCreateAggregateDevice` and `AudioHardwareDestroyProcessTap` waited 30 s each and failed, then "name of the default output" still waited after 19.9 s; `question` true on macos-latest, macos-15 and macos-15-intel, and `unasked.png` (macos-latest) shows macOS's question for system audio. On macos-26-intel no question was seen: `question` is false in every line of `round-d-macos-26-intel/round-d.jsonl` of the runs 51989344290, 51997365085 and 52011350663, and `unasked.png` beside it shows the empty desktop, although the calls waited the same 30 s (corrected 2026-12-27; this line and the key said yes for all four, so a check for "no question window" proves nothing on that image); check `devices` of another process stuck at `kAudioHardwarePropertyDevices` for 15 s. The first call that waited is the one named (interpreted: the write is the probe's own step, the aggregate device call after it waited the same way).
- **d_tap_slowest:** `round-d.jsonl` of both runs, the slowest call of the taps with `preflight_before` 0, rounded to milliseconds; the value is the larger of the two (run 51989344290: 79, 35, 161, 123; run 51997365085: 117, 65, 259, 308). It was "name of the default output" everywhere but in the second run on macos-26-intel, where it was `AudioHardwareCreateAggregateDevice`.
- **d_tap_rates:** `round-d.jsonl`, `tap_rate` and `device_rate` of the taps that ran. On the Intel images the only output is "Null Audio Device", listed at 44100 before anything played; on macos-26-intel it ran at 48000 during the taps.
- **d_tap_kill:** `round-d.jsonl`, "tap started again after the kill": peak 200 to 215 after `kill -9` (`facts.log`: "the tapping process was killed with -9").
- **d_tap_device:** `facts.log`: "outputs SwitchAudioSource lists:" is empty and "no second output: the default output was not changed" on the four, so the change was never made. Intel: `round-d.jsonl` check `devices` lists one device, hence `single`. arm64: it lists three devices. The helper did not run at all: the job logs of run 51989344290 say "SwitchAudioSource: command not found" three times per image, so the check gave nothing (corrected 2026-12-27; this line said that the helper named no device).
- **d_tap_pids:** `round-d.jsonl`: the tap of the `afplay` with the silent file stayed at 0 while another played the tone; the tap of the one with the tone had 200 to 219.
- **d_sound_list:** `round-d.jsonl`, check `processes` with preflight 2 and no row: status 0, 12 or 13 entries, on the four.
- **d_sound_own:** `round-d.jsonl`, check `player`: a page of ProbeD.app sounded through `com.apple.WebKit.GPU` with parent 1 and the app's pid as responsible pid (the entry's own pid is another); the built-in player of ProbeD.app sounded as ProbeD itself (pid = own pid, parent 1, responsible = itself, bundle `dev.sucrose.ProbeD`). From the shell the same, with the runner agent as responsible program.
- **d_sound_beep:** `round-d.jsonl`, "while the alert sound plays": the one entry with output was `systemsoundserverd` (bundle id the same, parent 1, no responsible pid). Run 51997365085 named it again on three images and listed no entry with output during the alert sound on macos-26-intel.
- **d_sound_paused:** `round-d.jsonl`, player `paused`: `flag_gone_after_pause_s` 7 on the four.
- **d_media_test:** `media-test.log` and `facts.log` of both runs: exit 0 on three images both times; macos-26-intel exit 4 after 2.0 s with no other output in run 51989344290, and exit 0 after 0.9 s in run 51997365085.
- **d_media_stream:** `facts.log`, "media stream-tool" and "media stream-app": `title=Probe` on the four, also on macos-26-intel.
- **d_media_own:** `media-get-page.log` and `media-stream-page.log` of both runs: the page was reported as `com.apple.WebKit.GPU` with parent `dev.sucrose.ProbeD` in both runs on macos-15, and in one of the two on macos-latest (the second), macos-15-intel and macos-26-intel (the first). In the other run both readings had an empty title and no bundle id although the page sounded (check `player`).
- **d_media_orphan:** `facts.log`: "media orphan: stays" on the four.
- **d_mouse_free:** `round-d.jsonl`, check `mouse` of ProbeI with `accessibility_trusted` false and `listen_preflight` false; `down` counts left and right presses.
- **d_mouse_where:** `round-d.jsonl`, `where` of the same check. macos-26-intel had no TextEdit window (the post says "no window"), so nothing could be seen on one (interpreted as not measured there, not as refused).
- **d_keys_live:** `round-d.jsonl`, first check `keys`: 35 seconds, the row written during them (`facts.log`), keys posted after it; neither the tap made at the start nor the one made anew each second heard anything, and its preflight stayed false. The row was written into the database, not switched in System Settings. Run 51997365085: the same for the row alone. Its further run with the posted names says nothing about them: ProbeI's Accessibility row of the focus step was still allowed when it started, so its preflight was true from the first second (IOHIDCheckAccess 0, granted) and it heard the keys before the Input Monitoring row was written. That was a fault of the step; it also shows that Accessibility alone opens the key taps (interpreted from the rows at that time).
- **d_keys_newproc:** `round-d.jsonl`, second check `keys`: preflight true, 8 events heard by each tap.
- **d_focus_desktop:** `round-d.jsonl` of run 51997365085, check `focus` of a process started after the row, beside the "focus states" facts. With no Finder window the Finder's `AXFocusedWindow` is `AXScrollArea` with no subrole (-25212) and its focused element `AXGroup` (-25212), before and after the click on the desktop. After a click on the desktop beside an open Finder window both stay `AXWindow/AXStandardWindow` and `AXList/AXCollectionList` until the next step, on all four. That second case was the value until the third look (interpreted: `desktop-after-click.png` of the same run shows the window inactive after the same posted click in the step's first part). With TextEdit in front the Finder still answers `AXWindow/AXStandardWindow`. `AXMainWindow` and the window's own `AXFocused` were not read. Run 51989344290 gave no value. Third look, run 52011350663 (commit 25fb617fa, "macOS probe", success on the four in 21.4 to 29.3 minutes): after a short posted click on the desktop beside an open Finder window, once and a second time, everything still names the window (`AXFocusedWindow`, `AXMainWindow`, the focused element and its topmost parent, the system-wide focused element); after a rubber band on the same place (press, move 60 points, release) all of them name the desktop on all four images: `AXFocusedWindow` and `AXMainWindow` are `AXScrollArea` without a subrole (-25212), the focused element is `AXGroup`, and the desktop's own `AXFocused` is true; with the window in front again they name the window. One read took 4 to 18 ms, at most 2022 ms (macos-26-intel). The value is the case after the rubber band (interpreted: it is the one in which the Finder itself has given the desktop the focus). Whether a person's plain click does the same as the posted one is not known.
- **d_focus_window:** `round-d.jsonl`, the new process after the row: the Finder's `AXFocusedWindow` is `AXWindow/AXStandardWindow` (its focused element `AXList/AXCollectionList`), error 0. Run 51997365085 read the same.
- **d_focus_live:** With the row alone a running process stayed refused in both runs (`round-d.jsonl`, first check `focus`, `trusted` false in all 60 rows). Run 51997365085, check `focus` under the mark "notification: focus": started without a row, `trusted` stayed false after the row and after `com.apple.tcc.access.changed`, `com.apple.TCC.configuration-profile-changed` and `com.apple.tcc.registry.changed` were posted, and became true in the second in which the distributed `com.apple.accessibility.api` was posted, on all four; its reads then answered. The value is this case (interpreted): a row in the database plus the posted notification is closer to the switch in System Settings than the row alone, but it is not the switch.
- **d_wk_input:** `round-d.jsonl`, check `page`, `trusted` of the key form and of the plain form; identical on the four. The window itself was not the key window in either (`window_is_the_key_window` false).
- **d_wk_screen:** `round-d.jsonl`, check `capture off`: `page_types.getDisplayMedia` and `.frameGetDisplayMedia` "undefined", with the rows allowed and refused; with the switch left on both were "function".
- **d_wk_media:** `round-d.jsonl`, check `capture`: audio "track live" then `NotAllowedError`; video `OverconstrainedError` both times (no camera). With the rows refused WebKit did not call the delegate (`media_delegate_calls` empty).
- **d_cef_media:** `round-d.jsonl`, check `media`: audio continued, track live; video `NotFoundError` without a call of the handler; desktop and display cancelled, `NotAllowedError`. Made-up devices: video bits 2, track live. With the rows at 0 (round-c-cef, bash, the runner agent; the image's own rows for other programs stayed) audio was still a live track.
- **d_panes:** `round-d.jsonl`, check `pane`: titles Accessibility, Microphone, Camera, "Screen & System Audio Recording", "Input Monitoring", "Files & Folders", "Login Items & Extensions", "Desktop & Dock"; the Local Network address gave only "Privacy & Security" (`privacy_page_only`, `pane-Privacy_LocalNetwork.png`), so it is not counted. macos-26-intel: titles "not readable" and `pane-*.png` shows no window at all, the start page included. Run 51997365085 gave the same titles, and none on macos-26-intel.
- **d_reveal:** `facts.log`: `EnableStandardClickToShowDesktop` "does not exist" on the four (absent). `round-d.jsonl`: the Finder window's bounds were the same before and after the click beside it, and `desktop-after-click.png` shows it in place, inactive. On macos-26-intel a tip "Click Wallpaper to Show Desktop Items" stood on the screen.
- **d_lproj:** `round-d.jsonl`, check `languages`: `(de)`, `(zh-Hans-CN)` and `(nb-NO)` picked `de`, `zh-Hans`, `nb`; `(ca)` picked `en`.
- **d_zone:** `round-d.jsonl`, check `zone`: one process read UTC (offset 0) and, after the change, JST (32400).
- **d_memory:** `round-d.jsonl` check `memory` beside "used by the figures of vm_stat" in `facts.log` (percent of vm_stat's figure; the two were read moments apart). rosetta: under translation `host_page_size` is 16384 while the process page is 4096, and `used` differs by 0.6 to 0.7 percent from the native run a moment earlier, taken as the same figure (interpreted).
- **d_gpu:** `round-d.jsonl`, check `gpu`: no key with utilization or activity among the 5 (arm64, `AppleParavirtGPU`) or 76 (Intel, `AppleParavirtAccelerator`) statistics, also in `ioreg-gpu.log`; the Metal `registry_id` is the accelerator's entry id.
- **d_ping:** `round-d.jsonl`, check `ping`, milliseconds: an echo reply for 127.0.0.1 (TTL 64) and for 1.1.1.1 (TTL 51) on the four, DF false; `ping.log` agrees.
- **d_counters:** `round-d.jsonl`, check `network`: the IFLIST2 values are multiples of 1024 (`list_rounded`) while `mib_in` is not, e.g. lo0 on macos-latest 147392 against 146432.
- **d_interfaces:** `round-d.jsonl`, check `network`, `configured`; primary `en0` on the four.
- **d_volumes:** `round-d.jsonl`, check `storage` with the image attached: the volumes without `dontbrowse`; `tcc-storage.log` is empty on the four while the log held 5001 to 9246 lines.
- **d_disks:** `round-d.jsonl`, check `storage`: every `IOBlockStorageDriver` had statistics with bytes read and written.
- **d_firmware:** `round-d.jsonl`, check `firmware`. arm64: `model`, `manufacturer`, `IOPlatformSerialNumber` (length only), `system-firmware-version` of `chosen`, `time-stamp`; no `rom` node; `product-name` in `product`. Intel: the first three on the platform expert, `vendor`, `version`, `release-date` of `rom`.
- **d_processes:** `round-d.jsonl`, the first check `processes` (before Screen Sharing); `ps` counted the same totals, its own-user count one higher (`ps` itself, interpreted).
- **d_tcp:** `round-d.jsonl`, check `tcp` beside the `netstat` lines of `facts.log`: the same established, listening and TIME_WAIT rows for port 5900, with and without Screen Sharing; item lengths 104, 32, 32, 136, 104, 204.
- **d_screen_sharing:** `facts.log`: after Screen Sharing was switched on, `screensharingd` runs as root (and `ScreensharingAgent` as the runner); port 5900 answered "RFB 003.889".
- **d_apple_names:** `round-d.jsonl`, `apple_names`: `remotemanagementd` alone before Screen Sharing, all three with it. `ScreenSharingSubscriber` also ran before it was switched on (`facts.log`); it is not one of the names the check looks for. `ARDAgent` and the virtual machines did not run.

### What it means for the plans of Round D

- **d_tcc_client:** 06-60, 06-62, 06-67, 06-69 and 06-70 write rows for the bundle id (opened app) and for `/opt/hca/hosted-compute-agent` (tests started from a shell). `app` is named, so the app tests stay on every image; a row by path reaches no opened app and `/bin/bash` counts for nothing.
- **d_responsible:** 06-59 counts an opened app's children as its own by the responsible pid; 06-61 names no other program.
- **d_preflight_live:** 06-62 adds `Portal.Permission.Reopen` and its sentence (D-64 (11)) on every image. 06-61 takes no second look, see d_tap_writeback. The notifications that `tccd` names did not refresh the answer either; what the switch in System Settings does to a running process is left to a real Mac.
- **d_tap_hears:** 06-60: `audio_tap` is on for the three legs; stop T is not met. 06-62 builds its tests on the tap. A tap can go deaf on macOS 26 (the evidence above), so 06-60 builds a new one when it hears exact zeros while a program plays (D-089), and a test there must not read a single moment.
- **d_tap_quiet:** 06-60 tells silence by the zeros; nothing changes.
- **d_tap_denied:** 06-61: a refused tap is silent and raises nothing; no tap captures while refused, and the refused app tests stay.
- **d_tap_writeback:** 06-61: no second look is written (`stale` never stands with `tells`), Cargo.toml of sucrose-platform stays. Not foreseen: a tap made after the grant in the same process heard the tone while preflight and the write still said refused; only the samples told.
- **d_tap_unasked:** 06-60: the waiting call is not one of its two, so the long limit of 70 s covers it too (30 s is under 60, the number stays); every Core Audio call of that process waited about 30 s, so its Core Audio thread must be the only one that waits. 06-61: `question:yes` on three images, so without the request function macOS still asks by itself (on macos-26-intel no window was seen, the calls waited all the same). 06-59: `others:stuck`, it reads its list on a thread nothing waits for.
- **d_tap_slowest:** 06-60: ten times the largest value is 3.1 s, under 5 s, so the limit is 5 s.
- **d_tap_rates:** 06-60 takes the device's rate; it equals the tap's everywhere, 44100 on macos-15-intel.
- **d_tap_kill:** 06-60: nothing changes, no 2 s wait for the first rebuild.
- **d_tap_device:** 06-60 rebuilds on a change in either case; the probe proved it on no image (`single` or `unknown`). Its runner test sets the default output through Core Audio itself, which on macos-latest has the "Null Audio Device" to go to; two real outputs are left to the real Mac.
- **d_tap_pids:** 06-60: the volume tests have their instrument on every image.
- **d_sound_list:** 06-59: the rule needs no permission; nothing to tell the maintainer.
- **d_sound_own:** 06-59: its rules hold as written (`responsible` and `own`); no bundle id list is needed for Sucrose's own pages or player.
- **d_sound_beep:** 06-59 treats `systemsoundserverd` as the alert sound's program.
- **d_sound_paused:** 06-59: the flag goes about 7 s after a pause; no sentence for `stays`, though the rule is late by that much.
- **d_media_test:** 06-64: `media_session` is true on all three legs by the second run. The test answered 4 once on macos-26-intel while the stream worked, so 06-63 must try it again before it calls the way closed, and that leg can fail for this reason.
- **d_media_stream:** 06-64: a plain program is read as the player, so the fixture of its Task 2 can stay a plain program; 06-63 needs no app bundle.
- **d_media_own:** 06-63 and 06-64: the app's own page can be reported on every image, as `com.apple.WebKit.GPU` with the app as parent, so "own wallpaper" (D-64 (8)) is told by the parent or the responsible process. The report does not come every time, so no test may expect it or its absence.
- **d_media_orphan:** 06-63 ends the reader itself, as planned.
- **d_mouse_free:** 06-65: the mouse is read without a permission; stop M is not met.
- **d_mouse_where:** 06-65: events arrive over the desktop, other windows, the Dock, the menu bar and beyond the display; nothing changes.
- **d_keys_live:** 06-67, 06-68 and 06-69: a running process does not hear after the row, neither through its tap nor through a new one, so the restart of the renderers comes only with the next start of Sucrose and the refusal's text of 06-69 keeps its last sentence. Accessibility alone lets the taps hear and IOHIDCheckAccess answer granted, which 06-67 and 06-68 allow for (they ask macOS's own answer and refuse both rows together).
- **d_keys_newproc:** 06-67 to 06-69: a process started after the grant hears, so the tests that need the permission start a new one.
- **d_focus_desktop:** 06-68: the desktop with the focus and a Finder window in front read differently on every image, so `focus_exact` is true on every leg, the precise way is offered as D-13 says, and `finder_focus` takes `AXScrollArea` for the desktop and `AXWindow` for a window. The step that gives the desktop the focus in `perm_allowed_focus_tells_the_desktop_from_a_finder_window` is a short drag on the desktop (press, move about 60 points, release), because a short posted click does not move the Finder's focus on the images. A real Mac shows whether a plain click does (a row of 06-REAL-MAC.md, written by 06-69 with its other rows).
- **d_focus_window:** 06-68 and 06-69: a focused Finder window reads as `AXWindow/AXStandardWindow`, and so does the desktop beside it.
- **d_focus_live:** 06-69 Task 1: its precondition holds (`yes`), so it starts without new words. That rests on the posted notification; only a real Mac shows that the switch in System Settings brings it, and without it a running Sucrose learns of the grant at its next start. 06-68 changes nothing; if the precise way is dropped, neither matters.
- **d_wk_input:** 06-66: every kind of input reaches WKWebView when the window answers isKeyWindow (a move and hover need that answer); a right click opens WebKit's menu unless the view empties it, which 06-66 plans.
- **d_wk_screen:** 06-70: the switch removes `getDisplayMedia` from the page and new frames; stop S is not met.
- **d_wk_media:** 06-70: the tests can prove the microphone on every image and no camera; a refusal is answered by macOS before the delegate is asked.
- **d_cef_media:** 06-70: its handler as planned; camera tests use the made-up device; a refusing row did not stop CEF's audio, so only the answer of macOS that 06-70 reads itself before it continues holds a refusal. It starts (no `no-call`, no `open`) and stop S is not met.
- **d_panes:** 06-61 (AudioCapture) and 06-68 (ListenEvent, Accessibility, Desktop) link to their panes. 06-71: Files and Folders opens, Local Network does not; its button goes where `SettingsPane::targets` sends it (that address opened Privacy & Security, one level above). macos-26-intel is left without an answer.
- **d_reveal:** 06-68 and 06-69: the setting is absent on a fresh image and a posted click moved no window; with `+still` on every image 06-68 keeps the cause and a real-Mac row decides.
- **d_lproj:** 06-61: the three folder names work; nothing changes.
- **d_zone:** 06-55 needs no `tzset`.
- **d_memory:** 06-55: the figure of the facts file and `host_page_size` are right, under Rosetta too.
- **d_gpu:** 06-56: on every image the driver reports no utilization, so the group and the rule say the load cannot be read and every leg gets `gpu_load: none`; the reader itself is proven on the real Mac alone.
- **d_ping:** 06-57: unprivileged ICMP works to 127.0.0.1 and out, so its ping tests can use ICMP on every image; the DF bit is in `reply[7]` (XNU hands the IP header's length and offset in host order).
- **d_counters:** 06-57 reads IFMIB; NET_RT_IFLIST2 rounds to 1 KiB.
- **d_interfaces:** 06-57: the names come from SystemConfiguration; `en0` is primary, and the arm64 images also list an idle `en1`.
- **d_volumes:** 06-56: capacity keys raise no permission line, the filter leaves "/" and a browsable image; nothing changes.
- **d_disks:** 06-56: disk counters are read from `IOBlockStorageDriver`; nothing changes.
- **d_firmware:** 06-56: every payload field has a source; on arm64 the vendor is the manufacturer and there is no `rom` node.
- **d_processes:** 06-58: the list is cheap enough for its poll; nothing changes.
- **d_tcp:** 06-58 reads the table with these offsets; the Screen Sharing part of the rule stays.
- **d_screen_sharing:** 06-58: process and established connection on 5900 tell it, as D-46 says.
- **d_apple_names:** 06-58: `remotemanagementd` and `ScreenSharingSubscriber` run on a Mac where nobody shares, so neither may mark a session; D-64 (3) settles the lists.

No stop is met: stop M (d_mouse_free has events on every image), stop S (d_wk_screen is `gone` everywhere and d_cef_media says `screen:refused`) and stop T (d_tap_hears is a number everywhere).

## The sound output and the microphone (06-72)

CI run 53189167584 (push 6, run 1) was the first with a usage text for the microphone in `Sucrose.app`. On both Intel images macOS then asked for the microphone while a Video wallpaper with sound played in mpv and no page asked for anything, and from then on no program of the Mac could open its sound output, `afplay` among them, until the end of the job. These images have one sound device, with an output and an input. The arm64 images have a device for each and showed nothing.

Six probe runs followed (job `sound_output`, small programs in bundles of their own; macos-15-intel and macos-26-intel agree, but for the one row that says otherwise). "Asks" means that macOS's log names the question (`AUTHREQ_PROMPTING`, `kTCCServiceMicrophone`) and that `afplay`, started meanwhile, stood still.

| Run | What played or asked | Result |
|-----|----------------------|--------|
| 53203555317 | no usage text, a unit opened as mpv does | plays, no question |
| 53203555317 | usage text, never answered: an output unit as in mpv, as in libVLC, with the input switched off by name, an audio queue, AVPlayer, AVSampleBufferAudioRenderer, an IO procedure, the same with its input streams off | asks, each of them, before the first sound; the call itself stands still |
| 53203555317 | usage text, sound of a page in WKWebView | plays, no question |
| 53203555317 | usage text, the microphone refused or allowed before | plays, no question (macos-15-intel; on macos-26-intel the Mac's sound had not come back from the questions before, so these two said nothing there) |
| 53205498749 | `kAudioHardwarePropertyProcessInputMute` set first; a private aggregate device with no input channel of its part | asks |
| 53205498749 | the bundle under the hardened runtime, without `com.apple.security.device.audio-input` | plays, no question; asking for the microphone is refused at once, without a question |
| 53205498749 | the same with the entitlement | asks |
| 53205498749 | the microphone asked for by name (`AVCaptureDevice`), the question on the screen | the other program plays: only a question that a sound output raised holds the sound up |
| 53206254458, 53206873127 | a bundle under that runtime without the entitlement, and beside its program another one, without the runtime or with the entitlement, as its child or answering for itself | no question for a sound, and none for the microphone either |
| 53207558555, 53208047526 | the other program in a bundle of its own inside the first, without and with the entitlement | the same: macOS judges by the outer bundle |

Meaning: in one app it is all or nothing. Either `Sucrose.app` may ask for the microphone, and then the first sound of mpv, libVLC, the built-in player or CEF raises the question on a Mac whose sound output has an input too, or it may not, and then no page gets the microphone. Only WKWebView's own sound raises nothing. Which real devices count is not measured: one Core Audio device with both directions, as USB headsets and audio interfaces often are. The camera has nothing to do with it.

## The revealed desktop (06-72)

In CI runs 53189167584 and 53209680868 a Gif theme in WKWebView turned white on macos-26-intel after its first picture, and later in the same jobs the Portal's window stood on the screen and was not drawn again. In the second run every picture from then on has the darkened edge that macOS 26 draws while "Click wallpaper to reveal desktop" has moved the windows aside; CEF's pages were drawn all the same. Five probe runs (job `reveal`, a small program with the window and the web view of a wallpaper, on macos-latest, macos-15-intel and macos-26-intel) asked whether that state does it.

| Run | Step | Result on the three images |
|-----|------|----------------------------|
| 53223958400 | a click on the wallpaper with an ordinary window open, twice there and back | the desktop is revealed (the Dock puts a layer 18 over the whole display), AppKit calls every window visible, the pages go on and are drawn |
| 53224367492, 53224957752 | the covering window of the engine tests, then a new wallpaper; another program's window gone meanwhile | drawn every time; the covering window takes the desktop back |
| 53227684419 | the ordinary window gone while the desktop is revealed | drawn every time |
| 53228269299 | the wallpaper's window made while the desktop is revealed, and the desktop taken back while it runs | drawn every time, AppKit says visible |

Meaning: the revealed desktop by itself does no harm to a wallpaper, also not to one that starts while it is revealed. What macos-26-intel came to after the many posted clicks of the engine tests was not reproduced; that macOS then counts windows in view as covered fits all that was seen (WebKit and GPUI stop drawing by that word) and is not proven. The jobs keep the setting off from the start now, and the log of a renderer and of the Portal says what macOS counts their window as.

## Looping sounds in WKWebView (06-75)

In CI run 53260748227 a looping tone stood at its start for 6.6 s on macos-15-intel, with Sucrose's script in (`LOOP_GOES_ON` in `sucrose-engine-webkit/src/host.rs`). The job `loop` plays quiet WAV tones and the tone video in a small program with the web view of a wallpaper, looks at every element 40 times a second and keeps WebKit's own log. Five runs; the ways are WebKit alone, the script of 06-72 ("old") and the one of 06-75 ("new").

What WebKit's log says at the end of a round on macOS 15 (run 53269370071):

```
seekCompleted finished = true
didEnd currentTime: 0.000027, seeking: false
current time (0.000027) is greater then duration (0.000027), looping
```

WebKit starts the element over at its end, and the player's word of that end comes after the seek. `MediaPlayerPrivateAVFoundation::didEnd` takes the place the element is at for its length, "since we are definitely at the end of the movie". From then on `duration` and `currentTime` are some millionths of a second, until the player truly reaches the end of its round. On macOS 26 the same word comes at 0 or at the true end, and the length stays.

| Run | Images | What was played | Result |
|-----|--------|-----------------|--------|
| 53269370071 | macos-latest, macos-15-intel, macos-26-intel | WebKit alone | one sound stopped for good after a round: 5 s long, silent for 25.8 s, length kept (macos-26-intel). On macos-15-intel nearly every round loses the length; the sound plays on, its place stands |
| 53269370071 | the same | the tone video | never stood or lost its length on any image |
| 53269370071 | macos-15-intel | old script, a sound of 5 s | started over after about 2.4 s in every round, because its place stands |
| 53271927999 | macos-15 (Apple silicon) | one sound of 1 or 5 s, 20 to 32 s | seeks without end, five a second: old 4 of 4 runs (13 to 23 s), alone 1 of 4 (25 s), pausing until the seek is over 1 short one in 4 |
| 53271927999 | macos-15-intel, two machines | the same | old 3 of 8 runs (2 to 15 s), alone none of 8 |
| 53271927999 | the five legs | ways out of the endless seeks | starting the element over brought them back up to four times; pausing it until the seek was over ended them at the first try |
| 53273904492 | macos-15-intel, two machines | one sound of 1 s | old 3 of 6 runs endless (6 to 14 s), new none of 6 |
| 53273904492 | macos-15, two machines | one sound of 1 or 5 s | old 4 of 4 runs endless (11 to 23 s), new none of 4 |
| 53273904492 | the same four machines | a page that starts its sound of 1 s over itself | old 21 times endless (14 s at the longest); new 18 times, each ended at the first try, 2.4 s at the longest |
| 53273904492 | macos-latest, macos-26-intel | everything | no length lost, no endless seek, old and new alike |
| 53278055992 | macos-15, two machines | one sound of 5 s | old 8 of 8 runs endless (15 to 16 s), alone 1 of 8 (17 s), new none of 8 |
| 53278055992 | macos-15, two machines | a page that pauses its sound of 5 s, sets it to its start and plays it | the page answered no more: alone 8 of 8 runs, old 8 of 8, new 1 of 8. WebKit's GPU process waits for a lock in `AVPlayerItem`'s `currentTime`, the page for that process |
| 53278055992 | macos-15-intel | the same | no page stopped |
| 53280600434 | macos-15, two machines, macos-15-intel, macos-latest, macos-26-intel | the new script with every restart after the seek | one sound of 1 or 5 s: 30 runs, no endless seek, nothing paused, no page stopped. Twelve sounds at once: seven starts after a round that was overdue, all on macos-15, none still for more than 3.9 s. Where the page starts its sound over itself: 29 endless seeks, each ended, 3.0 s at the longest; on macos-15 the page still stopped in 2 of 6 runs with the sound of 5 s, in none elsewhere |

Meaning: the two faults are WebKit's. The script still starts a player that stands still, on every macOS. On macOS 15 it must not take a standing place for a standing player, and the old form, which did, made the endless seeks far more frequent than WebKit does by itself. Looping video is not concerned.

## Remote tools that wait (D-68)

RustDesk, AnyDesk and TeamViewer can run in the background while nobody is connected, and their names then held the Remote rule all the time. Probe run 53307132018 (job `remote_tools`, macos-latest and macos-15-intel) installed the three with Homebrew and looked at their processes as a program of the signed-in user, without a permission. RustDesk's source was read at `0e8cfbf5`; of AnyDesk 9.8.2 and TeamViewer 15.85.6 the texts inside their packages.

| Tool | While it waits | During a session | After it |
|------|----------------|------------------|----------|
| RustDesk 1.5.5 | `RustDesk --server` of its LaunchAgent, no power assertion | a real session from the runner into itself: `--server` holds `PreventUserIdleSystemSleep` and `PreventUserIdleDisplaySleep` ("User requested"), a second process `RustDesk --cm` runs, and the side that connects holds `NoDisplaySleepAssertion` ("Disabling display sleep") | `--server` alone again, no assertion |
| AnyDesk 9.8.2 | opened by a person: one process with a window and one with an icon in the menu bar (`--control`), no assertion; its LaunchAgent (`com.philandro.anydesk.Frontend`) could not be installed on the runner | not tried; the program holds "AnyDesk user using this computer remotely" and "Awake display for incoming Anydesk connection" beside `NoDisplaySleepAssertion` | not tried |
| TeamViewer 15 | not started at login as Homebrew installs it, and gone after Quit; opened by a person: one process with a window, no assertion | not tried; of the assertion calls its programs use `IOPMAssertionDeclareUserActivity` alone | not tried |

Both images gave the same answers. `IOPMCopyAssertionsByProcess` needs no permission and names the processes of every user.

Meaning: a power assertion tells a RustDesk session in both directions, and by its own words an AnyDesk session into the Mac. For AnyDesk and TeamViewer a window on screen counts as use too, because nobody has watched the other sessions; RM-121 looks at them on a real Mac. Not seen by this: a session into the Mac through RustDesk after its owner turned off "keep awake during incoming sessions" in RustDesk.

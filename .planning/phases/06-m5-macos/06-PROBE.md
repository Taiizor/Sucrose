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

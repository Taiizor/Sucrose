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

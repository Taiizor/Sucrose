# Phase 6: the real-Mac list

This is the one list of the batched session on a real Mac after Round F (06-CONTEXT D-01 and D-38): every fact that only that session can prove. The hosted macOS images have one paravirtual display at 1x, no GPU for OpenGL and macOS 15 and 26 only.

Rules:

- Every plan of Rounds B to F adds the rows it cannot prove on a runner. No row is removed.
- `Status` is `open` until the session; then `pass`, `fail` or `not checked`, with what was seen.
- The logs named below are the newest files of `~/Library/Application Support/Sucrose/Log`.

| Id | Fact | From | Step on the Mac | Expected observation | Status |
|----|------|------|-----------------|----------------------|--------|
| RM-01 | The video wallpaper is drawn by accelerated OpenGL | 06-08 | Use a Video theme with the mpv engine and read the renderer's log | The render context line says `renderer="hardware"`, not `"software"` | open |
| RM-02 | Video is decoded by VideoToolbox | 06-08 | With hardware decoding on, use an H.264 Video theme and read the renderer's log | `playback started` has an `hwdec` that is not `no` | open |
| RM-03 | Sound plays without gaps | 06-08 | Play a Video theme with sound for 10 minutes and read the renderer's log | No `Audio device underrun` line | open |
| RM-04 | Audio and video stay in step on a GPU | 06-08 | The same 10 minutes of RM-03 | No `Audio/Video desynchronisation` line | open |
| RM-05 | A backing scale above 1 (Retina) is used | 06-08 | Use a Video theme on the built-in Retina display and read the service's and renderer's logs | `desktop surface attached` says a scale above 1; the picture fills the display, sharp, not a quarter of it | open |
| RM-06 | Two real displays each get their wallpaper | 06-08 | Connect a second monitor and use a theme | Both displays show the wallpaper, each filled, in the chosen display mode | open |
| RM-07 | macOS 14.x, the supported minimum, works (only if the Mac has it) | 06-08 | Note the macOS version; on 14.x repeat the rows above and below | On 14.x the same observations; on a newer macOS the row stays `not checked` with the version | open |
| RM-08 | The wallpaper lies above a real wallpaper picture and under the Finder icons | 06-08, 06-PROBE `level` | Set a macOS wallpaper picture, keep files on the desktop and use a theme | The theme covers the picture; the desktop icons lie on top of the theme and can be clicked | open |
| RM-09 | Finder icons lie above the wallpaper on macOS 26 | 06-08, 06-PROBE | On macOS 26, repeat RM-08 (the runners showed it on macOS 15 only) | The icons are visible over the theme | open |
| RM-10 | A display keeps its assignment after it is unplugged and plugged in again (the display UUID) | 06-08, D-48 | With two displays and a theme per display, unplug the second one and plug it in again | The second display shows its own theme again | open |
| RM-11 | Memory and CPU of a release build | 06-08 | With a release package, play the measurement video and read Activity Monitor for every Sucrose process | Numbers recorded in `docs/MEASUREMENTS.md` | open |
| RM-12 | A second macOS user cannot use the service's socket | 06-04, 06-08 | While Sucrose runs, connect to its socket from a second user account | The connection is refused | open |
| RM-13 | The end of the screen saver reaches Sucrose | 06-09, 06-PROBE `b_screen_saver` | With the screen saver rule on, let the screen saver start, dismiss it, sign in again if asked, and read the service's log | The wallpaper pauses at the start and resumes after the screen saver ends; note whether it resumes without an unlock | open |
| RM-14 | The held picture of a Heavy pause needs no Screen Recording permission | 06-09, 06-PROBE `b_own_capture` | Without giving Sucrose the permission, set the pause type to Heavy and lock the screen or cover the display | The last picture stays on the desktop, no permission dialog appears, and the log says `heavy pause` | open |
| RM-15 | A log out, restart and shutdown are not cancelled by Sucrose: macOS posts the power-off notice before the quit request | 06-10, 06-13 | With Sucrose running and a wallpaper playing, choose Log Out, then repeat with Restart and Shut Down, and once more with an app that asks to save a document first, answered after more than a minute | Each one goes through; macOS never reports that Sucrose interrupted it, and at the next start the service log shows no `Quit chosen` for that moment | open |
| RM-16 | macOS lists the screen saver it started by itself as a running application (the process-gone end of the screen saver state) | 06-10, 06-13 | With the screen saver rule on, let the screen saver start by itself after the idle time, then dismiss it without locking and read the service's log | The wallpaper resumes within about 10 s; note whether `didstop`, the unlock or the look for the process ended it | open |
| RM-17 | A mirrored pair of displays is one monitor | 06-12, 06-13 | With two displays and a theme in use, turn on mirroring, read the service's log, then turn mirroring off | While mirrored one renderer plays; after leaving the mirror the second display gets its own renderer | open |
| RM-18 | A native fullscreen app pauses the wallpaper where the menu bar stays visible in fullscreen (it then lies below the bar and may read as a zoomed window) | 06-12, 06-13 | Set System Settings > Control Center > Automatically hide and show the menu bar to Never, keep the fullscreen rule on Pause, put an app in native fullscreen and read the service's log | The log says `rule active condition=FullScreen` and the wallpaper pauses; if it does not, note that a fullscreen app below the bar is not seen | open |
| RM-19 | A fullscreen game window above the menu bar level pauses the wallpaper (GLFW, SDL or winit in exclusive fullscreen) | 06-12, 06-13 | With the fullscreen rule on Pause, start such a game in exclusive fullscreen and read the service's log | The log says `rule active condition=FullScreen`; the wallpaper pauses and plays again after the game ends | open |

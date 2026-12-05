---
phase: 05-m4-product-features
plan: 18
subsystem: round-a-checkpoint
tags: [maintainer-checkpoint, round-a, ui-06, sec-01, tray-04, desk-08, desk-09, desk-11, rtl, measurements, translation-review]
requires:
  - phase: 05-m4-product-features
    provides: "Round A plans 05-01..05-17 (25 languages, RTL, shared HTTP client, tray menu, Scheduler and Priority startup, desktop icons, OS wallpaper, Stay Awake, Rust-only texts in 24 languages)"
provides:
  - "The Round A check: Task 1 machine proofs U0..U7 on the release build of HEAD 3f71a439, the maintainer's parts L, R, TR1, T, S, D, W and K, the measurements M1..M5, the log checks G1..G6"
  - "Four requirements marked Complete by the Complete rule: SEC-01, TRAY-04, DESK-08, DESK-11 (history; DESK-09 Complete after the 2026-12-05 addendum below, so five requirements are Complete: SEC-01, TRAY-04, DESK-08, DESK-11, DESK-09)"
  - "Round A rows and a reading paragraph in docs/MEASUREMENTS.md; the FEATURES statuses of the Round A rows; the real-machine caret, tray and font results in docs/GPUI.md; the Turkish review marks cleared"
  - "Findings for /gsd-debug and /gsd-verify-work: the Windows slideshow is not turned off (W2), the right-to-left glyph order (limit 1, R1 waits), the Windows CI red, the tray Customize parity gap (history; DESK-09 Complete after the 2026-12-05 addendum below; W2 was fixed in cdd456cb)"
affects: [gsd-debug, verify-work, phase-5-verification, 05-19, 05-20]
plan_head_before: 3f71a4395dd8e9d16dafc782268c84608e1c8f4a
plan_head_after: 1673c94cb40d55dbc7b7de666e7b5d772bc93b32
actuals:
  tokens: 15000
  tasks: 3
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A step the maintainer called ok is still read against the logs and the registry (S1..S5 against the task, the Run value, Userinit and the C# task hash; W1 against both monitors' pictures)"
    - "A scratch setting that the legacy migration carries (AppVisible=false) hides a surface from a checkpoint: U7 must set every key the checkpoint needs"
key-files:
  created: []
  modified:
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
    - docs/GPUI.md
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml
key-decisions:
  - "Requirements are marked by the Complete rule cell by cell: DESK-09 stays out (W2 failed, G6 lacks the slideshow line; history, DESK-09 is Complete after the addendum of 2026-12-05 below), UI-06 stays out (R1 not checked while limit 1 is open); UI-04, TRAY-02 and DESK-10 are never listed in Round A"
  - "G4 is read as passed on the outcomes and their order, the read-backs and the absence of an elevated verb outside S3..S5; the exit codes of the elevated verbs are not printed in the log, and the code and the log show that each verb that ran exited 0 (only code 0 maps to success, every other outcome logs a warning or its own refused line, and the only such lines are the refusals, where no elevated process ran)"
  - "TR1 accepted the Turkish texts without fixes, so the Turkish review marks were cleared"
  - "Addendum (2026-12-05, DESK-09): the fix cdd456cb, the toggle's human-verify run, the Background Image apply check (quick 261205-743, C0 to C8) and the Windows Slideshow live-row check passed on the real desktop, so DESK-09 is Complete by the rule (case 1): W2 by its corrected check, accepted by the maintainer on 2026-12-05 (\"Kabul ediyorum\"), G6 by its original line `os slideshow checked active=true changed=true`, observed after the fix; the maintainer chose a real run of the live-row path (\"3 dk satır kontrolü\") over accepting the reasoning; the two-monitor Settings slideshow and three other items stay recorded as not run"
requirements-completed: [SEC-01, TRAY-04, DESK-08, DESK-11, DESK-09]
duration: 37min active (the maintainer's run of 67 min is not counted)
completed: 2026-12-04
status: complete
---

# Phase 05 Plan 18: Round A checkpoint Summary

**Round A is proven on one release build: the machine proofs, the maintainer's real-machine run (tray, startup, desktop icons, Windows picture, Stay Awake) and five measurements mark SEC-01, TRAY-04, DESK-08 and DESK-11 Complete; DESK-09 fails on the Windows slideshow (W2) and UI-06 waits for the right-to-left glyph order.** (Addendum 2026-12-05: DESK-09 is Complete after cdd456cb and quick 261205-743; this line is history.)

## Performance

- **Duration:** 37 min of agent time (Task 1 about 24 min, Task 3 unattended part about 13 min); the maintainer's run (T0 18:28:18Z to 19:35:36Z) is not counted.
- **Started:** 2026-12-04T17:51Z. **Completed:** 2026-12-04T19:50Z.
- **Tasks:** 3 (Task 1 and the unattended part of Task 3 by this executor; Task 2 and the maintainer's parts of Task 3 by the orchestrator).
- **Files modified:** 5 (docs and the two review lists); everything else was written under target/ only.

## Accomplishments

- Task 1: the release build of HEAD 3f71a439 passed `cargo xtask ci` (3108 passed, 0 failed, 78 suites) and the Linux container pair (2953 passed, 0 failed, 78 suites); U1..U7 passed (U4 on its second attempt, see below).
- The maintainer's run covered every step the plan asks for; S1..S5, D1, W1 and K1 passed, W2 failed, R1 was not asked. (history; DESK-09 Complete after the 2026-12-05 addendum below)
- M1..M5 measured; the Round A rows and the reading paragraph are in docs/MEASUREMENTS.md.
- G1..G6 read on the copied logs; G6 lacks the slideshow line because W2 failed. (history; DESK-09 Complete after the 2026-12-05 addendum below)
- The Turkish texts were accepted; 216 Portal and 34 service review marks of tr were cleared.

## Task 1 proofs (scratch under target/round-a-*, release build, logs in target/round-a-proofs)

| Step | Result | Evidence |
|---|---|---|
| U0 | passed | HEAD 3f71a439, SUMMARYs 05-01..05-17 committed; `cargo xtask ci` exit 0, 3108 passed, 0 failed, 78 suites; release build of `sucrose` and `sucrose-portal` and the pseudo build (`--features pseudo-locale --target-dir target/pseudo`) rebuilt from HEAD, exit 0 |
| U1 | passed | `localize --check` exit 0 (every file "is current"); `sucrose-core language` 12 passed; `sucrose-portal` 590 passed (24 `rtl_` tests); `sucrose` filters tray_menu, i18n, startup, keep_awake, os_wallpaper 153 passed; `foundation` 7 passed, 1 ignored; 0 failed; the named tests (`every_language_resolves_the_required_keys`, `live_switch_relabels_every_page`, `live_switch_relabels_library_and_chrome`, `a_culture_change_is_saved_and_broadcast`, `setting_rows_up_to_the_current_round_have_rows`, `report_issue_opens_the_fixed_https_issue_address`, `settings_opens_the_portal_at_general`, `priority_needs_the_confirmation`) exist under these names and ran ok |
| U2 | passed | `sucrose-http` 36 passed; live tests 5 passed (`UnknownIssuer`, `NotValidForName`, `Expired`, `Unreachable` and `live_soferity_release_over_validated_tls` ok); `policy` 5 passed; `webview2_bootstrapper_downloads_and_passes_the_signature_check` ok; Cargo.lock has no `native-tls` (the only match is `openssl-probe`) |
| U3 | passed | `scheduler` ignored test passed; `scheduler_startup_writes_and_removes_its_task: round trip checked`; `the_real_userinit_value_round_trips_through_the_transforms` ok, `userinit` 11 passed; the before and after snapshots (C# task hash, Run key, Userinit, \Sucrose\Sucrose.Service task, UserinitBackup) were identical; nothing written |
| U4 | passed on the second attempt | Run as two commands (Deviation 7). `desktop_icons_state_is_reported_without_a_change` ok. `stay_awake_holds_while_a_wallpaper_plays` failed four times in 30 s with `another program already holds the system or the display awake (0x2)` (kept in `U4-2-attempt1-failed.log`; the holder was not named because `powercfg /requests` needs an administrator terminal); about 8 minutes later: `system execution state 0x0`, `0x3` (wallpaper playing), `0x0` (setting off) and the test ok, no skipped line. Probe: `monitors=2 with_picture=2 transcoded_name=0 displays=2 matched_device_paths=2 slideshow_active=Some(false)` |
| U5 | passed, findings below | 18 captures (library and General page in AR, HE, DE, RU, JA, KO, ZH, HI and the pseudo build) in target/round-a-captures; the `language applied` lines of the runs were not kept (Deviation 2) |
| U6 | passed | Container: `rustc 1.99.0 (b940084d7 2026-09-28)`; `cargo clippy --workspace --all-targets --locked -- -D warnings` finished with no warning; `cargo test --workspace --locked` 2953 passed, 0 failed, 78 suites. macOS: `gh run list` shows run 47389014646 on 39c1aa24 (the 05-17 completion commit, before the seven review commits): Linux x86_64 and aarch64, macOS aarch64, fmt and deny succeeded; the three Windows Test legs failed (see findings) |
| U7 | passed with two scratch repairs | target/round-a made by the plan's exact command; a 10 s run placed `wallpaper placed monitor=\\.\DISPLAY1 ... theme="tone-video"` and `monitor=\\.\DISPLAY9 ... theme="video-clip"` and started both Mpv engines; the Log folder was deleted afterwards; `rtl-text.txt` written |

U5 findings: Arabic and Hebrew mirror as the UI-SPEC says (tabs and titles at the right, controls at the left, back arrow at the right), except the caption buttons, which sit at the top left (limit 5); their words are drawn back to front (limit 1, still open); JA, KO, ZH and HI show no missing glyph and no clipped line (the explicit fallback font list stays unused); DE, RU and the +40% pseudo texts wrap in rows and show no cut container. Rows below the fold, a window narrower than 916 px and the other 16 languages were not looked at.

## Ready gate (Task 2)

The orchestrator presented the gate in Turkish with the step map. The gate facts were: HEAD 3f71a439; DISPLAY9 attached; no C# process running; no screen saver (`SCRNSAVE.EXE` absent, `ScreenSaveTimeOut` 60 with no saver); the same picture on both monitors (content hash 357559D77BC6, same path hash), `BackgroundType` 0 (picture), `HideIcons` 0.

Reply, verbatim and translated:
- "Başla" (Start).
- S3..S5 consent: "Onaylıyorum" (I consent).
- W1 and W2: "İkisi de olur" (both are fine).
- Extra reading for K1, free text: "ekle fakat ben bununla ilgili cef ve webview2 reposuna issue ya da discussion açmıştım galiba. https://github.com/cefsharp/CefSharp/discussions/4996  https://github.com/MicrosoftEdge/WebView2Feedback/issues/4957 https://github.com/MicrosoftEdge/WebView2Feedback/discussions/4956" (= add it; I think I opened an issue or discussion about this in the CEF and WebView2 repositories, links given). It was added as A10 below.

## Task 3: the maintainer's run

T0 (Portal start with focus, `SUCROSE_LOG=info`, `SUCROSE_DATA_DIR` = target/round-a): 2026-12-04T18:28:18.542Z. The parts ended at 19:35:36.772Z. At 19:22:52 the maintainer chose Close Applications from the tray by mistake; the orchestrator started Sucrose again at 19:24:35. Everything was stopped at 19:35:37 (the service needed `/F`) and tasklist read 0.

### Replies (verbatim, with translations)

| Step | Reply | Translation | Checked against |
|---|---|---|---|
| L (L1, L2) | "her şey tamam gibi ama tepsi simgesi görev çubuğunda görünmüyordu, yok yani. tepsi simgesi kısmını test edemedim" | everything seems fine, but the tray icon did not show in the taskbar, it was not there; I could not test the tray part | The scratch settings carried `General.AppVisible=false` from the legacy migration and U7 did not set it, so the service logged `module off name="tray"`; the maintainer turned the icon on at 18:31:14 (`setting changed setting=AppVisible(true)`). Language lines: Portal and Service `language applied` de 18:29:09 and ar 18:29:45 (Portal `direction=Rtl`), again de 18:32:02 and ar 18:32:15 with `tray direction rtl=true` and `tray menu updated locale="ar"` |
| L tray re-ask (L1 German, T2 Arabic) | "arapçadan çok anlamadığım için kavrayamadım metinler rtl-miltr mi. ama arapçada sağdan başlayıp sola doğru hizalanmış metinler. çevirilerde de sorun yok gibi. tepsi title kısmı da çeviriler işe yarıyor ama arapçada title sanırım türkçedeki gibi soldan sağa doğru yazılıyor galiba" | since I don't understand much Arabic I could not grasp whether the texts are RTL or LTR; but in Arabic the texts are aligned starting at the right and going left; the translations seem fine too; the tray title part, the translations work, but in Arabic the title I think is written left to right like in Turkish | T2: the native menu right-aligned and translated; the tray title or tooltip seen as left to right; word order not judgeable by the maintainer |
| R1 | not asked | R1 waits for the glyph-order fix (limit 1): the maintainer cannot read Arabic and the words are drawn back to front | not checked |
| R2 | "R tamam" | R done | The Arabic and Hebrew lines of rtl-text.txt pasted into the library search box: the caret moved in the arrow direction and the selection covered where the caret went |
| TR1 | "Türkçe tamam" | Turkish OK | Priority chosen on General, the "Öncelikli başlatma açılsın mı?" dialog read, Tab to "Mevcut Başlatmayı Koru" and Space once: the dialog closed and nothing changed (no `SetStartup` line). No fixes were asked, so the review marks of tr were cleared |
| T | "özelleştirme seçeneğine tıklayınca ayrıca portal arayüzü de açılıyor property ile." | when I click the customize option the Portal interface opens too, together with Property | With the Portal main window closed, tray Customize opens the Portal main window together with the properties editor (parity finding F3). The other T items were not mentioned and were recorded as expected: Close All 18:41:55 (tray rebuilt with Open Wallpaper), both wallpapers placed again 18:41:58, `the issue page was opened in the browser` 18:42:15, Portal `the tray asked for the properties editor, it opens when the library is scanned` |
| S1 | "S1 yapıldı" | S1 done | \Sucrose\Sucrose.Service task exists, its action is the release sucrose.exe, the C# task is identical, Userinit unchanged; `startup entry written mode=Scheduler` 18:43:52 |
| S2 | "S2 yapıldı" | S2 done | task gone; Run value `Sucrose.Service` = quoted release exe path; Userinit unchanged; `startup entry written mode=Normal` 18:44:27 |
| S4 | "Önde açıldı, Hayır dedim" | it opened in front, I said No | Userinit equals the snapshot; Normal entry kept; `the elevation prompt was refused, nothing changed mode=Priority` 18:52:22 and 18:52:45 (two attempts) |
| S3 | "S3 yapıldı" | S3 done | Userinit = the original token first, unchanged, then the release exe; `HKLM\Software\Sucrose\UserinitBackup` holds the original value; Run value removed; `startup entry written mode=Priority` 18:57:14 |
| S5 | "S5 yapıldı" | S5 done | Log: 18:57:50 entries removed, 18:57:58 Priority written again, 18:58:12 WARN `the startup entry could not be removed error=the elevation prompt was refused mode=Priority` (None, answered No: the UacRefusedLeave case), 18:58:34 entries removed. Final: Userinit equals the snapshot byte for byte; no Run value; no task; C# task identical; the UserinitBackup key now exists (absent before), by design |
| D1 | "D1 tamam" | D1 done | `desktop icons set visible=false` 19:00:36, `visible=true` 19:00:37; `HideIcons` unchanged at the end |
| W1 | (first attempt void; then "Kendi resmim geldi" and "İkisini de yaptım") | my own picture came back; I did both | The first attempt applied nothing by design (the wallpapers had been closed from the tray since 18:44:05) and its M5 sampled only the service. After Open Wallpaper: DISPLAY1 = the tone-video thumbnail, DISPLAY9 = Cache\Wallpaper\video-clip.png (`os wallpaper set monitor=0` and `monitor=1`); M5 taken 19:08:38-19:08:58; tray Close All: both monitors read equal to the snapshot (content and path hash), `os wallpaper restored monitors=2` 19:09:39; Open Wallpaper (thumbnails set again 19:16:59), Background Image off: both monitors equal to the snapshot, `os wallpaper restored monitors=2` 19:17:18 |
| W2 | "Sen API ile aç"; then "ayarı açarken ayarlarınız kaydedilemedi tekrar deneyin diyor" | you turn it on through the API; then: while turning the setting on it says your settings could not be saved, try again | FAIL. Windows Settings would not keep the Slideshow choice: it went back to Picture by itself (no Sucrose activity in the log). The maintainer chose "Sen API ile aç" (= you turn it on through the API), so the orchestrator, not the maintainer, turned the slideshow on through `IDesktopWallpaper::SetSlideshow` with the folder `C:\Windows\Web\Wallpaper\Windows` (`BackgroundType` 0x2, `GetStatus` 1; Deviation 5). After the maintainer had chosen Close Applications at 19:22:52 by mistake and the orchestrator had started Sucrose again, turning Windows Slideshow on and using tone-video logged WARN `os slideshow disable failed error=disabling the Windows slideshow failed: the desktop background is still a slideshow` at 19:25:02 and 19:25:09; `BackgroundType` stayed 0x2. The maintainer then restored their own picture in Windows Settings: `BackgroundType` 0x0, both monitors the snapshot's content (the same content through another path, so the path hash differs) |
| K1 | the two `powercfg /requests` outputs (below) | | PASS |

K1 outputs (maintainer, administrator terminal), Stay Awake on with tone-video playing: DISPLAY and SYSTEM each list `\Device\HarddiskVolume9\MyProject\Sucrose\Pro\Sucrose\target\release\sucrose.exe`, the other sections say None; log `setting changed setting=StayAwake(true)`, `module started name="keep awake"`, `keep awake held` 19:32:05. Stay Awake off: DISPLAY, SYSTEM, AWAYMODE, EXECUTION, PERFBOOST and ACTIVELOCKSCREEN all None; log `keep awake released` and `module off name="keep awake"` 19:32:57.

A10 (informational, marks no requirement): with Stay Awake off and a looping web-video scratch theme (VP9 and Opus WebM with sound) on DISPLAY1, `powercfg /requests` lists the release sucrose.exe on CEF under DISPLAY ("Video Wake Lock") and under EXECUTION ("Playing audio"), and `msedgewebview2.exe` (158.0.4370.45) on WebView2 under the same two. Both web engines keep the display awake themselves, so the legacy elevated `powercfg /requestsoverride` has a real cause; carrying it over is the maintainer's decision (a D-entry later). The maintainer's upstream threads: cefsharp/CefSharp discussions/4996, MicrosoftEdge/WebView2Feedback issues/4957 and discussions/4956.

Accident noted: at 18:44:05 the maintainer chose "Close Wallpaper" from the tray (`Close Wallpaper chosen from the tray monitors=2`); each slot then logs `the monitor is gone, closing its renderer`, which reads like a monitor removal (F4).

Not checked (no requirement depends on them): the 20 s exit bound during an unanswered UAC prompt; assumption A6 (a standard user); A7 (a quoted Userinit token with a blank); the wording of the two new Scheduler notes; the wording of the UacRefusedLeave toast (S5 saw the refused-leave case in the log; the step did not ask about the toast); the select tooltip glance; the caption-button placement in Arabic and Hebrew (limit 5 of docs/GPUI.md "Right-to-left (D-23)", not asked); the slider fill in the Arabic properties editor (limit 7, not asked); RP-3 (a slideshow ended by a Background Image apply with the box unticked). R1 was not asked. Machine state at the end (read by the orchestrator): Userinit equals the snapshot; no Sucrose Run value; no \Sucrose\Sucrose.Service task; the C# task identical (the orchestrator compared with a baseline taken by the same method; my snapshot file differs from a `schtasks /XML` capture through bash at byte 40, a capture-method difference); HideIcons unchanged; `BackgroundType` 0x0; the Windows picture is the maintainer's own (same content); the UserinitBackup key is present by design.

## Log findings (logs copied to target/round-a-logs; every check first confirmed the logs exist and are not empty: Service 77707 bytes, Portal 11810, Renderer-0 32470, Renderer-1 18029)

- **G1 passed with benign lines.** 0 `panicked` in any log. ERROR: 5 Portal lines `unable to get cursor position: Erişim engellendi. (0x80070005)` at 18:52-18:58: 5 lines during the 7 UAC prompts (none at the 18:57:50 removal or the 18:57:58 rewrite; the secure desktop; benign). WARN: 13 `libmpv: client removed during hook handling`; the two W2 warnings (`the service did not apply a setting reason=The Windows slideshow could not be turned off.`, `Windows Slideshow stays off: the slideshow could not be turned off`, `os slideshow disable failed ...`, two each); the S5 refusal warning.
- **G2 passed.** Portal `language applied` lines for de (18:29:09, 18:32:02), ar (18:29:45, 18:31:27, 18:32:15, 18:37:18, `direction=Rtl`), he (18:31:41, `Rtl`), tr and en, each with the right direction.
- **G3 passed.** The Service's `service language applied` line is within 3 ms of the Portal's for every switch (largest 2.66 ms, ar 18:37:18.231916 and .234575; for example de 18:29:09.683816 and .684011; ar 18:29:45.779767 and .779910). The tray lines for de (`tray menu updated locale="de"` 18:32:02.033884) and ar (`tray direction rtl=true` and `tray menu updated locale="ar"` 18:32:15.810) follow within 2 ms; the first de and ar switches (18:29) have no tray line because the tray module was off until 18:31:14 (the AppVisible setting above).
- **G4 passed.** `startup entry written mode=Scheduler` 18:43:52, `mode=Normal` 18:44:27, `the elevation prompt was refused, nothing changed mode=Priority` 18:52:22 and 18:52:45, `mode=Priority` written 18:57:14, entries removed 18:57:50, Priority written 18:57:58, the refused removal warning 18:58:12, entries removed 18:58:34: the S1, S2, S4, S3, S5 order; no elevation line outside S3..S5. The exit codes of the elevated verbs are not printed in the log, but each verb that ran exited 0, which follows from the code and the log: the elevated process's exit code goes to `elevate_result` (crates/sucrose-platform/src/os_windows/elevate.rs:71-72), which maps only 0 to success (crates/sucrose-platform/src/userinit.rs:336); every other outcome of `run_elevated` is an error, and apps/sucrose/src/startup.rs logs each error of an elevated write or removal as a WARN or as its own refused or not-kept line (`choose` 395-416 and 429-439, `remove_all` 330-337). The Service log has the INFO outcomes of the elevated steps at 18:57:14, 18:57:50, 18:57:58 and 18:58:34 and no other line of `sucrose::startup` around them than the refusals: the two of S4 at 18:52:22 and 18:52:45 and the WARN at 18:58:12, each a cancelled prompt where no elevated process ran. The effect was also read back in the registry: Userinit and UserinitBackup after S3, Userinit equal to the snapshot after S5.
- **G5 passed.** `desktop icons set visible=false` 19:00:36.677 then `visible=true` 19:00:37.543.
- **G6 FAILED.** `os wallpaper set monitor=0/1` and `os wallpaper restored monitors=2` appear (19:07:24 ... 19:17:18); the line `os slideshow checked active=true changed=true` never appears: the log has `os slideshow disable failed` at 19:25:02 and 19:25:09 instead (W2).
- **Correction (2026-12-05, debug session desk-09-slideshow-not-disabled).** G6 asked for the wrong slideshow line for the W2 order (the slideshow first, then the Windows Slideshow row turned on while a wallpaper plays, then a Use). The toggle turns an active slideshow off itself before the value is stored and logs only a failure, so the job that follows logs `os slideshow checked active=false changed=false`; `os slideshow checked active=true changed=true` comes only from a job whose slideshow rule finds an active slideshow while the row is already on, so the toggle path can never log it. The proof lines of the W2 order are `os slideshow disable checked ... off=true` (debug level: `SUCROSE_LOG` with `sucrose_platform=debug`), `setting changed setting=DisableSlideshowLive(true)` and no `os slideshow disable failed`. W2's read-only check (`BackgroundType` no longer 2 after the Use) had an error of the same kind: Windows Settings writes `BackgroundType`, not the shell, so it reads 2 after the shell has ended a slideshow until the Settings background page is opened; the shell's state is the proof (`GetStatus` without DSS_SLIDESHOW, `GetSlideshow` empty, no new slide in a watch). By the corrected lines W2 still failed in this run (the log has `os slideshow disable failed` at 19:25:02 and 19:25:09). The corrected lines were seen in the debug human-verify run on the release build of cdd456cb (target/desk09-probe/verify-logs2/Service.2026-12-05.log, 01:52:30Z). 05-18-PLAN.md is left unchanged as history.

## Unattended measurement (release, HEAD 3f71a439, scratch folders target/round-a-m/m1..m4; the proving lines are in target/round-a-logs/m1..m4)

| Run | Result |
|---|---|
| M1 Portal in English, library | working set median 112 MB (peak 112), private median 103 MB (peak 103); `language applied code="en"` |
| M2 Portal in Arabic, General page | working set median 102 MB (peak 103), private median 93 MB (peak 94); `language applied code="ar" direction=Rtl`, `tray direction rtl=true` |
| M3 service + 1 renderer, Stay Awake off | RAM 182 MB (peak 182), private 231 MB, CPU 0.28% (peak 0.8%), GPU 6.7%, GPU memory 50 MB dedicated / 56 MB shared; `module off name="keep awake"` |
| M4 the same, Stay Awake on | RAM 181 MB (peak 182), private 230 MB, CPU 0.28% (peak 0.8%), GPU 7.0%, GPU memory 50 / 55 MB; `module started name="keep awake"`, `keep awake held` |
| M5 Background Image on (taken in W1 by the orchestrator) | service + 2 renderers: RAM 313 MB (peak 315), private 444 MB, CPU 0.69% (peak 2.1%), GPU 9.7%, GPU memory 177 / 69 MB |

The rows and the reading paragraph "Round A foundation, reading the numbers." are in docs/MEASUREMENTS.md. Deviations of the run: each measurement used its own scratch folder (target/round-a-m/m1..m4) instead of target/round-a, so the maintainer's run logs stayed unmixed; M5 has two renderers and its service had been up about 40 minutes with the Portal attached, so its 53 MB working set against 21 MB in M3 and M4 is not attributed and not compared as a cost (flagged for /gsd-verify-work).

## Requirement parts per proof, with each cell's outcome

| Requirement: part | Proofs and outcome |
|---|---|
| UI-06: 25 languages converted by xtask | U1 passed |
| UI-06: Rust-only strings in 24 languages with review marks | U1 passed; TR1 passed (Turkish accepted, marks cleared) |
| UI-06: live switch in every window and the tray | U1 passed; L1 passed (de, ar, he, en, tr switched live); G2 passed; G3 passed |
| UI-06: RTL on every surface, the editor included | U1 passed; U5 passed (mirroring); L2 passed; R1 NOT CHECKED (waits for limit 1) |
| UI-06: mixed-direction text and caret | R1 not checked; R2 passed (recorded in docs/GPUI.md and FEATURES) |
| UI-06: native tray menu in RTL | T2 recorded (menu right-aligned and translated; tray title seen left to right) |
| UI-06: zh-TW and zh-HK get Simplified Chinese | U1 passed |
| SEC-01: one client, TLS validated | U2 passed |
| SEC-01: bad certificates refused, Soferity read works | U2 passed (`UnknownIssuer`, `NotValidForName`, `Expired`; the live read ok) |
| SEC-01: SSL2 and SSL3 disabled | U2 passed (no native-tls or openssl; rustls has TLS 1.2 and 1.3 only) |
| SEC-01: the product's download uses it | U2 passed |
| TRAY-04: Scheduler task written and removed, C# task untouched | U3 passed; S1 passed; S2 passed; G4 passed |
| TRAY-04: Priority through UAC with backup, read-back, exact removal | U3 passed; S4 passed; S3 passed; S5 passed; G4 passed |
| DESK-08: hide and show the icons, live state | U4 passed; D1 passed; G5 passed |
| DESK-09: Windows picture from the thumbnail per monitor, WebP, restore | U4 passed; W1 passed; G6 failed (slideshow line) |
| DESK-09: Windows slideshow off | U4 passed (unit tests); W2 FAILED; G6 failed |
| DESK-11: awake while a wallpaper runs, no UAC | U4 passed; K1 passed; G4 passed |
| UI-04 (partial) | U1 passed; seen in L1, S, D (recorded, not marked) |
| TRAY-02 (partial) | U1 passed; T1 (the tray items, Customize on the second screen, Reload All, Settings, Report Issue worked; the Customize parity gap F3) recorded, not marked |

## Outcome by the Complete rule

- **SEC-01, TRAY-04, DESK-08, DESK-11: case 1** (the run finished and every cell passed). Listed in `requirements-completed`. TRAY-04 cites the whole G4 cell, its exit-code part included: the exit codes are not printed, and the code and the log show that each elevated verb that ran exited 0 (see G4). DESK-11's G4 cell is only the absence of an elevated verb outside the S-steps, which holds. DESK-11 stays Complete although the FEATURES Stay awake row is 🟨: its open part, the legacy `powercfg /requestsoverride` that A10 gave a real cause, is a separate legacy behaviour (see Decisions Made).
- **DESK-09: case 2.** W2 failed and G6's slideshow line is absent. Left out; the failure is recorded verbatim above for /gsd-debug.
- **UI-06: case 2.** R1 was not checked and the right-to-left glyph order (limit 1) is open. Left out; flagged for /gsd-verify-work.
- **UI-04, TRAY-02, DESK-10:** never listed in Round A.

## Findings for /gsd-debug

- **F1 (DESK-09, W2).** The Windows slideshow was not turned off: `BackgroundType` stayed 0x2 after `disable_slideshow`, and the service refused the Windows Slideshow row with the save-failed toast. The cause is not established. Whether any monitor's picture was read and set again is not logged: `disable_slideshow` skips a monitor whose current picture reads empty and then fails with the same error, and a failed `SetWallpaper` would have logged its own context, which does not appear. The slideshow under test was made by the orchestrator through `IDesktopWallpaper::SetSlideshow` (Deviation 5), and `GetStatus` gave DSS_ENABLED only, not DSS_SLIDESHOW. The legacy `DisableSlideshow` (Skylark.Wing `BackgroundImage`) uses the same per-monitor `GetWallpaper`/`SetWallpaper` loop and the same `BackgroundType` re-check. Next step: log each monitor's picture read and `SetWallpaper` call at debug level, then reproduce with a slideshow set in Windows Settings (or through the API when Settings keeps reverting it) before the mechanism is changed. Also seen: after the restore `HKCU\Control Panel\Desktop\WallPaper` named `Themes\TranscodedWallpaper` instead of the original file. (History: the cause was established and fixed in `cdd456cb` (`BackgroundType` is written by Windows Settings, not by the shell), so the next step above was not needed; DESK-09 Complete after the 2026-12-05 addendum below.)
- **F2 (CI).** Windows CI is red at 39c1aa24 (run 47389014646; the 05-15 run 47364557523 was green): x86_64 and aarch64 fail `use_plays_a_web_theme` (portal.rs:777) and `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` (portal.rs:908), where WebView2 started where CEF was expected; i686 fails `data_hub::tests::the_system_sampler_reads_bios_and_motherboard_once_and_keeps_them_until_released` (data_hub.rs:1549). The Rust diff between the two commits touches no engine choice, and local CI is green. Not investigated here. (History: resolved on 2026-12-05 by the debug session windows-ci-red-05-18-f2: the two portal failures came from the CI caches, where rust-cache strips the CEF runtime files that cef-dll-sys's build script copied and a run restoring both the Rust and the CEF dist cache did not copy them again; fixed in `ecd0a6fc` (xtask places the CEF runtime on every run) with `a4f10bd3` and `149e7bd1`, proven by run 47478931003 attempt 2 with both caches restored. The i686 data_hub failure's cause is not proven; its test now names the failing group and the WMI error.)
- **F3 (TRAY-02 parity).** With the Portal main window closed, tray Customize opens the Portal main window together with the properties editor; the legacy tray opened only the property window.
- **F4 (log wording).** Tray Close Wallpaper makes each slot log `the monitor is gone, closing its renderer`, which reads like a monitor removal.
- **F5 (UI-06).** Right-to-left glyph order, limit 1 of docs/GPUI.md "Right-to-left (D-23)": Arabic and Hebrew words are drawn back to front in the mirrored layout; R1 waits for it. The tray tooltip title read left to right.

## Findings for /gsd-verify-work

- The not-checked items above; the M5 service size against M3 and M4 on a fresh service; the 20 s exit bound during an unanswered UAC prompt.
- Plan defects for later checkpoints: U7 must set `General.AppVisible=true` (the migrated scratch settings carry false, so the tray module stays off), U4 must run `stay_awake_holds_while_a_wallpaper_plays` with `--ignored` (Deviation 7), and the `video-clip` fixture's 16-byte `clip.mp4` cannot play (see Deviations).
- The service copies the maintainer's real legacy Properties into a scratch data folder at start (36 files seen in target/round-a/Properties). It is the existing import; nothing from it is in any committed file.

## Task Commits

1. **Task 1 (proofs) and Task 2 (gate):** no commit; they write only under target/.
2. **Task 3, Turkish review cleared:** `376a6e1b` (chore): 216 Portal and 34 service marks of tr removed.
3. **Task 3, docs:** `1673c94c` (docs): MEASUREMENTS rows and reading paragraph, FEATURES statuses and results, GPUI results.

**Plan metadata:** the commit of this SUMMARY with STATE, ROADMAP and REQUIREMENTS (docs).

## Files Created/Modified

- `docs/MEASUREMENTS.md` - three Round A rows and the reading paragraph.
- `docs/FEATURES.md` - Hide desktop icons and Startup rows ✅ with the real-machine results; the Stay awake row with the K1 and A10 results (✅ in 1673c94c, 🟨 since the post-execution review, RP-1: the `powercfg /requestsoverride` decision is open); the OS wallpaper row 🟨 with the W1 pass and the W2 failure; the languages and tray rows 🟨 with the 05-18 results.
- `docs/GPUI.md` - the real-machine caret, tray menu and font results.
- `apps/sucrose-portal/translation-review.yml`, `apps/sucrose/translation-review.yml` - the tr marks removed.

## Decisions Made

None beyond the marks above; the maintainer's decision to carry over the elevated `powercfg /requestsoverride` is open (A10) and is routed to `.planning/STATE.md` Pending Todos. DESK-11 (keep the computer awake while a wallpaper runs, without UAC) stays Complete: the override is a separate legacy behaviour for Stay Awake off, so the FEATURES Stay awake row is 🟨 with the override named as its open part.

## Deviations from Plan

**1. [Rule 3 - Blocking] The video-clip fixture cannot play.** Found during U7: `clip.mp4` is 16 placeholder bytes, so its renderer exited at every start (`unrecognized file format`). In scratch only, it was replaced with a 6 s silent H.264 clip made with ffmpeg from the thumbnail, and the WebP thumbnail the plan asks for was made as written. Not committed.

**2. [Rule 3 - Blocking] The scratch folders of the captures and of the measurements.** The U5 captures used per-language data folders copied from target/round-a (deleted afterwards, because the service copies real legacy Properties into them, and they hold old file times that the Task 1 verify rejects); M1..M4 used target/round-a-m/m1..m4. The plan names target/round-a. The Log folders went with the per-language folders, so the `language applied` line of each U5 run was not kept, although Truth 1 asks for each run's proving line: the language each capture ran in rests on the captures alone. Next time each run's Log is copied to `target/round-a-proofs/U5-<lang>.log` before its folder is deleted.

**3. Plan defect, not fixed.** U7 did not set `General.AppVisible=true` (see F-list above); the orchestrator handled it during the run.

**4. U4 case 2 retried.** The first `stay_awake_holds_while_a_wallpaper_plays` failed on a foreign display-awake request; it passed on the rerun and both logs are kept.

**5. Consented agent write outside target/ (W2).** The plan's W2 step has the maintainer turn the slideshow on in Windows Settings, and its first prohibition says that nothing outside target/ is written by the agent. Windows Settings would not keep the Slideshow choice, so with the maintainer's reply "Sen API ile aç" (= you turn it on through the API) the orchestrator turned the real Windows slideshow on through `IDesktopWallpaper::SetSlideshow` (`C:\Windows\Web\Wallpaper\Windows`). The maintainer had consented to W2 at the gate ("İkisi de olur") and asked for this write at the step. The slideshow ended when the maintainer restored their own picture in Windows Settings (`BackgroundType` 0x0, the same content as the snapshot through another path).

**6. The maintainer's run took about 67 minutes against Truth 2's "at most about 30".** T0 was 18:28:18.542Z and the parts ended at 19:35:36.772Z. The causes, each recorded in its step row: the tray icon was off because the scratch settings carried the migrated `General.AppVisible=false` (the U7 plan defect, Deviation 3), so the tray part was asked again (L tray re-ask); the first W1 attempt was void because the maintainer had chosen Close Wallpaper from the tray at 18:44:05; Windows Settings would not keep the Slideshow choice, which led to the API turn-on of Deviation 5; the maintainer chose Close Applications by mistake at 19:22:52 and the orchestrator started Sucrose again at 19:24:35; and A10, which marks no requirement, was added at the gate with the maintainer's "ekle" (= add it). Input for the time budget of the next round checkpoint: U7 sets every key the run needs, and an informational extra is counted against the 30 minutes before it is added at the gate.

**7. Plan defect: U4's command cannot run its ignored test.** The plan's U4 command (`cargo test -p sucrose --test foundation -- stay_awake_holds_while_a_wallpaper_plays desktop_icons_state_is_reported_without_a_change --test-threads=1 --nocapture`) has no `--ignored`, and `stay_awake_holds_while_a_wallpaper_plays` is `#[ignore]`, so as written it runs `desktop_icons_state_is_reported_without_a_change` only and its log would still hold the ` [1-9] passed` line the proof rule asks for (05-11-SUMMARY, deviation 6 and Next Phase Readiness, had flagged it). U4 ran as two commands: `desktop_icons_state_is_reported_without_a_change` without `--ignored` (U4-1.log: 1 passed, 7 filtered out) and `stay_awake_holds_while_a_wallpaper_plays` with `--ignored` (U4-2.log: 1 passed, 0 ignored, 7 filtered out; the failed first attempt is U4-2-attempt1-failed.log). Later checkpoint plans give U4's Stay Awake test `--ignored`.

**Total deviations:** 7 (2 blocking scratch repairs, 2 plan defects, 1 retried proof, 1 consented agent write outside target/, 1 run-time overrun). **Impact:** none on the code; the run's evidence is complete except the items listed as not checked and the U5 proving lines (Deviation 2).

## Issues Encountered

The Windows slideshow could not be turned off (W2), a foreign program held the display awake during U4 for a few minutes, Windows Settings reverted the slideshow choice by itself, and the Windows CI is red (F2).

## Known Stubs

None. No code was written in this plan.

## Threat Flags

No new threat surface. Real machine writes were limited to the consented S3..S5 (Userinit through the maintainer's own UAC prompts, restored byte for byte), W1 (the pictures, set and restored by Sucrose), W2 (the slideshow, turned on by the orchestrator through `IDesktopWallpaper::SetSlideshow` at the maintainer's "Sen API ile aç": the one agent write outside target/, Deviation 5; ended by the maintainer's own picture) and D1 (icons restored); the C# task and Run value were compared and untouched. The `UserinitBackup` key stays by design. What was not run (macOS builds; the Windows sign-in start of the entries) is named in the not-checked lists.

## User Setup Required

None.

## Next Phase Readiness

Round A's remaining plans are 05-19 and 05-20 (the DESK-10 spike). DESK-09 needs the W2 fix and a re-check; UI-06 needs the glyph-order decision and R1. (Addendum 2026-12-05: DESK-09 got the W2 fix and its re-check, and is Complete; this line is history.)

## Post-execution review

Twelve confirmed findings (duplicates in brackets) were fixed in docs only, one commit each; no code changed, no app or test ran, and the run record of the maintainer's parts stayed the source of every reply quoted here.

- **MH-1 [CO-4]: TRAY-04 is marked case 1 although the SUMMARY says part of its G4 cell was not read** (`920079c4`). G4, the key decision, the outcome and the Startup row of docs/FEATURES.md now say that the exit codes are not printed but each elevated verb that ran exited 0, because `elevate_result` maps only 0 to success and every other outcome logs a warning or its own refused line, of which the log has only the refusals; TRAY-04 stays case 1 and DESK-11's G4 cell is named as only the absence of an elevated verb outside the S-steps.
- **MH-2 [CO-3, RP-6]: The agent's write to the real Windows slideshow in W2 is left out of the SUMMARY** (`067cec54`). The W2 row quotes "Sen API ile aç" (= you turn it on through the API), Deviation 5 records the orchestrator's `IDesktopWallpaper::SetSlideshow` write (`C:\Windows\Web\Wallpaper\Windows`) after Windows Settings would not keep Slideshow and the maintainer's restore of their own picture (same content, another path), and Threat Flags names that agent write.
- **MH-6: The maintainer's run took 67 minutes against the planned 'at most about 30'** (`e5b43ad3`). Deviation 6 records the overrun with T0 and the end time, its causes and the lesson for the next round checkpoint's time budget.
- **MH-7: U5 proving log lines were not kept, and the change to the plan's U4 command is not recorded** (`7d572a8c`). Deviation 2 says that the U5 `language applied` lines went with the per-language folders, and Deviation 7 records U4's two commands (U4-1.log, U4-2.log with `--ignored`) and the missing `--ignored` as a plan defect for later checkpoints.
- **CO-7: SUMMARY log claims do not match the copied logs** (`29b82925`). G1 counts 5 Portal ERROR lines during 7 UAC prompts, and G3 and docs/FEATURES.md give the language-line gap as within 3 ms (largest 2.66 ms).
- **CO-2: FEATURES states an unproven root cause for the W2 failure** (`dc2a2fcc`). F1 and the OS wallpaper row of docs/FEATURES.md state what was observed, that the slideshow was made through `SetSlideshow` and that the legacy `DisableSlideshow` uses the same per-monitor loop, and route a debug log of the per-monitor steps to /gsd-debug.
- **RP-1: Stay awake row marked ✅ although A10 proved a legacy parity gap that is undecided and tracked nowhere** (`c5bd3daa`). The Stay awake row is 🟨 with the `powercfg /requestsoverride` decision named as its open part, .planning/STATE.md has a Pending Todo for it and its 05-11 decision line notes the A10 result, COVERAGE.md says the measurement was taken, and this SUMMARY says why DESK-11 stays Complete.
- **RP-3: Startup row set to ✅ but still says its prompt behaviour is 'unverified until the 05-18 checkpoint'** (`3422f6b9`). The Startup row records the S4 result ("Önde açıldı", the prompt opened in front), says that neither the Scheduler notes' nor the UacRefusedLeave toast's wording was confirmed in 05-18, and both not-checked lists name the toast wording.
- **MH-4 [RP-4, CO-6]: The docs claim R2 pasted text was not lost or changed** (`9072b846`). docs/GPUI.md and docs/FEATURES.md now say that the maintainer answered "R tamam" and named no lost text, and that whether the pasted text stayed unchanged cannot be judged while limit 1 draws it backwards.
- **MH-5 [RP-2]: 05-18 says Arabic and Hebrew mirror 'as the UI-SPEC says' and leaves the checks earlier plans handed to it open** (`19880deb`). The mirroring sentence names the caption buttons at the top left as the exception (limit 5), limits 5 and 7 say they were not asked in 05-18, and the not-checked lists name both.
- **CO-5 [RP-5]: MEASUREMENTS: M5 per-renderer comparison attributed to the wrong cause** (`e8f067b3`). The M5 row and the reading paragraph say that the 135 MB renderer plays the same tone-video as M3, that both M5 renderers were sampled about 14 s after their start with no warm-up, so no per-renderer comparison is drawn, and the M1 difference is no longer charged to the languages.
- **MH-3 [CO-1, RP-7]: STATE.md still says CI is green, and none of the 05-18 findings are routed into STATE** (`32b8ae1d`). STATE's CI sentences say that Windows CI is red at 39c1aa24 (run 47389014646) with the failing tests, and a Phase 5 Blockers entry routes F1, F3, F4, the W1 registry side effect, the plan defects and the A10 decision.

Statements of this summary corrected in place: the G4 key decision, G1, G3, G4, the U4 and U5 rows, the W2 row, F1, the outcome of TRAY-04 and DESK-11, the verify-work list, the not-checked list, the U5 mirroring sentence, the FEATURES line of Files Created/Modified, Decisions Made, Deviations 2 and 5 to 7 with the total, and Threat Flags. Other files touched: docs/FEATURES.md, docs/GPUI.md, docs/MEASUREMENTS.md, the phase's COVERAGE.md and .planning/STATE.md.

## Addendum 2026-12-05 — DESK-09 re-check after the slideshow fix: PASS

The Windows slideshow of DESK-09 failed in 05-18 (W2, G6). The debug session desk-09-slideshow-not-disabled fixed it in `cdd456cb`; the quick task 261205-743 then ran two of the checks the toggle's run had left open on the real desktop: the Background Image apply with Disable Windows slideshow ticked, and (after the maintainer chose a real run over an accepted reasoning) a job that finds an active slideshow while the Windows Slideshow row is on. The other open checks stay not run (below). W2 counts as passed by its corrected check, which the maintainer accepted (decision below), not by the plan's `BackgroundType` check. No code changed in this addendum. Times are UTC (local is UTC+3).

### The fix

Root cause: `BackgroundType` is written by Windows Settings, not by the shell, so the old check kept reading a slideshow that the per-monitor set had already ended, refused the toggle and set the pictures again at every later check. Since `cdd456cb` the slideshow state is the shell's (`IDesktopWallpaper::GetStatus` with DSS_SLIDESHOW, or `GetSlideshow` images) and `BackgroundType` only rules a slideshow out. Sucrose never writes `BackgroundType`.

### The toggle's human-verify run (debug session, release build of `cdd456cb`)

One monitor (DISPLAY9 off), a slideshow made in Windows Settings with Settings closed afterwards, tone-video playing, Background Image off. Log (target/desk09-probe/verify-logs2/Service.2026-12-05.log, 01:52:30Z): `01:52:30.376530Z DEBUG sucrose_platform::os_windows::os_wallpaper: os slideshow disable checked background_type=Some(2) status=Some(1) images=Some(0) changed=true off=true waited_ms=300`, then `01:52:30.394888Z  INFO sucrose::service: setting changed setting=DisableSlideshowLive(true)`, then `01:52:30.406574Z  INFO sucrose::os_wallpaper: os slideshow checked active=false changed=false`; no `os slideshow disable failed` line. These are the corrected proof lines of G6 (see the correction note above).

### This run (quick 261205-743, run by the orchestrator with the maintainer)

Build: `target/release/sucrose.exe` and `sucrose-portal.exe` (2026-12-05 04:48 and 04:49 +03, after `cdd456cb` at 04:46:57 +03); `git diff --stat cdd456cb..HEAD -- crates apps xtask Cargo.toml Cargo.lock` prints nothing, so the build is code-identical to HEAD. Scratch data: `target/desk09-verify` (SUCROSE_DATA_DIR, so the real settings and library were not touched), settings for the run: Background Image on, Disable Windows slideshow ticked, Windows Slideshow row off (so only the apply path acts), the scratch service started with tone-video on DISPLAY1. Artifacts: `target/desk09-apply/`.

Steps (UTC, 2026-12-05): O0 02:34:12 (byte copies of the settings, the thumbnail's content hash); M1 answered about 02:57:4x; O1 setup read 02:57:42.777; O2 settings changed and Portal and service started, T0 02:57:57.686; the apply lines 02:57:57.934 to 02:57:58.391; O4 read after 02:58:09.579, pictures after right then; watch 02:58:13 to 02:59:23.043 (70 s); O5 forced stop at about 02:59:31; M2 answered about 03:00:41; O6 final reads 03:00:43.380.

The maintainer's replies (verbatim, with translations):

- M1: "tamam" — translation: "done as described" (DISPLAY9 off, Slideshow chosen in Windows Settings with the folder C:\Windows\Web\Wallpaper\Windows and a change every 1 minute, Settings closed). Asked as a choice question with the Turkish step text in the preview; the label "tamam" was chosen.
- M-wait: "tamam" — translation: "I will wait 70 seconds without touching anything". Asked as a choice question while the watch ran.
- M2 (a): "bildirim yok" — translation: "no notification".
- M2 (b) and (c): "Resim" — translation: "Picture": the Personalize your background box showed Picture when Settings was opened; the maintainer then turned DISPLAY9 on, chose their own picture and closed Settings. Asked as two choice questions.

Checks (C0 to C7 re-run on the files by the executor of this task; C8 rests on the maintainer's answers; the live reads of the orchestrator agree with every file read):

- **C0 passed (valid run).** read-setup.txt: `02:57:42.777Z [read] BackgroundType=2 GetStatus=0x00000000/3 GetSlideshow=0x00000000 items=1 options=0 tick=60000 WallPaper=themes-transcoded,EDACFE445718 slideshow.ini=743B@02:57:32 | m0:hr=0x00000000,windows-web,A79F9FBCCE6A`: a slideshow was active (kind 2, DSS_SLIDESHOW set, one item) and one monitor was listed.
- **C1 passed.** Service log: `wallpaper placed monitor=\\.\DISPLAY1 ... theme="tone-video" rect=[0, 0, 1920, 1080]` at 02:57:57.934816Z.
- **C2 passed (exactly one).** `2026-12-05T02:57:57.993956Z DEBUG sucrose_platform::os_windows::os_wallpaper: os slideshow disable started background_type=Some(2) status=Some(3) images=Some(1)`.
- **C3 passed.** `02:57:57.996427Z DEBUG ... os slideshow monitor set again monitor=0`, then `02:57:58.382307Z DEBUG ... os slideshow disable checked background_type=Some(2) status=Some(1) images=Some(0) changed=true off=true waited_ms=300`, then `02:57:58.391626Z  INFO sucrose::os_wallpaper: os wallpaper set monitor=0` (later by line number: 40, 42, 43). waited_ms=300.
- **C4 passed.** None of `os slideshow disable failed`, `os wallpaper failed`, `os wallpaper skipped`, `os wallpaper rolled back` and `os slideshow checked` in the Service log (the Windows Slideshow row was off, so its rule did not run); no `panicked` and no `ERROR` line in the Portal, Renderer-0 and Service logs.
- **C5 passed.** read-after.txt: `02:58:09.579Z [read] BackgroundType=2 GetStatus=0x00000000/1 GetSlideshow=0x00000001 items=0 options=0 tick=60000 WallPaper=themes-transcoded,EDACFE445718 slideshow.ini=0B@02:57:58 | m0:hr=0x00000000,other,5823CC933D8B` (DSS_SLIDESHOW cleared, no item, slideshow.ini emptied). pictures-after.txt: monitor[0] content_hash=F7F703E061F5, equal to the thumbnail's hash in thumbnail.sha (monitor[1] is the detached DISPLAY9, still listed by the shell, with its old picture).
- **C6 passed.** watch.txt (70 s) ends with `02:59:23.043Z [watch end ticks=0] BackgroundType=2 GetStatus=0x00000000/1 GetSlideshow=0x00000001 items=0 ...` and has no tick line: no new slide came.
- **C7 passed.** Sucrose.json.after: Engine BackgroundImage true (a failed apply would have turned it off), DisableSlideshow true, DisableSlideshowLive false.
- **C8 passed.** M2 (a) "bildirim yok" (no notification) and M2 (b) "Resim" (Settings showed Picture).
- **I1 (informational).** The kind of Engine.BackgroundImagePath in Sucrose.json.after is windows-web, the slide that was on screen at the apply, under C:\Windows\Web\Wallpaper (the user's picture saved before the first write); BackgroundType read 2 in read-after.txt while Settings was closed, as expected (Settings writes it).
- **R1 to R3 (restore, not DESK-09 cells) passed.** R1: pictures-final.txt has content_hash=357559D77BC6 on both monitors, and read-final.txt (`03:00:43.380Z [read] BackgroundType=0 ... WallPaper=other,3DE3795DCB28 ...`) shows Settings wrote 0 after the maintainer's pick. R2: tasklist lists no sucrose.exe and no sucrose-portal.exe. R3: target/desk09-verify/Setting/Sucrose.json equals Sucrose.json.before (cmp), and Sucrose.json.bak equals Sucrose.json.bak.before.

Deviations of the run from the Task 2 text (decided by the orchestrator after an independent check of the plan against the code; none changed what was measured): C6 was read as "the last line of watch.txt contains [watch end ticks=0] and no tick m line" (the probe writes ticks= inside the bracket label); O0 also copied Setting/Sucrose.json.bak and O5 compared it again; the desktop fit (HKCU Control Panel Desktop WallpaperStyle 10 and TileWallpaper 0) was read before and after and did not change (fit-before.txt, fit-after.txt); the orchestrator confirmed within 5 s of the start that the scratch Log folder received the Service and Portal logs; pictures-before.txt (both monitors 357559D77BC6, DISPLAY9 on) was taken before M1; M-wait and M2 were asked as choice questions. The C5 fallback (the path hash of experiment.ps1) was not needed, because read-pictures.ps1 worked with DISPLAY9 off.

### Live-row check (quick 261205-743, third run, run by the orchestrator with the maintainer)

Decision: the check above did not cover the Windows Slideshow row with a slideshow already active at the job, the path that logs `os slideshow checked active=true changed=true`. An independent verification of this addendum found that G6 could only be counted as passed by redefining it, and offered two ways: run the path on the real desktop, or accept the reasoning that the rule makes the same calls as the toggle. The maintainer was asked and chose "3 dk satır kontrolü" (= the 3-minute Windows Slideshow row check), over accepting the reasoning and over leaving DESK-09 open. So the live-row path needed a real run, and it was run after commit `6b210577`; G6's redefinition is no longer needed.

Setup (artifacts in target/desk09-live/): release build of `cdd456cb` (code-identical to HEAD), `SUCROSE_LOG=info,sucrose_platform=debug`, scratch settings Engine.BackgroundImage false, Engine.DisableSlideshow false, Engine.DisableSlideshowLive true (the Windows Slideshow row already on, no wallpaper applied before the service started), one monitor (DISPLAY9 off), a slideshow made in Windows Settings (C:\Windows\Web\Wallpaper\Windows, every 1 minute), Settings closed. M1: "tamam" (= done as described). SystemSettings.exe was not running.

- **C0 (valid run).** read-setup.txt: `03:13:01.851Z [read] BackgroundType=2 GetStatus=0x00000000/3 GetSlideshow=0x00000000 items=1 options=0 tick=60000 WallPaper=themes-transcoded,EDACFE445718 slideshow.ini=743B@03:12:54 | m0:hr=0x00000000,windows-web,C55311608ADE`: a slideshow was active (DSS_SLIDESHOW set, one item), one monitor listed.
- **T0** 2026-12-05T03:13:09.852Z (Portal started with focus; the scratch Service and Portal logs appeared within 5 s).
- **The service log** (target/desk09-live/logs/Service.2026-12-05.log, line numbers kept):
  - `14:2026-12-05T03:13:10.128190Z  INFO sucrose::service: wallpaper placed monitor=\\.\DISPLAY1 stable_id=\\?\DISPLAY#BOE0823#4&31aeec77&0&UID8388688#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7} theme="tone-video" rect=[0, 0, 1920, 1080]`
  - `37:2026-12-05T03:13:10.181925Z DEBUG sucrose_platform::os_windows::os_wallpaper: os slideshow disable started background_type=Some(2) status=Some(3) images=Some(1)`
  - `39:2026-12-05T03:13:10.184923Z DEBUG sucrose_platform::os_windows::os_wallpaper: os slideshow monitor set again monitor=0`
  - `41:2026-12-05T03:13:10.586184Z DEBUG sucrose_platform::os_windows::os_wallpaper: os slideshow disable checked background_type=Some(2) status=Some(1) images=Some(0) changed=true off=true waited_ms=300`
  - `42:2026-12-05T03:13:10.590650Z  INFO sucrose::os_wallpaper: os slideshow checked active=true changed=true`
- **No failure.** No `os wallpaper set` (Background Image off), no `os slideshow disable failed`, no WARN of the OS picture or slideshow, no `panicked` and no ` ERROR ` line in the Service, Portal and Renderer-0 logs; the only WARN of the run is the known `libmpv: client removed during hook handling prefix=cplayer` in the Renderer-0 log (03:13:10.194226Z).
- **After.** read-after.txt: `03:13:16.676Z [read] BackgroundType=2 GetStatus=0x00000000/1 GetSlideshow=0x00000001 items=0 options=0 tick=60000 WallPaper=themes-transcoded,EDACFE445718 slideshow.ini=0B@03:13:10 | m0:hr=0x00000000,windows-web,C55311608ADE` (DSS_SLIDESHOW cleared, no item, `slideshow.ini` emptied). watch.txt (70 s) ends with `03:14:28.744Z [watch end ticks=0] BackgroundType=2 GetStatus=0x00000000/1 GetSlideshow=0x00000001 items=0 ...` and has no `tick m` line: no new slide came.
- **Maintainer.** M-wait "tamam"; M2 "bildirim yok" (= no notification) and "Resim" (= Settings showed Picture; own picture chosen, DISPLAY9 on).
- **Restore.** pictures-final.txt: content_hash=357559D77BC6 on both monitors; read-final.txt `03:15:27.423Z [read] BackgroundType=0 GetStatus=0x00000000/1 GetSlideshow=0x00000001 items=0 options=0 tick=60000 WallPaper=other,3DE3795DCB28 slideshow.ini=0B@03:15:17 | m0:hr=0x00000000,other,3DE3795DCB28 m1:hr=0x00000000,other,3DE3795DCB28`; WallpaperStyle 10 unchanged; no Rust Sucrose process; Sucrose.json and Sucrose.json.bak equal their byte copies.

Verdict: PASS. The rule ran in the job that follows the placement (`wallpaper placed` at 03:13:10.128190Z, the slideshow found active and ended at 03:13:10.586Z, the line at 03:13:10.590650Z), which is the line 05-18-PLAN's G6 asked for, observed after the fix. Re-read on the files by the executor of this continuation: the log lines 14, 37, 39, 41 and 42 and the absence of failure lines, read-setup.txt, read-after.txt, the end of watch.txt and its missing tick line, pictures-final.txt, read-final.txt, the settings keys in Sucrose.json.after, the equality of Sucrose.json.before with .after and of Sucrose.json.bak.before with .after. Resting on the orchestrator's live reads and the maintainer's answers: the step times, M1, M-wait and M2, that SystemSettings.exe was not running, that no Rust Sucrose process ran at the end, and that WallpaperStyle was unchanged.

### Cells changed by this addendum

| Cell | Before | After |
|---|---|---|
| DESK-09: Windows slideshow off, W2, the Windows Slideshow toggle part | FAILED in 05-18 (`os slideshow disable failed` twice) | pass: the debug human-verify run on the release build of `cdd456cb`, `os slideshow disable checked ... off=true waited_ms=300` then `setting changed setting=DisableSlideshowLive(true)`, no failure line (target/desk09-probe/verify-logs2/Service.2026-12-05.log, 01:52:30Z); W2's read-only check as planned (`BackgroundType` no longer 2) did not pass after the fix, and W2 counts by its corrected check, accepted by the maintainer on 2026-12-05 (below) |
| DESK-09: Windows slideshow off, W2, the Background Image apply with Disable Windows slideshow ticked | not run | pass: quick 261205-743 C0 to C8 (target/desk09-apply/logs/Service.2026-12-05.log, lines 38 to 43); same note on W2's read-only check as in the row above |
| DESK-09: G6, the slideshow log line | FAILED (the line asked for could not appear on the toggle path) | pass by its original definition: `os slideshow checked active=true changed=true` observed after the fix in the live-row run (target/desk09-live/logs/Service.2026-12-05.log, line 42), with `os wallpaper set` and `os wallpaper restored` from 05-18 W1. The corrected lines of the toggle path (above) stay as the explanation of why that path logs other lines |
| DESK-09: U4 | passed | unit tests: the debug session's run after the fix, at `cdd456cb` (target/desk09-probe/test4.log, 3117 passed, 0 failed; test-platform4.log, 10 `os_wallpaper` tests passed, 2 ignored); the 05-18 run of U4 tested the code from before the fix, and the ignored read-only probe was not re-run after the fix |
| DESK-09: W1 | passed | unchanged (05-18, before the fix) |
| DESK-09: Windows slideshow off, the Windows Slideshow row with a slideshow already active at the job (live-row run) | not run | pass: the live-row run above (lines 14 to 42 of target/desk09-live/logs/Service.2026-12-05.log) |

### Not run on the real desktop

- Two monitors with a slideshow made in Windows Settings: a limit of this machine, not a pass. Settings reverts Slideshow to Picture while the virtual DISPLAY9 is attached, so the checks ran with DISPLAY9 off.
- The platform's per-monitor slideshow loop over two attached monitors (`for (monitor, path) in monitor_paths(...)` in crates/sucrose-platform/src/os_windows/os_wallpaper.rs): the loop of `cdd456cb` has not run over two attached monitors on the real desktop, and no fake runs it. The pre-fix loop ran in 05-18 W2 with both monitors attached (renderers on `\\.\DISPLAY1` and `\\.\DISPLAY9` since 19:24:21) at 19:25:02 and 19:25:09, with an API-made slideshow, but its per-monitor steps were not logged and it failed at the `BackgroundType` check. 05-18 W1 covered only the per-monitor thumbnail sets on DISPLAY1 and DISPLAY9 (`disable_slideshow` never ran in W1: the log has `DisableSlideshow(false)` at 19:05:40 and no slideshow line until the W2 failures at 19:25:02), and the unit test `the_previous_picture_is_saved_before_the_slideshow_is_turned_off_and_before_the_first_picture_is_set` in apps/sucrose/src/os_wallpaper.rs records `disable_slideshow` as one call of the fake and checks only the order: save, slideshow off, then each set.
- A slideshow made through `IDesktopWallpaper::SetSlideshow`, the state of 05-18.
- RP-3: a slideshow ended by a Background Image apply with the box unticked.

Multi-monitor determination: the text of DESK-09 (REQUIREMENTS.md: "User can set the OS wallpaper from a theme thumbnail and disable the OS slideshow"), the Phase 5 success criterion 3 in ROADMAP.md ("set the OS wallpaper from the theme thumbnail") and 05-CONTEXT ("per monitor where the OS allows, OS slideshow off") name no monitor count and no way the slideshow was made, and none of the items above is a cell of the 05-18 plan for DESK-09 (U4, W1, W2, G6). They are therefore not required for Complete; they stay recorded in docs/FEATURES.md. The live-row path, which is a cell's path (G6), was run (above) and is not in this list.

**Maintainer decision on W2's corrected check (2026-12-05).** 05-18-PLAN.md line 251 defines W2's read-only check as "BackgroundType is no longer 2 after the Use". That check never passed after the fix: `BackgroundType` read 2 after the slideshow had ended in every run (target/desk09-apply/read-after.txt `02:58:09.579Z [read] BackgroundType=2 ...`, target/desk09-live/read-after.txt `03:13:16.676Z [read] BackgroundType=2 ...`, and `background_type=Some(2) ... off=true` at line 46 of target/desk09-probe/verify-logs2/Service.2026-12-05.log), because only Windows Settings writes it; it became 0 only when Settings was opened or the maintainer picked a picture (read-final.txt). The correction note replaced the check with the shell's state: the shell says the slideshow ended (`GetStatus` without DSS_SLIDESHOW, `GetSlideshow` empty), no picture change in a 70 s watch, and Settings shows Picture when opened (it did in all three runs: the toggle's human-verify run, the apply run and the live-row run). That replacement was added by the quick planner and the maintainer had not approved it; the earlier maintainer question covered only the G6 live-row path. A second independent verification found this, and the maintainer was asked whether he accepts the corrected W2 check or leaves it to /gsd-verify-work (DESK-09 reopened). Answer: "Kabul ediyorum" (= I accept). This is recorded as the maintainer's decision; DESK-09 stays Complete.

**Complete rule re-applied (case 1):** the run finished and the cells of the original plan stand as follows: U4 by the unit tests of the debug session's run after the fix (test4.log, test-platform4.log at `cdd456cb`); the ignored read-only probe ran only before the fix (disclosed in the cells table above) and was not re-run, although it reports `slideshow_active`, the function `cdd456cb` rewrote; W1 from 05-18 (before the fix); W2 by its corrected check (correction note), accepted by the maintainer on 2026-12-05 ("Kabul ediyorum"), not by the plan's `BackgroundType` check, which never passed after the fix; G6 by its original line (`os slideshow checked active=true changed=true` from the live-row run after the fix). G6's `os wallpaper set` and `os wallpaper restored` lines come from 05-18 W1 on `3f71a439`, so G6's three lines come from two runs on two builds. `cdd456cb` did not change that path: `git show --stat cdd456cb` lists only crates/sucrose-platform/src/os_windows/os_wallpaper.rs, docs/FEATURES.md and the debug session file; its hunks cover the slideshow state (the constants, `slideshow_to_disable` with the new `SlideshowReading`, `settle`, `disable_slideshow` and their tests) and not `set_wallpaper` (line 229); both log lines come from apps/sucrose/src/os_wallpaper.rs (lines 546-547 and 596), which `cdd456cb` did not touch (`git diff --stat 3f71a439 cdd456cb` over apps, crates and xtask also shows only translation-review.yml files and the xtask lockscreen spike, none of it wallpaper code). No run after the fix logged `os wallpaper restored`: the apply run's Service log has `os wallpaper set monitor=0` at line 43 and ends at line 51 with `the portal disconnected` and the module-off lines, and the live-row run had Background Image off. DESK-09 is therefore listed in `requirements-completed` (now SEC-01, TRAY-04, DESK-08, DESK-11, DESK-09). The following lines stay as the history of 05-18: the DESK-09 bullet of "Outcome by the Complete rule", the one-line summary at the top, the key decision "DESK-09 stays out", the Next Phase Readiness line, the `provides` lines for four requirements and for the findings (W2), the body lines "W2 failed" and "G6 lacks the slideshow line", and the F1 finding; each carries a pointer to this addendum.

## Self-Check: PASSED

The five changed files, the five measurement files and the copied Service log exist; commits 376a6e1b and 1673c94c are ancestors of HEAD; tasklist shows no Rust Sucrose process.

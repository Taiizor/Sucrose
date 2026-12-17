---
status: complete
phase: 05-m4-product-features
source: [05-01-SUMMARY.md, 05-02-SUMMARY.md, 05-03-SUMMARY.md, 05-04-SUMMARY.md, 05-05-SUMMARY.md, 05-06-SUMMARY.md, 05-07-SUMMARY.md, 05-08-SUMMARY.md, 05-09-SUMMARY.md, 05-10-SUMMARY.md, 05-11-SUMMARY.md, 05-12-SUMMARY.md, 05-13-SUMMARY.md, 05-14-SUMMARY.md, 05-15-SUMMARY.md, 05-16-SUMMARY.md, 05-17-SUMMARY.md, 05-18-SUMMARY.md, 05-19-SUMMARY.md, 05-20-SUMMARY.md, 05-21-SUMMARY.md, 05-22-SUMMARY.md, 05-23-SUMMARY.md, 05-24-SUMMARY.md, 05-25-SUMMARY.md, 05-26-SUMMARY.md, 05-27-SUMMARY.md, 05-28-SUMMARY.md, 05-29-SUMMARY.md, 05-30-SUMMARY.md, 05-31-SUMMARY.md, 05-32-SUMMARY.md, 05-33-SUMMARY.md, 05-38-SUMMARY.md, 05-39-SUMMARY.md, 05-40-SUMMARY.md, 05-41-SUMMARY.md, 05-42-SUMMARY.md, 05-43-SUMMARY.md, 05-44-SUMMARY.md, 05-45-SUMMARY.md, 05-46-SUMMARY.md, 05-47-SUMMARY.md, 05-48-SUMMARY.md, 05-49-SUMMARY.md, 05-50-SUMMARY.md, 05-51-SUMMARY.md, 05-52-SUMMARY.md, 05-53-SUMMARY.md, 05-54-SUMMARY.md, 05-55-SUMMARY.md, 05-56-SUMMARY.md, 05-57-SUMMARY.md, 05-58-SUMMARY.md, 05-59-SUMMARY.md, 05-60-SUMMARY.md, 05-61-SUMMARY.md, 05-62-SUMMARY.md, 05-63-SUMMARY.md, 05-64-SUMMARY.md, 05-65-SUMMARY.md, 05-66-SUMMARY.md, 05-67-SUMMARY.md, 05-68-SUMMARY.md, 05-69-SUMMARY.md, 05-70-SUMMARY.md, 05-71-SUMMARY.md, 05-72-SUMMARY.md, 05-73-SUMMARY.md, 05-74-SUMMARY.md, 05-75-SUMMARY.md, 05-76-SUMMARY.md, 05-77-SUMMARY.md, 05-78-SUMMARY.md, 05-79-SUMMARY.md, 05-80-SUMMARY.md, 05-81-SUMMARY.md, 05-82-SUMMARY.md, 05-83-SUMMARY.md, 05-84-SUMMARY.md, 05-85-SUMMARY.md, 05-86-SUMMARY.md, 05-87-SUMMARY.md, 05-88-SUMMARY.md, 05-89-SUMMARY.md, 05-90-SUMMARY.md, 05-91-SUMMARY.md, 05-92-SUMMARY.md, 05-93-SUMMARY.md, 05-94-SUMMARY.md, 05-95-SUMMARY.md, 05-96-SUMMARY.md, 05-97-SUMMARY.md, 05-98-SUMMARY.md, 05-99-SUMMARY.md, 05-100-SUMMARY.md, 05-101-SUMMARY.md, 05-102-SUMMARY.md, 05-103-SUMMARY.md, 05-104-SUMMARY.md, 05-105-SUMMARY.md, 05-106-SUMMARY.md, 05-107-SUMMARY.md, 05-108-SUMMARY.md]
started: 2026-12-08T13:20:59Z
updated: 2026-12-17T16:09:06.654Z
---

## Current Test

[testing complete]

## Tests

### 1. Store browsing in Turkish
expected: On the release build of HEAD with the Turkish UI (scratch target/uat-05, TelemetryData off), the Store tab opens and its first page shows cards with covers; a theme that carries Turkish texts shows its Turkish title and description; the category list follows Turkish alphabetical order (Ç right after C, Ş right after S, not after Z); resting the pointer on a card plays its preview; a one-word search shows matching themes; the page buttons move between pages; a right click on a card opens its menu with Report Theme and its flag icon; no error toast appears.
result: pass
evidence: "Service log 13:23:17Z store worker started, 13:23:18Z store index stage=Full source=Pattern fetched=true; 19 store preview ready=true lines from 13:23:27Z to 13:26:12Z (test 1 and the first M1 attempt of test 2; counted at 13:32Z); no install, no post line, no ERROR in the Portal or Service log. The Portal log shows no page-2 change during this test (paging was proven in test 2)."

### 2. Store memory comes back over three browsing rounds
expected: While the maintainer does three rounds of pages 1, 2, 3 and back to 1 under All, resting the pointer on one card per page until its preview plays, and then stays on page 1 with the pointer away from the cards: M1 (Portal, sampled every 500 ms, rounds split by the Portal's 'page shown' lines) gives a final value at most the first-page value + 48 MiB and a round 3 end at most the round 1 end x 1.05, for working set and private bytes; M4 (service) gives an average working set after 'store worker stopped' within 10 MB of its value before the Store tab was first opened.
result: pass
evidence: "M4 (target/measure/uat-05-m4-service-{before,after}.json, cargo xtask measure --side rust, 20 s each): service working set 22.46 MB before the Store tab was first opened, 28.61 MB after 'store worker stopped' (13:26:42Z): +6.15 MB, bound 10 MB, PASS. M1, first attempt (uat-05-m1-store-series.json): 2 rounds and few previews (the second round ran 3 -> 2 -> 1), so it was repeated. Second attempt (uat-05-m1b-store-series.json, 360 s every 500 ms, previews played 35 times, 4 rounds 13:33:53Z..13:34:58Z): working set first page 154.7, round ends 185 / 168 / 190 / 192, peak 207.5, final 155.3 MB; private first page 126.8, round ends 158 / 140 / 163 / 164, peak 179.8, final 127.2 MB; attribution within the cap. Final <= first page + 48 MiB holds, and round 3 end <= round 1 end x 1.05 holds (190 <= 194.3; 163 <= 165.9), for both metrics. PASS. The summary used a copy of the Portal log trimmed to the series and with pages=108 rewritten to pages=3 (target/measure/uat-05-m1b-portal-pages3.log), because split_rounds in xtask/src/measure.rs takes the 'pages' field as the last page, and under All the store has 108 pages."

### 3. Store page mirrors in Arabic and Hebrew
expected: After switching Application Language to Arabic and then to Hebrew, the Store page mirrors: the category sidebar sits at the right edge with its selection bar at the row's right edge, the card grid starts at the right, the header (tabs, search box) is mirrored, and a sentence that ends in a period shows the period at its left end; the agent's captures of both languages match an Edge dir="rtl" rendering of the same labels.
result: issue
reported: "aynalı görünümde evet ama bu tooltip var ya orada notka sağda görünüyor. ayrıca uzun açıklamalarda tek satır olarak görünüyor. halbuki belirli bir genişliğie ulaşınca multiline olsa iyi olur görünüş açısından. ingilizce (based) dilindeki açıklamalarda ... kesiliyor ya o da sağda görünüyor, bilmiyorum mantık doğru mu. arapça açıklamalarda ... solda görünüyor olması gerektiği gibi. ama tooltipte arapçada bile nokta sağda görünüyor"
severity: minor
hebrew: "Geçti" (asked again at 13:47Z: the first pass skipped Hebrew, there is no language applied code=he line before 13:49:31Z)
evidence: "Captures target/uat-05-captures/cap-2026-12-08T13-41-39-713Z.png and cap-...T13-43-11-103Z.png (Arabic Store page) and cap-...T13-49-54-125Z.png (Hebrew Store page): the sidebar is at the right edge, the tabs are at the right, the card grid starts at the right, the pagination runs 108 .. 1 from left to right, Arabic card descriptions end in '…' on the left and English ones end in '…' on the right."

### 4. Six more languages render on the Store page
expected: After switching Application Language to German, Russian, Japanese, Korean, Chinese and Hindi in turn, the Store page shows the header, tabs, category sidebar and status bar texts whole (no cut end, no ellipsis on a short label) and no empty boxes in place of letters; the agent captures each language.
result: issue
reported: "her şey olması gerektiği gibi. sadece çince korece japonca gibi dillerde ... oluyor ya diğer dillere göre alan daha fazla boşken kesiliyor o kadar."
severity: minor
evidence: "language applied de 13:44:28Z, ru 13:45:13Z, zh 13:45:42Z, ko 13:45:57Z, ja 13:46:04Z, hi 13:46:11Z, tr 13:46:23Z; Store page captures cap-...T13-45-50-609Z.png (zh), cap-...T13-46-00-337Z.png (ko, a one-line tooltip with a long Korean description is shown), cap-...T13-46-05-196Z.png (ja)."

### 5. Publish to the store (THEM-05)
expected: On the Soferity server, the two theme submissions the Rust Portal published on 2026-12-09 at 12:45:33Z and 12:56:56Z (15:45 and 15:56 local; each 'publish check status=200' then 'publish upload status=200', stage Done, no 422) are present as unchecked submissions with their archive files; the maintainer accepts these two HTTP 200 publishes as the proof of the publish path within the legacy limits, and deletes both files and records on the server.
result: pass
evidence: "Answered 'Geçti' (= passed) at 2026-12-09T13:38Z through AskUserQuestion, whose option reads: both submissions were on the server with their files; the maintainer accepts the two 200 answers as the proof and deleted (or will delete) both. Service log target/round-c-logs/Service.2026-12-09.log: 12:45:33.903Z..12:45:34.367Z and 12:56:56.170Z..12:56:56.589Z, each 'publish check status=200', 'publish upload status=200', stage Done; no status=422 in the log. This is the maintainer's acceptance of the case-2 G7 FAIL named in 05-54-SUMMARY (two uploads instead of exactly one), not a rerun of G7."

### 6. Service notice line in the tray tooltip (05-75 R9 re-check, SVC-05)
expected: With a service notice pending (the service did not exit cleanly last time), on the release build of the current code and the Turkish UI, the tray icon tooltip shows the status line and the notice line; after Bildirimi Kapat in the Portal banner the notice line is gone and the service logs notice dismissed.
result: pass
source: debug-session human verify
evidence: "Debug session tray-tooltip-notice-missing (resolved, fix f5b184ca): human_verify passed by the maintainer on 2026-12-10, answer 'tamam', release build of f5b184ca on scratch target/ttn-check, Turkish UI, the tooltip showed the notice line before Bildirimi Kapat and not after, notice dismissed logged. Target test service::tests::the_r9_tooltip_in_turkish_carries_the_service_notice (RED before the fix). The maintainer accepted that on-screen check as this test's result by choosing 'Kısa UAT (Önerilen)', whose option text said so (2026-12-10T17:42Z). No code changed after f5b184ca (git diff f5b184ca..HEAD -- apps crates xtask Cargo.toml Cargo.lock is empty)."

### 7. A crash panic is logged once (05-75 G1 re-check, SVC-05)
expected: A deliberate crash of a crash-test Portal writes one ERROR 'panicked' line (note=crash test); the abort of a panic that cannot unwind out of a callback writes one INFO line instead of a second 'panicked'; one crash dialog, one report.
result: pass
source: automated
evidence: "Debug session gpui-panic-logged-twice (resolved, fix 89f7b8ab): tests crash::tests::a_panic_that_cannot_unwind_out_of_a_callback_is_logged_once (Portal), crash::tests::a_panic_that_cannot_unwind_out_of_a_callback_is_logged_and_reported_once (service), crash_report::tests::only_rusts_abort_text_after_a_panic_is_the_unwind_abort; revert-and-reconfirm passed; the debugger's real run of the crash-test Portal on scratch gave one ERROR panicked (note=crash test), one INFO abort line, one crash process and the crash dialog. Recorded as automated by the maintainer's 'Kısa UAT (Önerilen)' choice (2026-12-10T17:42Z)."

### 8. Restore from a classic backup folder keeps the scratch library (05-75 R7 re-run, SVC-08)
expected: On the release build of the current code (Turkish UI, SUCROSE_DATA_DIR = scratch target/uat-05d with the three test themes 'Animation fixture (gif-anim)', '(apng-anim)', '(webp-anim)'), Ayarlar -> Sistem -> Ayarları Geri Yükle -> Klasik Yedek Klasöründen with target/uat-05d-classic (its Library location is the scratch Library folder, the exact R7 case) restores the settings: the service logs settings restored source="folder"; Library.Location in Setting/Sucrose.json is empty (the data folder's Library, the C# default) or the scratch Library path; a wallpaper of the scratch library is placed after the restore; the Library page still shows only the three test themes, not the maintainer's real themes; Discord stays off; consent stays answered with both data switches off; no post line; at least two non-OS values come from the classic copy.
result: pass
evidence: "Answered 'Geçti' at 2026-12-10T17:54Z through AskUserQuestion (after the restore the Library page showed only the three test themes). Release Portal and service on target/uat-05d from 17:52:11Z, mark 17:52:55Z. Service log (copy target/uat-05d-logs/r7): 17:53:43.263Z settings restored source=\"folder\", then selected theme theme=\"gif-anim\" kind=Gif source=\"animation.gif\" (logged by plan_for only after check_selected found the theme in the effective library location), the wallpapers restart on the new settings renderers=1, renderer spawned and connected with an Assign on DISPLAY1. check_r7.py: Library.Location empty after the restore (= the data folder's Library since 613739b0), no startup line, Discord off, consent answered with both switches off (a DataConsent telemetry=false exception=false change logged at 17:53:56Z), no post line, no ERROR line, non-OS values taken from the classic copy (Backgroundog.NetworkAdapter, Backgroundog.GraphicAdapter, Cycling.TransitionTime, Cycling.TransitionType, Engine.StayAwake, Engine.CefArguments). One check line failed on its own pattern: it expected 'wallpaper placed' after the restore, but the code writes that line only in the first placement (service.rs:7394); the restart path writes 'the wallpapers restart on the new settings' (service.rs:4130) and the Hello Assign line, both present. Counted as passed on that evidence, the pattern error is recorded here. Apps stopped by stop.sh at 17:54:40Z."

### 9. Real-server acceptance of the Online and Analytic posts (SVC-06)
expected: The release service alone on scratch target/uat-05d-server, consent answered and TelemetryData on, sends one Online post and one Analytic post to the real Soferity server (D-03; the maintainer approved the real writes with 'Şimdi gönder (Önerilen)' at 2026-12-10T17:42Z); each logs status=200 (no 4xx); the maintainer finds the records of the scratch installation ID on the server and deletes them.
result: pass
evidence: "Answered 'Üçü de sunucuda' (all three on the server) at 2026-12-10T17:56Z through AskUserQuestion; the maintainer deletes the records. Release service started alone at 17:55:08Z on target/uat-05d-server (consent answered, TelemetryData and ExceptionData on, Discord off, tray off, no theme selected; the same installation ID as the 05-75 R8 report): module started name=\"telemetry\" 17:55:08.443Z, online post status=200 17:55:08.812Z, analytic post status=200 and analytic sent 17:55:09.798Z; one line each, no 4xx, no other post line. The service's start rule opened the Portal (open_portal=true, the legacy behaviour of a service started without arguments) for about 10 s; it sent nothing. Both stopped by stop.sh; logs copied to target/uat-05d-logs/server."

### 10. Real-server acceptance of the Exception post of a saved crash report (SVC-05)
expected: In the same run, with ExceptionData on, the service sends the crash report saved in 05-75 R8 (Cache/Report, UserName '-', Sid = the scratch installation ID) once to the real Exception route, logs exception post status=200 and deletes the report file; the maintainer finds the record on the server and deletes it.
result: pass
evidence: "Same run and answer as test 9: crash report switch reporting=on 17:55:08.443Z, exception post status=200 17:55:09.914Z, crash report deleted reason=sent 17:55:09.914Z; Cache/Report empty afterwards; the maintainer found the Exception record (UserName '-', the crash-test panic) on the server."

### 11. The compact Update window opens when no Portal window is open (05-99 finding 2, SVC-03)
expected: In a fresh Windows Sandbox (target/sandbox/round-e/uat-11.wsb: the 05-99 payload read-only, a new output folder out-uat), step 7 installs the trial package 26.11.22.1 silently and serves 26.11.22.2 on 127.0.0.1:8787. After the maintainer closes the Portal window the start rule opened, "Check for Updates" in the tray opens a separate small "Sucrose Update" window (not the Portal) that shows the check, the found 26.11.22.2 and the download; the setup then shows its update page and Sucrose comes back as 26.11.22.2. The Service log has "update window started pid=" after "update check started kind=\"manual\"".
result: issue
reported: "ne yükleme sonrası portal açıldı ne de update penceresi. güncellemeleri denetle dediğimde sucrose kapandı" (= neither the Portal after the install nor the Update window opened; when I chose Check for Updates, Sucrose closed)
severity: major
evidence: "Logs copied from the Sandbox by the maintainer (target/sandbox/round-e/out-uat/now; times UTC). Service: start rule open_portal=true (no wallpaper) 20:05:28Z; 'started the Portal' 20:05:29Z, 20:06:56Z (tray Open) and 20:07:10Z (tray Settings), each 'the portal disconnected' about 6 s later; 20:07:31.990Z update check started kind=manual, 20:07:31.994Z update window started pid=2484 (no Portal open: the 05-82 path ran), download started, 20:07:37Z update verified role=Active, result=verified 26.11.22.2, 20:07:45Z update installer started args=--update, the service exited for it. Portal (all four starts, including UpdateWindow pid 2484): Using GPU Intel(R) UHD Graphics, ERROR 0x8007000E (not enough memory resources), Using GPU NVIDIA GeForce RTX 3050 Laptop GPU, Created device with Direct3D 11.1 feature level, then ERROR 'cannot open the Portal window error=Creating DirectX renderer' (the Update window: 'cannot open the Update window error=Creating DirectX renderer'). Setup: 20:07:45Z setup started args=--update window, the same GPU lines, 20:07:50Z ERROR 'cannot open the setup window error=Creating DirectX renderer'; nothing after it, no sucrose process came back (measure.csv). In the 05-99 run the Portal created its device on the Intel adapter. So in this Sandbox session no GPUI window could be drawn; the service side of the compact-window path ran as designed. Also seen: the tray menu logged 'tray menu updated' about every 250 ms during the download (test 14); only one manual check request this time (no 'already running' line). Second attempt at the maintainer's request ('Yeni Sandbox ile tekrar'; fresh Sandbox uat-11b.wsb, output out-uat2), reported 'Yine açılmadı' (= again nothing opened): the same result, start rule open_portal=true 20:21:25Z, Portal 6808 failed at 20:21:28Z, 20:22:34.740Z update check started kind=manual, 20:22:34.742Z update window started pid=7364, its window failed at 20:22:37Z ('cannot open the Update window error=Creating DirectX renderer'), 20:22:43Z installer started and the service exited, setup window failed at 20:22:45Z, Sucrose did not come back; every GPUI start again got 0x8007000E on the Intel adapter and failed to create the renderer on the NVIDIA adapter."

### 12. The compact Update window's title bar matches the legacy Update window (05-81 finding)
expected: The separate "Sucrose Update" window of test 11 shows only Minimize and Close in its title bar, like the legacy Update window (src/Update/Sucrose.Update/View/MainWindow.xaml: TitleBar ShowMaximize="False", ResizeMode="NoResize"); there is no Maximize button.
result: issue
reported: "Eskisi gibi yap (Önerilen)" (= make it like the legacy window), the maintainer's decision after the code reading below; on screen: Göremedim (= I could not see it), twice: no GPUI window could be drawn in either Sandbox session (test 11). Code reading: apps/sucrose-portal/src/dialogs/update.rs window_options sets is_resizable=false and is_minimizable=false, while the shared title bar draws its own window buttons (05-81 finding); the legacy window shows Minimize and Close. The eye check waits until a GPUI window can be drawn there (G-05-11b).
severity: cosmetic

### 13. A silent install starts Sucrose under the legacy start rule (05-99 finding 3)
expected: After a silent install (-s, also the classic updater's /s) the setup starts the service, as the legacy Sucrose.Bundle starts the Launcher after every install, silent or not (src/Bundle/Sucrose.Bundle/Main.xaml.cs:619); the Portal then opens only under the legacy start rule (no selected wallpaper, or the tray icon hidden). In the 05-99 Sandbox no wallpaper was selected, so the Portal opened.
result: pass
source: maintainer decision
decision: "Eskisi gibi kalsın (Önerilen)" (= keep it as the legacy app does), AskUserQuestion on 2026-12-15 with the legacy reference above; no code change.

### 14. An update download does not flood the Service log through the tray menu (05-99 finding 4)
expected: While an update downloads, the tray's progress item follows the percent without the service writing an INFO "tray menu updated" line at every percent step; in the 05-99 S7 run the menu was rewritten and logged about every 250 ms, about 100 lines in the 25 s download.
result: issue
reported: "Düzeltilsin (Önerilen)" (= fix it): the maintainer's answer to finding 05-99/4 as it was put to them (the tray menu rewritten and an INFO 'tray menu updated' line logged about every 250 ms during the 25 s download, about 100 lines)
severity: minor

### 15. The compact Update window opens and the update installs (re-run of test 11 on the fixed packages; G-05-11a, G-05-11b)
expected: In a fresh Windows Sandbox (target/sandbox/round-e/uat-11c.wsb: the payload rebuilt from b6aac288 read-only as C:\Trial, the empty out-uat3 as C:\Out), C:\Trial\steps\7-update-trial.cmd installs 26.11.22.1 silently and serves 26.11.22.2 on 127.0.0.1:8787; the Portal window the start rule opens is drawn; after the maintainer closes it, "Check for Updates" in the tray opens a separate small "Sucrose Update" window (not the Portal) that shows the check, the found 26.11.22.2 and the download; the setup's update page then appears (or, when no adapter can draw, the update installs without it) and Sucrose comes back as 26.11.22.2 (C:\Out\7\done.txt says done). Logs: Service "update check started" kind="manual", then "update window started" pid=..., "update installer started" args=--update and "the setup asked Sucrose to close for its install"; Portal and Setup "... window opened" with adapter and software fields (after a WARN "... trying the next adapter" when an adapter failed).
result: pass
evidence: "Maintainer: 'Geçti'. Logs from target/sandbox/round-e/out-uat3 (7/Log, copied by step 7 at its end, and now/Log, copied by hand after test 18; times UTC). Setup: 03:16:00Z silent install (-s) of 26.11.22.1, setup done 03:20:18Z (exit code 0). Service 26.11.22.1 (pid 6740): start rule open_portal=true 03:20:13Z, Portal started 03:20:14Z and disconnected 03:20:56Z (closed by the maintainer); 03:21:05.273Z update check started kind=manual, 03:21:05.276Z update window started pid=6016 (no Portal open), download started 03:21:05.283Z, verified 03:21:09.581Z (result=verified 26.11.22.2), 03:21:15.239Z update installer started args=--update, 03:21:23.247Z 'the setup asked Sucrose to close for its install', then Close Applications and the service exits (the old 'Sucrose closes for it' line is gone). Setup --update window: setup window opened adapter=Intel(R) UHD Graphics software=false at 03:21:17.771Z, 'setup asked Sucrose to close' 03:21:23.247Z, swapped 03:21:33.387Z, setup done version=26.11.22.2 03:21:38.803Z, page=Done. Service 26.11.22.2 (pid 7956) started 03:21:33.611Z; step 7 done.txt 'done'. Portal log: the Update window (pid 6016) logged 'Update window opened adapter=Intel(R) UHD Graphics software=false' at 03:21:08.856Z and the states Checking, Downloading, Verifying, Installing. Every GPUI start of the session (five Portal-process windows, the setup window, two uninstaller windows) took the new fallback: D3D11CreateDevice on the Intel adapter 0 failed with 0x8007000E, the device was created on the NVIDIA adapter, the window could not be created there (WARN '... Creating DirectX resources: ... (0x8007000E); trying the next adapter'), 'next adapter: Intel(R) UHD Graphics (software rasterizer: false)', and the window opened on the Intel adapter. WARP was never needed. Cost in docs/MEASUREMENTS.md (2026-12-16 row)."

### 16. The compact Update window's title bar shows only Minimize and Close (re-run of test 12; G-05-12)
expected: The "Sucrose Update" window of test 15 shows Minimize and Close and no Maximize button in its title bar, like the legacy Update window; Minimize hides it to the taskbar and a click on its taskbar button brings it back.
result: pass
evidence: "Maintainer: 'Geçti' (only Minimize and Close, no Maximize; Minimize and the restore from the taskbar worked) on the Update window of test 15 (pid 6016, opened 03:21:08.856Z)."

### 17. The setup window's title-bar close mark closes the window (05-102..05-104 planner observation)
expected: After the update ends on the setup's Done page, a click on the close mark (X) in the setup window's title bar closes the window (apps/sucrose-setup/src/ui/mod.rs, a Button inside the drag area of the title bar).
result: pass
evidence: "Maintainer: 'Geçti' (one click on the close mark closed the setup window on its Done page; setup page=Done 03:21:38.803Z)."

### 18. The uninstaller window's title-bar close mark closes the window (same observation)
expected: C:\Trial\steps\8-uninstall-window.cmd opens the uninstaller window; a click on its title-bar close mark (X) on its first page, before anything is removed, closes the window (apps/sucrose-setup/src/ui/uninstall.rs title_bar, through UninstallDialog::may_close).
result: pass
reported: "bir kez basınca bir şey olmadı. arka arkaya spam yapınca kapandı" (= one click did nothing; it closed after clicking repeatedly)
original_severity: minor
rechecked: "Fixed by quick 261216-moq (title_close_mark in apps/sucrose-setup/src/ui/mod.rs, used by both windows); the maintainer's one-click check on the not-installed page of target/debug/sucrose-setup.exe --uninstall answered 'Geçti' (2026-12-16, G-05-18). The gap tool does not count a quick-task plan as a resolution (resolved_by must name a plan in the phase directory), so on 2026-12-17 the maintainer chose 'Geçti olarak işle (Önerilen)': the result is pass on that re-check; the original report stays above."
evidence: "Setup log: two uninstaller starts (03:23:57Z and 03:24:30Z, each 'uninstall relaunched from a temporary copy'), each fell back from the NVIDIA to the Intel adapter like every window of test 15 and reached page=Question (03:24:01Z, 03:24:34Z); no log line records a close click; C:\Out\8 uninstall-exitcode 0, done 03:25:04Z. The setup window's mark (test 17) closed on one click; the uninstaller's mark goes through UninstallDialog::may_close (apps/sucrose-setup/src/ui/uninstall.rs title_bar)."

### 19. The update download does not flood the Service log through the tray menu (re-check of test 14 from the test 15 logs; G-05-14)
expected: In the Service log of the test 15 run, no INFO "tray menu updated" line appears at about every percent step (or every 250 ms) while the update downloads; only real menu changes log at INFO (a progress-only relabel is DEBUG since 05-100 and does not show without SUCROSE_LOG=debug).
result: pass
source: log read
evidence: "Service log of the test 15 run: the download ran from 03:21:05.283Z to the Verifying stage at 03:21:09.255Z (about 4 s; the Update window logged 17 Downloading states in that time). INFO 'tray menu updated' lines in that span: 03:21:05.279Z (the update module started, the menu changed), 03:21:05.304Z (the Update window registered) and 03:21:09.255Z (the stage went to Verifying): three lines, each a real menu change, none per percent step (the 05-99 code logged one about every 250 ms, which would have been about 16 lines here). The download was shorter than 05-99's 25 s (no 20 MB/s limit hit on the local server), so the run shows the absence of the per-percent lines over 4 s, not over 25 s; the DEBUG relabel line is not visible without SUCROSE_LOG=debug, as the runbook says."

## Notes

- Maintainer answers to the gap planner's confirmations (2026-12-08): a word longer than a 260 px tooltip line is broken so the whole text stays visible ("Tamamı görünsün"; legacy WrapWithOverflow clipped it); a wrapped tooltip takes the direction of its own text, like the legacy card lines ("Metnin kendi yönü"; LibraryCard.xaml.cs:100-101, StoreCard.xaml.cs:505-506); the properties editor's control labels, which are drawn as plain theme text, go through own_direction in the same fix ("Ekle").
- Maintainer decisions after the diagnosis (2026-12-08, AskUserQuestion, all recommended options): G-05-4 "Eski gibi kalsın": CJK truncation stays as the legacy whole-character CharacterEllipsis, no code change, a docs/GPUI.md note, and the gap is closed by the gap-closure plan. Tooltip width "Hepsi 260 px": every text tooltip wraps at 260 px as the legacy WPF-UI 4.3.0 ToolTip style did, including the properties editor help, which was 280 px from 04-UI-SPEC. Library card tooltips "Bu düzeltmeye ekle": the legacy library cards had title and description tooltips (LibraryCard.xaml.cs:87-98) and the Rust library cards have none; this parity gap goes into the same fix.
- Scope (maintainer's choice, 2026-12-08, "Kısa UAT (Önerilen)"): Phase 5 runs in rounds (05-CONTEXT D-01); Rounds A and B executed, phase verification waits for Round F. This session re-checks only the Round B requirements left to case 2 by 05-33 (STOR-01, STOR-02, STOR-03, UI-06; UI-06 also carries 05-18's R1). The other human checkpoints of the 33 SUMMARYs were run in the 05-18 and 05-33 maintainer checkpoints. Their defects were fixed in debug sessions store-category-order-bytewise (47a7c566), store-card-english-theme-text (4547b7eb), rtl-final-period-wrong-end (efe584f9), store-service-memory-margin (782edd6c, D-058) and rtl-wrapped-lines-reversed (06d482e6, D-059), and in quick task 261208-jwh (flag icon).
- 05-33 finding "two Search posts for one typed word": by code reading this matches the legacy app. The legacy SearchBox_TextChanged (src/Portal/Sucrose.Portal/Views/Windows/MainWindow.xaml.cs:275-297) waits 500 ms after each change and then posts the trimmed text when TelemetryData is on. The Rust header (apps/sucrose-portal/src/header.rs, DEBOUNCE 500 ms) does the same, so a pause longer than 500 ms inside a word sends one post per settled text in both apps. No test.
- Build: release of HEAD d9d0d6af (code at 06d482e6), `cargo build --release -p sucrose -p sucrose-portal` exit 0 on 2026-12-08.
- Commit-claim reconciliation: all 33 SUMMARYs are consistent (plan_head_before..plan_head_after equals the claimed commits, after is an ancestor of HEAD).
- Test 3 question answered in the report: in the Arabic UI an English description ends in '…' on the right. An English (fallback or store-data) text is drawn as its own left-to-right run (05-03 A2/B2), so it is cut at its own end, which is the right; an Arabic text is cut on the left. The maintainer asked whether this is right; it follows the 05-03 rule and is not recorded as a gap.
- Run: Rust service and Portal on target/uat-05 from 13:21:51Z to the end of the session; the C# app was closed at the gate ("Başla"); TelemetryData off, so no Download, Search or report post was sent; no card was installed.
- Reconcile (2026-12-08, `/gsd-verify-work 5` resumed after the gap round): G-05-3a and G-05-3b resolved by 05-34..05-37 (the maintainer's 05-37 hovers T1, T2, T3 answered "Tamam"; UI-06 Complete by case 1), G-05-4 resolved by 05-36 (kept as the legacy whole-character CharacterEllipsis, docs/GPUI.md note). The maintainer chose "Devam et (Önerilen)": no new on-screen test. The open observation from 05-34/05-37 (the Display Preferences row tooltip in Arabic and Hebrew keeps "resolution, title" as one left-to-right chunk with the monitor name at the right end) stays proven by its machine test only (rtl_the_windows_text_system_reads_the_display_row_tooltip_from_the_right); nobody looked at it on screen.
- Round C session (2026-12-09, `/gsd-verify-work 5`): scope chosen by the maintainer, "Kısa UAT (Önerilen)": only THEM-05, left to case 2 by 05-54 (G7 FAIL: two real uploads, the first by the maintainer's own Publish click during C3); no app run. THEM-01..04, FMT-04 and LIB-07 were marked Complete by 05-54. The 05-54 open observations (05-38 disabled menu item and badge row clipping, 05-46 no real junction, 05-47 empty fields for a language without texts, 05-48 ExportBody copy) are recorded in docs/FEATURES.md and 05-54-SUMMARY and are not tests of this session.
- Commit-claim reconciliation (Round C): 05-39..05-54 are consistent (plan_head_before..plan_head_after equals the claimed commits, after is an ancestor of HEAD). 05-38 records plan_head_after as 5be3f0435c9e0ca3... which is not an object; its first 8 characters are the real commit 5be3f043 (5be3f0432c7585f3...), and 4c61d9e1..5be3f043 counts 2 = the claimed 2 (752f7bf6, 5be3f043): a mistyped full hash, not a mismatch.

- Round D session (2026-12-10, `/gsd-verify-work 5`): scope chosen by the maintainer, "Kısa UAT (Önerilen)": only the Round D parts left open by 05-75 and the 2026-12-10 debug batch: SVC-08 (R7 re-run), SVC-05 (R9 tooltip, G1, the real-server Exception post) and SVC-06 (the real-server Online and Analytic posts). The other human checkpoints of 05-55..05-75 (the coverage `present[]` entries of 05-56..05-70 and 05-75 D2/D3) were run in the 05-75 maintainer run R1..R9 and are not tests of this session; coverage auto-passed entries are not listed (same practice as the Round B and C sessions). 05-55 and 05-71..05-74 have no coverage block (legacy mode; 05-71..05-74 are machine translations).
- Real Soferity writes for tests 9 and 10: the maintainer chose "Şimdi gönder (Önerilen)" (D-03 approval given in this session). Privacy policy placeholders: "Round E'ye bırak (Önerilen)": both stay in .github/PRIVACY_POLICY.md (D-45) until Round E planning (the installer must show the policy, SignPath Foundation rule); not a test of this session.
- Commit-claim reconciliation (Round D): 05-55..05-75 are all consistent (plan_head_before..plan_head_after equals the claimed commits, after is an ancestor of HEAD). verify:pre gate api-coverage passed (55 capabilities, 17 opt-out).
- Build: release of HEAD 42c46ad7 (code at f5b184ca), `cargo build --release -p sucrose -p sucrose-portal` exit 0, up to date, on 2026-12-10T17:45Z.
- Not a test of this session: Rust CI on develop-rust is still red on ubuntu and macOS after the 42c46ad7 push (run 1b642cc7 contains e42e257c): `sucrose-config` tests/migrate.rs `a_file_that_is_empty_while_the_c_sharp_app_writes_it_is_retried` (left 100, right 12); for /gsd-debug or /gsd-quick before /gsd-ship.

- Round E session (2026-12-15, `/gsd-verify-work 5`): scope chosen by the maintainer, "Kısa UAT (Önerilen)": the Round E requirements (SVC-03, SVC-04, SVC-06, TRAY-02, UI-04) are all Complete through 05-98 and 05-99; this session covers the user-visible open findings of their SUMMARYs: the compact Update window path that 05-99 could not run (tests 11 and 12, one Windows Sandbox run), the silent-install Portal start (test 13, decision) and the tray log during a download (test 14). The other human checkpoints of 05-76..05-99 (the coverage `present[]` entries) were run in the 05-98 and 05-99 maintainer runs, or are reviews the maintainer already answered (D-063, D-064, the Turkish strings), and are not tests of this session. 05-81, 05-82, 05-83, 05-86, 05-88 and 05-89 have no coverage block (legacy mode).
- Machine findings, maintainer's choice "Sonra /gsd-quick (Önerilen)": not tests of this session, listed as open work in STATE.md for /gsd-quick (or /gsd-debug) before Round F planning: (a) a second manual update check request 8 ms after the first is refused with "update check already running" (05-98 finding e, 05-99 finding 5); (b) the ignored desktop tests started through TestService::start_migrated inherit the maintainer's own Update.Auto, so such a run can start a real automatic check and, with consent and TelemetryData on, a real Update post (05-82); (c) apps/sucrose-setup consent.rs tests write their scratch folder below the workspace target and fail on a read-only checkout (05-98 finding b).
- Commit-claim reconciliation (Round E): 05-76..05-99 are all consistent (plan_head_before..plan_head_after equals the claimed commits, after is an ancestor of HEAD). verify:pre gate api-coverage passed (74 capabilities, 20 opt-out). Automated UI verification: no Playwright or browser MCP applies to the native GPUI windows; 0 auto-verified, every checkpoint manual.
- Tests 11 and 12 ran twice in fresh Windows Sandbox sessions on the 05-99 payload (target/sandbox/round-e/uat-11.wsb and uat-11b.wsb, outputs out-uat and out-uat2; the 05-99 records in out/ are untouched). Logs were copied by the maintainer with one cmd line (Log, Setting, app-files, tasklist into C:\Out\now). In both sessions the service side of the 05-82 path ran ('update window started pid=' right after the manual check with no Portal open) and the update was downloaded and verified, but no GPUI window could be drawn (see test 11). In 05-99, earlier the same day, the Portal created its device on the Intel adapter in the Sandbox, so the adapter failure depends on the host's state; the missing fallback and the missing recovery are product findings (G-05-11a, G-05-11b).

- Maintainer decisions before the gap planner (2026-12-15, AskUserQuestion, all recommended): G-05-11a "Eski sıra + kurtarma (Önerilen)": the service no longer exits when it starts the installer; as in the legacy Bundle, the setup closes Sucrose itself right before its swap, and in --update mode the setup starts the intact Sucrose again on every end before the swap and falls back to its silent install when its window cannot open. G-05-11b "Tam yedek + log (Önerilen)": the full chain in the log, next-adapter and WARP fallback through a third crate of the gpui-pre fork (gpui-pre-d3d11, D-061 pattern) plus the fork's gpui-pre-windows open_window retry, a new decision entry and a measurement. Test 12 "Eskisi gibi yap (Önerilen)": recorded as a cosmetic issue (G-05-12) from the code reading; the eye check comes with the Sandbox re-run. Sandbox re-run "verify-work devamında (Önerilen)": the last gap plan rebuilds the Sandbox trial packages from the fixed code; the maintainer re-runs tests 11 and 12 in the next /gsd-verify-work 5.

- Maintainer answers to the gap planner's confirmations (2026-12-15, plans 05-100..05-106, commit 53a103d2; all recommended): setup rules "Dördü de tamam (Önerilen)" (05-102/05-103: restart Sucrose only when no process runs from App\; a Stop before Closing parks the install without closing Sucrose; a window that cannot open exits 1 in every mode; the close-for-update request in every setup run that finds processes in App\, refused during a library move); failure text "Mevcut metin (Önerilen)" (an installer that ends before it closes Sucrose shows the existing InstallerNotStarted text, no new string); other notes "Tamam (Önerilen)" (Capabilities::system_window_buttons true only on macOS; two D-066 Amended lines; the fallback cost read from the Sandbox re-run logs in /gsd-verify-work 5, no MEASUREMENTS row in the gap plans; a fresh uat-11c.wsb with an empty out-uat3; no percent filter in update.rs); the setup and uninstaller title-bar close mark (planner observation, apps/sucrose-setup/src/ui/mod.rs:680, ui/uninstall.rs:280, a plain Button inside the drag area) "Sandbox tekrarında bak (Önerilen)": no code change in this round, the maintainer clicks it in the Sandbox re-run and /gsd-quick fixes it if it fails.

- Exit-code ruling clarified by the maintainer after the first plan check (2026-12-15, "Kurulduysa 0 (Önerilen)"): the setup exits 1 when nothing was installed (a normal windowed run whose window cannot open; an --update run whose silent fallback also fails); an --update run whose window cannot open but whose silent fallback installs the update exits 0. This replaces the shorter "exit 1 in every mode" wording of the confirmation above.

- Round E gap re-run session (2026-12-16, `/gsd-verify-work 5`): scope chosen by the maintainer, "Kısa UAT (Önerilen)", and "Kaldırıcıyı da dene (Önerilen)": reconcile the four Round E gaps against 05-100..05-108 and re-run tests 11 and 12 in one fresh Windows Sandbox (target/sandbox/round-e/uat-11c.wsb, out-uat3; the runbook of 05-108-SUMMARY) as tests 15 and 16, with the setup and uninstaller title-bar close marks (tests 17 and 18, the maintainer's 2026-12-15 answer "Sandbox tekrarında bak") and the tray log re-check read from the same logs (test 19). Phase verification, code review and phase completion stay with Round F (05-CONTEXT D-01).
- Reconcile (2026-12-16): G-05-14 resolved by 05-100, G-05-12 by 05-101, G-05-11a by 05-102..05-104 (recorded as 05-104), G-05-11b by 05-105..05-107 (recorded as 05-107); 05-108 rebuilt the trial packages. Every plan has its SUMMARY. A failure in tests 15 to 19 is a new gap with a fresh gap_id.
- Commit-claim reconciliation (gap round): 05-100..05-108 are all consistent (plan_head_before..plan_head_after equals the claimed commits, after is an ancestor of HEAD; 05-106 and 05-108 claim 0). verify:pre gate api-coverage passed (74 capabilities, 20 opt-out). Automated UI verification: no browser MCP applies to the native GPUI windows; every checkpoint manual.
- Build under test: the trial packages 26.11.22.1 and 26.11.22.2 built by 05-108 from b6aac288. The commits after it (00a2cfea and the debug docs, the system-ops Busy race fix in busy.rs, service.rs, store_ops.rs, system_ops.rs, theme_ops.rs) do not touch the update, tray or window paths (git diff b6aac288..HEAD has no update, tray, window, installer or setup line in service.rs), so no rebuild was needed.

- Results of the re-run (2026-12-16, Sandbox session 03:15Z to 03:25Z, logs and samples in target/sandbox/round-e/out-uat3): tests 15, 16 and 17 passed (the maintainer's answers), test 19 passed by the log read, test 18 is a new issue (G-05-18). G-05-11a, G-05-11b, G-05-12 and G-05-14 stay resolved: their behaviour was seen working.
- Maintainer decisions after the re-run (2026-12-16, AskUserQuestion, all recommended except the log notes): G-05-18 "/gsd-quick (Önerilen)" (the maintainer's 2026-12-15 rule for a close mark that does not close): no diagnosis and no gap plan in this session; a /gsd-quick task fixes it before Round F planning, with a short click check afterwards. The Update window finding below "/gsd-debug (Önerilen)". The two log notes "İkisi de /gsd-quick" (the fork line needs a fork change and a push the maintainer approves, D-059, D-067).
- Machine finding, not a test (for /gsd-debug before Round F planning): the compact Update window's process (sucrose-portal pid 6016) did not end when Sucrose closed for the update. The service logged "the setup asked Sucrose to close for its install", "Close Applications chosen", "the portal disconnected" and "the service exits" at 03:21:23.247Z to 03:21:23.248Z (it sends PortalEvent::Close to the registered Portal, which the Update window answers with cx.quit() in apps/sucrose-portal/src/dialogs/update.rs), yet the process was still sampled at 03:21:33.287Z, and the setup went from "setup asked Sucrose to close" (03:21:23.247Z) to "setup stage=finishing" (03:21:33.385Z) only at the end of STOP_WAIT (10 s, apps/sucrose-setup/src/install.rs), after which it terminates what is left. So an update with the Update window open takes about 10 s longer and the window disappears abruptly; the 05-103 design meant to avoid that wait. Cause not read.
- Log notes for /gsd-quick (maintainer's choice): (1) at every start whose first adapter refuses the device, the gpui-pre fork writes "Creating a Direct3D device on adapter 0 (Intel(R) UHD Graphics): ... (0x8007000E)" as an ERROR with an empty target, although the walk recovers (a WARN fits); (2) on a fresh install, before a library folder exists, the Portal logs WARN "the library folder cannot be read error=... (os error 3)" and the service WARN "cycling cannot read the library".
- Seen again and already open: "update check already running manual=true" at 03:22:11Z (the Round E machine finding (a) in STATE.md).
- Measurement: every GPUI start of the session fell back from the NVIDIA to the Intel adapter, so the D-067 cost row was written as the maintainer decided on 2026-12-15 (docs/MEASUREMENTS.md, the 2026-12-16 row and the "Adapter fallback (D-067)" paragraph): about 3 s more before a window appears, almost all of it the device creation on the NVIDIA adapter. Phase 5 has no VERIFICATION.md yet, so this doc edit stales no report.

- Human-item session (2026-12-17, `/gsd-verify-work 5` after the phase gates; 05-VERIFICATION human_needed 6/6): the maintainer chose "Devam et (Önerilen)" (resume at test 20). Test 18 re-recorded as pass on the 261216-moq re-check ("Geçti olarak işle (Önerilen)"). Tests 22 and 23 deferred ("İkisini de ertele (Önerilen)"): both are before-the-first-signed-release items and stay in STATE.md. Push for test 21: "Push et (Önerilen)"; the maintainer had already pushed 5b6f70d6 at 15:39Z (git push said everything up-to-date), Rust CI run 50091136604.
- Test 20 build (2026-12-17 15:37Z): `cargo build --release -p sucrose -p sucrose-portal -p sucrose-elevate -p sucrose-lockscreen` failed to link (rust-lld: could not open libcmt.lib / libvcruntime.lib): Visual Studio 2026 Insiders (D:\\Program Files\\Microsoft Visual Studio\\2026\\Insiders, MSVC 14.52.37025) was being updated on the PC (installer folders changed 15:28Z, VSNgenRunner running, vswhere listed no instance), so rustc found no MSVC environment. Not a code defect.

### 20. Lock screen Off with Sync on (WR-07, DESK-10)
expected: On the PC with the lock screen On and Sync with Desktop on, change the desktop theme, then set the lock screen to Off in the Portal. The Portal reports Off for real (not Applied), the lock screen entry is gone, and the next lock (Win+L) shows the normal Windows picture.
result: pass
evidence: "Maintainer: 'tamam' to both parts (A+B 15:58:18Z, C+D 15:59:00Z; recorded as: A and B as described, in C the top switch stayed Off when the dialog was opened again, in D the normal Windows lock picture showed). Release build of HEAD 5b6f70d6 (contains the WR-07 fix 00ab96be), scratch SUCROSE_DATA_DIR target/uat-05-t20/data (synth-library, Selected=video-file). Service log: 15:57:38.091Z 'lock screen apply theme=video-file plan=apply', 15:57:38.669Z 'outcome=applied ms=582'; after A both provider keys and C:\\Program Files\\Sucrose\\LockScreen present, its Config.json theme=video-file sync=true (copy target/uat-05-t20/Config-A.json); after B Sucrose.json Library.Selected=gif-anim (the desktop moved to another theme, the WR-07 trigger; the old code planned nothing here); 15:58:44.933Z 'lock screen apply theme=video-file plan=remove', 15:58:45.173Z 'outcome=applied ms=346'; afterwards both keys absent (reg query exit 1) and the folder absent. Service and Portal stopped by id (37016 with renderer 40804, 37804); no Sucrose process left, keys and folder still absent. Side note, not part of the test: the Portal logged one 'ERROR : unable to get cursor position: Erişim engellendi. (0x80070005)' at 15:58:51Z, while the PC was locked (secure desktop), with an empty target."

### 21. Push and watch CI (follow-up for the 12860af9 rust.yml fix)
expected: After the maintainer pushes, the three Windows legs pass the step 'Make the tone video fixture' and the tone-video tests; the two load-sensitive tests routed to /gsd-quick are the only other red.
result: pass
source: CI read
evidence: "The maintainer pushed develop-rust to 5b6f70d6 at 15:39Z (the orchestrator's approved git push found it up to date). Rust run 50091136604, first attempt: 'Make the tone video fixture' passed on all three Windows legs (x86_64, i686, aarch64); Test passed on windows-latest x86_64 and windows-11-arm aarch64 (and on macOS and both Linux legs); on i686 Test failed only at apps/sucrose/tests/portal.rs:278 (a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves, one of the two load-sensitive tests routed to /gsd-quick), and cargo stopped after that binary, so the later binaries did not run on i686. The failed job was re-run (gh run rerun --failed, job 154452836796): success, 100 test binaries ok, 0 FAILED, the tone-video tests passed (the_tone_video_audio_stream_reads_as_float_pcm, the_tone_video_decodes_in_software_and_loops, media_tone_video_*), and both load-sensitive tests passed this time; the run's conclusion is success."

### 22. Privacy policy text before the first signed release (SVC-06 consent page, SignPath Foundation rule)
expected: .github/PRIVACY_POLICY.md lines 42-43 hold the real retention period and deletion procedure instead of the TO BE FILLED placeholders.
result: skipped
reason: "Deferred follow-up: İkisini de ertele (Önerilen) (= defer both; the retention and deletion texts are filled before the first signed release)"

### 23. First tag run of release.yml with --require-signed (T-05-331, WR-14)
expected: The run signs, the signature check passes, and the lock screen DLL parity check on the signed package accepts the shipped DLL (key fingerprint equal).
result: skipped
reason: "Deferred follow-up: İkisini de ertele (Önerilen) (= defer both; needs the SignPath release certificate, which is not issued yet; recorded at the first tag run)"

## Summary

total: 23
passed: 16
issues: 5
pending: 0
skipped: 2
blocked: 0

## Gaps

- gap_id: G-05-3a
  truth: "In Arabic and Hebrew a tooltip's sentence shows its final period at the left end, like the Portal's other right-to-left texts since efe584f9 (theme::bidi_wrap)"
  status: resolved
  resolved_by: 05-37-PLAN.md
  resolved_at: 2026-12-08
  reason: "User reported: ama tooltipte arapçada bile nokta sağda görünüyor (= but in the tooltip, even in Arabic, the period shows on the right)"
  severity: minor
  test: 3
  root_cause: "title_strip in apps/sucrose-portal/src/library/card.rs passes the plain theme title and description to Tooltip::new (lines 649-654, 667-671) while the card line uses own_direction (RLE..PDF, efe584f9); gpui-component's Tooltip draws plain GPUI text that DirectWrite lays out as an LTR paragraph, so the final period of an Arabic sentence gets bidi level 0 and sits at the right end. The plain-tooltip rule is deliberate (theme.rs:487-491, docs/GPUI.md:93, RP-5 41aed805, T-05-47). Also affected: the Display Preferences row tooltip (dialogs/display.rs:1195-1200, format! not through composed_line; measured) and the properties editor help tooltips (app/editor/controls.rs:808, :841; by reading); same class without visible effect today: store card title tooltip and store sidebar category tooltip (store/sidebar.rs:226)."
  artifacts:
    - path: "apps/sucrose-portal/src/library/card.rs"
      issue: "title_strip gives Tooltip::new the plain title and description (649-654, 667-671)"
    - path: "apps/sucrose-portal/src/dialogs/display.rs"
      issue: "row tooltip format! not through composed_line; RowDetail.tooltip keeps the title plain (1195, 1373-1401); its test asserts the plain form"
    - path: "apps/sucrose-portal/src/app/editor/controls.rs"
      issue: "plain help tooltips (808, 841)"
    - path: "apps/sucrose-portal/src/store/sidebar.rs"
      issue: "tip = item.plain (226)"
    - path: "apps/sucrose-portal/src/theme.rs"
      issue: "rule 'tooltips keep the plain text' (487-491); also docs/GPUI.md:93"
  missing:
    - "Give Tooltip::new the embedded form the drawn line uses: own_direction for store card title/description and editor help, composed_line for the Display Preferences row (title through own_direction or isolated_value), item.name for the sidebar category; accessible names, search and clipboard keep the plain text"
    - "Change the plain-tooltip rule in theme.rs and docs/GPUI.md and the Display Preferences test in the same change; add a guard (source-scan test or one theme helper for tooltip text)"
  debug_session: .planning/debug/rtl-tooltip-period-wrong-end.md
- gap_id: G-05-3b
  truth: "A long tooltip text (for example a store card's description) wraps onto several lines at a maximum width instead of one long line"
  status: resolved
  resolved_by: 05-37-PLAN.md
  resolved_at: 2026-12-08
  reason: "User reported: uzun açıklamalarda tek satır olarak görünüyor. halbuki belirli bir genişliğe ulaşınca multiline olsa iyi olur görünüş açısından (= long descriptions show on one line; it would look better if they wrapped after a certain width)"
  severity: cosmetic
  test: 3
  root_cause: "The Portal builds the store card description and title tooltips with Tooltip::new(text) and no .max_w() (library/card.rs:652-654, 668-671); gpui-component 0.13.0's Tooltip has no default width limit and GPUI lays the tooltip out at AvailableSpace::min_size() (gpui-pre window.rs:4529), and GPUI text wraps only when given a width (elements/text.rs:674-678), so every text tooltip is one line as wide as its text (764 px Korean, 2892 px English in a probe; not even limited to the window). Parity gap: the legacy cards use WPF-UI 4.3.0's default ToolTip style (MaxWidth 260, TextWrapping WrapWithOverflow; StoreCard.xaml.cs:492-503, LibraryCard.xaml.cs:87-98, App.xaml:12), so every legacy tooltip wrapped at 260 px. Only the editor help tooltip wraps (controls.rs:808, 280 px from 04-UI-SPEC)."
  artifacts:
    - path: "apps/sucrose-portal/src/library/card.rs"
      issue: "store card title and description tooltips without max width (652-654, 668-671); also 430/549/598"
    - path: "apps/sucrose-portal/src/dialogs/display.rs"
      issue: "row tooltip without max width (1200)"
    - path: "apps/sucrose-portal/src/store/sidebar.rs"
      issue: "category tooltip without max width (236)"
    - path: "apps/sucrose-portal/src/status_bar.rs, settings/row.rs, settings/general.rs, settings/arguments.rs, settings/other.rs"
      issue: "text tooltips without max width (status_bar 233/244, row 427/449, general 1122, arguments 474/491, other 307/338)"
    - path: "apps/sucrose-portal/src/app/editor/controls.rs"
      issue: "808 wraps at 280 px (legacy 260); 841 checkbox .tooltip(help) has no width and no way to set one"
  missing:
    - "One Portal helper for text tooltips (e.g. in theme.rs) that applies .max_w(px(260.)) (the legacy WPF-UI width) and route every Tooltip::new(text) call site through it; controls.rs:841 needs a wrapper element with its own .id().tooltip(...)"
    - "Shared with G-05-3a: the helper also applies own_direction/composed_line and right-aligns RTL text, because a wrapped Arabic or Hebrew tooltip would otherwise be flush left"
    - "Record in docs/FEATURES.md that tooltips wrap at 260 px as in legacy; decide whether the editor help keeps 280 px"
  debug_session: .planning/debug/tooltip-long-text-one-line.md
- gap_id: G-05-4
  truth: "In Chinese, Korean and Japanese a truncated text keeps as much text as fits, the same as other languages: the ellipsis appears only where the available width ends"
  status: resolved
  resolved_by: 05-36-PLAN.md
  resolved_at: 2026-12-08
  reason: "User reported: çince korece japonca gibi dillerde ... oluyor ya diğer dillere göre alan daha fazla boşken kesiliyor (= in Chinese, Korean and Japanese the '…' cuts the text while there is more free space than in other languages)"
  severity: minor
  test: 4
  root_cause: "No bug in the cut point: GPUI's .truncate() (gpui-pre text.rs:710-750, line_wrapper.rs truncation_range) removes whole characters and keeps every character that still fits with the ellipsis; a CJK character is 12 px wide at the 12 px description size (about twice an average Latin letter), so the space left before the box end can be up to one CJK character (average free space en 3.4-3.8 px, zh 6.0, ja 4.9-5.4, ko 6.6-6.7 px; maximum en 9.9, ko 15.3 px). A probe with GPUI's real Windows text system at the real 247 px box reproduces the captured cuts exactly and keeps the longest fitting text at all 301 widths from 150 to 300 px. The legacy card trims the same way (TextTrimming=CharacterEllipsis, StoreCard.xaml:164,178)."
  artifacts:
    - path: "apps/sucrose-portal/src/library/card.rs"
      issue: "title_strip uses GPUI .truncate() on the card title and description: correct"
    - path: "gpui-pre fork 9778a59 src/text_system/line_wrapper.rs, src/elements/text.rs"
      issue: "whole-character truncation_range: correct"
    - path: "src/Portal/Sucrose.Portal/Views/Controls/StoreCard.xaml:157-179"
      issue: "legacy CharacterEllipsis: same whole-character trimming"
  missing:
    - "Expected behaviour matching legacy: no code change; record it in docs/GPUI.md (unless the maintainer wants a different look: fade/clip the end instead of the ellipsis, or two-line descriptions)"
  debug_session: .planning/debug/cjk-ellipsis-cuts-early.md

- gap_id: G-05-14
  truth: "While an update downloads, the tray's progress item follows the percent without the service writing an INFO 'tray menu updated' line at every percent step (05-99 S7: about every 250 ms, about 100 lines in a 25 s download)"
  status: resolved
  resolved_by: 05-100-PLAN.md
  resolved_at: 2026-12-16
  reason: "User reported: Düzeltilsin (Önerilen) (= fix it), answering finding 05-99/4: the tray menu was rewritten and an INFO 'tray menu updated' line logged about every 250 ms during the 25 s update download"
  severity: minor
  test: 14
  root_cause: "The service writes one INFO 'tray menu updated' line for every in-place relabel (refresh_tray, apps/sucrose/src/service.rs:2441-2462), and during a download the update item is relabelled once per new percent: the download callback (apps/sucrose/src/update.rs:773-781) reports every 250 ms (PROGRESS_EVERY, crates/sucrose-http/src/lib.rs:90), each report sets tray_memo.update = TrayUpdate::Progress(percent) (service.rs:4294-4295) and the refresh after every loop event (:5156-5167) relabels Check for Updates to 'Update Progress N%'. The text really changes each time (tray_menu::changes returns no change for equal entries and the platform sets only different texts); the log line lists action names only (tray_menu::actions, tray_menu.rs:321-331), so every line looks the same. 05-99 S7: 72 lines at 250 ms; UAT run: 17 progress lines plus the useful stage and Portal lines. The live percent is a Rust addition (05-UI-SPEC item 11); the legacy tray showed only 'Preparing Update'/'Checking for Updates'."
  artifacts:
    - path: "apps/sucrose/src/service.rs"
      issue: "refresh_tray logs every relabel at INFO (:2441-2462); every progress report updates the tray memo (:4285-4296) and the menu refreshes after every event (:5156-5167)"
    - path: "apps/sucrose/src/update.rs"
      issue: "every 250 ms progress callback is forwarded without a percent filter (:766-783); store_ops.rs:828-845 already filters store installs"
    - path: "apps/sucrose/src/tray_menu.rs"
      issue: "the log names actions only (:321-331), so the changing text never shows"
  missing:
    - "Log a relabel at DEBUG when the only difference is the update item going from Progress(a) to Progress(b), decided in a pure, unit-tested function next to tray_menu::changes; keep INFO for every other relabel and every structure change (Portal register/disconnect, rules, language, AppExit, update stage changes; foundation.rs:135 asserts the language line)"
    - "Optionally add the update state as a field of the line and a percent filter in update.rs like store_ops::progress_sender"
    - "Update the 'Known noise' sentence in the TRAY-02 row of docs/FEATURES.md in the same change"
  debug_session: .planning/debug/tray-menu-log-flood-during-update-download.md

- gap_id: G-05-11a
  truth: "When the update installer cannot show its window or ends early, Sucrose does not stay closed: the installed Sucrose comes back (or the installer takes its silent path), as in the legacy app, where the installer itself stopped the old Sucrose only once it ran"
  status: resolved
  resolved_by: 05-104-PLAN.md
  resolved_at: 2026-12-16
  reason: "User reported: ne yükleme sonrası portal açıldı ne de update penceresi. güncellemeleri denetle dediğimde sucrose kapandı (= neither the Portal nor the Update window opened; when I chose Check for Updates, Sucrose closed). Log: the service exits right after 'update installer started args=--update'; the setup logs 'cannot open the setup window error=Creating DirectX renderer' and ends; no sucrose process afterwards. Maintainer decision on this finding: 'Düzeltilsin (Önerilen)' (= fix it)."
  severity: major
  test: 11
  root_cause: "Two causes together. (1) The service leaves at spawn: update::hand_over (apps/sucrose/src/update.rs:552-593) sends UpdateReport::Exit (:582) as soon as DetachedRunner::start returns Ok, which is only 'the process was created' (spawn_detached(...).map(drop), :185); the service runs Close Applications (service.rs:4517-4553) and exits (:4820-4821) without any sign that the installer runs. (2) The setup never brings Sucrose back when an --update run ends before its swap: --update without -s goes to the window (apps/sucrose-setup/src/main.rs:113-124), the install starts only inside the GPUI build closure (ui/mod.rs:787-788, begin_install :523-525), which gpui-pre calls only after Window::new succeeds; a renderer failure logs 'cannot open the setup window', quits (ui/mod.rs:801-805) and returns exit code 0 (main.rs:124) with nothing installed or started and no silent fallback. The 15 Err returns before the swap in install.rs, the Error page Close/Stop/close paths and the silent EXIT_FAILED path start nothing either; Sucrose is started only after the swap (install.rs:513), in the rollback (:685-687) and by the Done page button. Legacy did it the other way round: Sucrose.Update only started the Bundle (MainWindow.xaml.cs:210, :262), and the Bundle stopped the old Sucrose itself in Window_ContentRendered (Main.xaml.cs:564, TerminateProcess at :572/:576), so a Bundle that could not draw left Sucrose running."
  artifacts:
    - path: "apps/sucrose/src/update.rs"
      issue: "hand_over asks for Exit right after the spawn (:574-582); the test at :1929-1986 locks this in"
    - path: "apps/sucrose/src/service.rs"
      issue: "Update Exit shares the Close Applications branch (:4517-4553), then the service exits (:4820)"
    - path: "apps/sucrose-setup/src/ui/mod.rs"
      issue: "the install depends on the window opening (:787-805, :523-525); Error, Stop and close paths do not restart Sucrose (:586-590, :634-639, :669-674)"
    - path: "apps/sucrose-setup/src/main.rs"
      issue: "no silent fallback for --update, exit code 0 after a window failure (:113-124), no restart after silent-run errors (:26-48); the doc comment at :1 is stale"
    - path: "apps/sucrose-setup/src/install.rs"
      issue: "Sucrose is started only after the swap (:513) and in the rollback (:685)"
    - path: "docs/DECISIONS.md"
      issue: "D-066 (5) describes the current hand-over; docs/FEATURES.md Updates row (155) too"
  missing:
    - "In --update mode the setup starts the intact App\\sucrose.exe again on every end before the swap, and falls back to its silent install engine when its window cannot open; a non-zero exit code when nothing was installed"
    - "The service does not exit at spawn: the setup closes Sucrose at Stage::Closing as the legacy Bundle did (for example a close request over the existing launcher pipe to avoid the 10 s grace), and the service stays if the installer process ends first"
    - "Change the update.rs hand-over test; add a setup test with a fake Host where an --update run that ends before the swap calls start_sucrose; fix D-066 (5), main.rs:1 and the FEATURES Updates row in the same change"
  debug_session: .planning/debug/update-installer-failure-leaves-sucrose-closed.md

- gap_id: G-05-11b
  truth: "When the hardware DirectX renderer cannot be created on one adapter, the Portal, the compact Update window and the setup window still open (next adapter, finally Windows' software rasterizer WARP), as the legacy WPF windows fell back to software rendering; the log names the inner cause, not only 'Creating DirectX renderer'"
  status: resolved
  resolved_by: 05-107-PLAN.md
  resolved_at: 2026-12-16
  reason: "User reported: ne yükleme sonrası portal açıldı ne de update penceresi (= neither the Portal nor the Update window opened), in two fresh Windows Sandbox sessions: every GPUI start got 0x8007000E on the Intel adapter, created a Direct3D 11.1 device on the NVIDIA adapter and then failed with 'Creating DirectX renderer'. Maintainer decision on this finding: 'Yedek çizim + log (Önerilen)' (= fallback rendering plus the inner cause in the log; needs a change in the gpui-pre fork, D-059)."
  severity: major
  test: 11
  root_cause: "Four causes. (1) Environment: in the Windows Sandbox (VGpu Default) D3D11CreateDevice on adapter 0 (Intel UHD) sometimes fails with E_OUTOFMEMORY (every start in both UAT runs; only the first Portal start after each install in 05-99). (2) GPUI then takes adapter 1 (NVIDIA RTX 3050 Laptop, a render-only Optimus GPU under GPU-PV): the device is created but D3D11Renderer::new fails every time (12 of 12 starts that reached NVIDIA failed, 17 of 17 on Intel opened; the 05-99 run had the same failure unnoticed). (3) No fallback in code: gpui-pre-d3d11 0.3.16 (crates.io, Cargo.lock:3207-3210) get_adapter (directx_devices.rs:105-140) accepts the first adapter on which D3D11CreateDevice succeeds, with no swap chain or DirectComposition step in that test; D3D11Session is made once per process (gpui_d3d11.rs:36-44, fork gpui-pre-windows attach_gpu platform.rs:426-452), create_renderer adds 'Creating DirectX renderer' (:51-65), open_window (fork platform.rs:775-787, window.rs:150, :577) does not retry, device-loss recovery re-picks the same adapter (:94-97); WARP (listed last) is reached only when every hardware adapter refuses the device. The only switch, GPUI_DISABLE_DIRECT_COMPOSITION, keeps the adapter and removes WS_EX_NOREDIRECTIONBITMAP (backdrops). (4) Sucrose's six window-open sites log the anyhow error with %error (Display), so only the outer context shows and the failing step and HRESULT are lost. Legacy WPF falls back to software rendering (the Watchdog even forces RenderMode.SoftwareOnly, src/Project/Sucrose.Watchdog/App.xaml.cs:53)."
  artifacts:
    - path: "gpui-pre-d3d11-0.3.16/src/directx_devices.rs"
      issue: "adapter accepted on device creation alone (:105-193); no start index; WARP not forced as last resort"
    - path: "gpui-pre-d3d11-0.3.16/src/gpui_d3d11.rs"
      issue: "one session per process, no next-adapter constructor, recovery re-picks the same adapter (:36-65, :94-97)"
    - path: "gpui-pre-windows (fork rev 6043e558) src/platform.rs, src/window.rs"
      issue: "a renderer error ends window creation with no retry (platform.rs:775-787, window.rs:150, :577); detach_gpu/attach_gpu exist (:426-464); WindowParams is not Clone"
    - path: "apps/sucrose-portal/src/main.rs:244, dialogs/update.rs:728, app/editor.rs:1055, crash_window.rs:445; apps/sucrose-setup/src/ui/mod.rs:803, ui/uninstall.rs:657"
      issue: "log %error (outer context only) instead of the chain"
  missing:
    - "Log the full error chain at the six window-open sites (for example error = %format_args!(\"{error:#}\")), optionally with the adapter name"
    - "Fork gpui-pre-d3d11 as a third crate of Taiizor/gpui-pre with the D-061 pattern (unchanged import commit, then the change, SUCROSE.md, [patch.crates-io] at the same rev, a guard test): devices remember their adapter index, the walk can start at a given index, the session gets a next-adapter constructor that recovery keeps, and WARP is created explicitly when the adapters run out"
    - "In the fork's gpui-pre-windows open_window: when creation fails while no window is open, log a WARN with the chain and the adapter, detach the GPU, attach the next-adapter session and create the window again, down to WARP"
    - "Record a new decision for the third fork crate and measure the cost of a window that opens after the failed adapter (MEASUREMENTS.md)"
  debug_session: .planning/debug/gpui-window-no-renderer-fallback.md

- gap_id: G-05-12
  truth: "The separate 'Sucrose Update' window shows only Minimize and Close in its title bar, like the legacy Update window (TitleBar ShowMaximize=False, ShowMinimize=True, ResizeMode=NoResize); there is no Maximize button"
  status: resolved
  resolved_by: 05-101-PLAN.md
  resolved_at: 2026-12-16
  reason: "User reported: Eskisi gibi yap (Önerilen) (= make it like the legacy window), deciding on the code reading of 05-81's finding after the window could not be drawn in two Sandbox sessions"
  severity: cosmetic
  test: 12
  root_cause: "Diagnosed by the orchestrator from code reading (05-81 finding): the compact window (apps/sucrose-portal/src/dialogs/update.rs window_options, around line 668) sets is_resizable=false and is_minimizable=false, so the OS-level Minimize is gone, while its drawn bar theme::title_bar() (apps/sucrose-portal/src/theme.rs:232, gpui-component 0.13.0 TitleBar) lays out its default window buttons (title_bar.rs around lines 145-170 and 385-396: Minimize, Maximize, Close) and offers only window_controls(visible) to switch all of them on or off. The legacy window had a working Minimize and Close and no Maximize (src/Update/Sucrose.Update/View/MainWindow.xaml: ShowMaximize=False, ShowMinimize=True, ResizeMode=NoResize). Not seen on screen yet."
  artifacts:
    - path: "apps/sucrose-portal/src/dialogs/update.rs"
      issue: "window_options: is_minimizable=false (legacy minimizes) and the shared title bar draws Maximize"
    - path: "apps/sucrose-portal/src/theme.rs"
      issue: "title_bar() has no way to ask for Minimize and Close only"
    - path: "gpui-component-0.13.0/src/title_bar.rs"
      issue: "the button layout comes from the platform's default; window_controls(bool) turns all buttons on or off"
  missing:
    - "The compact Update window draws only Minimize and Close (no Maximize), its Minimize works (is_minimizable true) and it stays not resizable, as the legacy window; a GPUI test checks the bar's buttons"
  debug_session: ""

- gap_id: G-05-18
  truth: "A single click on the uninstaller window's title-bar close mark (X) closes the window, as one click on the setup window's mark does"
  status: resolved
  resolved_by: 261216-moq-PLAN.md
  resolved_at: 2026-12-16
  reason: "User reported: bir kez basınca bir şey olmadı. arka arkaya spam yapınca kapandı (= one click did nothing; it closed after clicking repeatedly)"
  severity: minor
  test: 18
  root_cause: "The close mark was a plain gpui-component Button inside TitleBar's Drag control area, so on Windows the hit test answered HTCAPTION over it and the press arrived as WM_NCLBUTTONDOWN; gpui-pre-windows hands a non-client press that no listener stopped to DefWindowProc, whose caption move handling swallows the release, so the Button never saw its click (the Button only calls prevent_default, it never stops propagation). A fast second press arrives as WM_NCLBUTTONDBLCLK, which starts no move loop on a window that cannot be maximized, so its release got through: it closed after clicking repeatedly. The setup window's mark was the same code. Fixed by title_close_mark (apps/sucrose-setup/src/ui/mod.rs), which stops the left press on the element around the Button; both windows use it. Evidence: setup_title_close_mark_closes_on_one_click and uninstall_title_close_mark_closes_on_one_click failed on their propagate assertion (Window::dispatch_event returned propagate true) before the fix and pass after it; and the maintainer's one-click check on the desktop (the not-installed page of target/debug/sucrose-setup.exe --uninstall with scratch data) answered 'Geçti' (the window closed on one click), the process (PID 32308) had ended and nothing was removed."
  artifacts:
    - path: "apps/sucrose-setup/src/ui/uninstall.rs"
      issue: "title_bar's close mark was a Button that only prevented the default"
    - path: "apps/sucrose-setup/src/ui/mod.rs"
      issue: "the setup window's identical mark; title_close_mark now stops the press"
  missing: []
  debug_session: ""

## Deferred Follow-Ups

- test: 22
  idea: "İkisini de ertele (Önerilen): fill the retention period and deletion procedure in .github/PRIVACY_POLICY.md lines 42-43 before the first signed release (the installer's consent page embeds the file; SignPath Foundation rule)"
  deferred_at: 2026-12-17
- test: 23
  idea: "İkisini de ertele (Önerilen): first tag run of release.yml with --require-signed once the SignPath release certificate exists; record the signature check and the lock screen DLL key parity (T-05-331, WR-14)"
  deferred_at: 2026-12-17

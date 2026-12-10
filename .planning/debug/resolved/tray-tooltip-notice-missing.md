---
status: resolved
trigger: "tray-tooltip-notice-missing: With a service notice pending (the service did not exit cleanly last time), the tray icon tooltip shows no notice line; the Portal banner and its Dismiss work. Found by the maintainer in 05-75 R9 (SVC-05): 'İpucu metni yoktu' (the tooltip text was not there), 2026-12-10."
created: 2026-12-10T16:00:37.453Z
updated: 2026-12-10T17:21:47.269Z
goal: find_and_fix
---

## Current Focus

bug_class: Bohrbug
hypothesis: CONFIRMED, fixed in f5b184ca and verified by the maintainer on screen (2026-12-10, "tamam")
next_action: "none: session resolved and archived; the SVC-05 requirement status stays for /gsd-verify-work"
expected_on_screen:
  before_dismiss: "Sucrose — Animation fixture (gif-anim)… · Sucrose bir sorundan sonra yeniden başlatıldı. Bildirimi okumak için Sucrose'yi açın."
  before_first_frame: "Sucrose Wallpaper Engine · Sucrose bir sorundan sonra yeniden başlatıldı. Bildirimi okumak için Sucrose'yi açın."
  after_dismiss: "Sucrose — Animation fixture (gif-anim) oynatılıyor"

reasoning_checkpoint:
  hypothesis: "The tray tooltip shows no notice line because notices::tooltip_with_notice returns the lead line alone whenever lead + ' · ' + notice > 127 UTF-16 units; the notice translations (34..101 units) leave room only for a lead of 23..90 units, and the R9 Turkish lead was ~85 units"
  confirming_evidence:
    - "RED test service::tests::the_r9_tooltip_in_turkish_carries_the_service_notice on HEAD: tray_tooltip returned exactly 'Sucrose — duvar kağıdı yok: The folder of the selected theme gif-anim does not exist.' with the service notice pending (Notices::new(Some(ServiceNotice)))"
    - "R9 log: notice pending before the tray was built, language tr, status = the no-wallpaper line with the gate's English sentence; arithmetic ~85 + 3 + 85 = ~173 > 127"
    - "per-language arithmetic: pl notice 101 leaves 23 units, less than even 'Sucrose Wallpaper Engine' (24)"
  falsification_test: "if the R9 test still fails after tooltip_with_notice keeps the notice whole, the cause is elsewhere (thread-local SHOWN not set on this thread, or tray_tooltip not called with the notice)"
  fix_rationale: "the drop branch is the cause; giving the notice its room (cutting the status line, which holds free text up to 127 units, or cutting the notice after a short whole rule line, as UI-SPEC row 426 says) removes the only path that loses it"
  blind_spots: "the on-screen rendering of a 127-unit tooltip with an ellipsis mid-line (maintainer eye check); RTL (ar/he) visual order of the joined line is not covered by a test"
  candidate_causes:
    - "code: tooltip_with_notice drop rule (confirmed)"
    - "data/config: notice translations too long for the 127-unit budget (contributing; not changed, the copy is the maintainer's)"
    - "environment: Windows tooltip not shown / NIF flags (eliminated by 04-71 P2 and tray-icon source)"
  and_gate: "yes, two conditions together: the drop rule AND a lead line longer than 124 - notice units (true in every real state for most languages). Fixing the drop rule alone removes the failure for every lead length"

## Symptoms

- expected: while a service notice is pending, hovering the tray icon shows the tooltip with the service-notice line (05-62: tray tooltip + Portal banner); after Dismiss the line goes away
- actual: the maintainer hovered the tray icon and saw no notice line in the tooltip; the log had `service notice pending` once (report_saved=false), the Portal banner showed and `notice dismissed kind=Service` was logged
- errors: none in the logs (target/round-d-logs/Service.2026-12-10.log); the 05-75 checks.py R9 passed on the log
- started: 05-62 (service and renderer notices, tray tooltip); first seen on screen in the 05-75 maintainer run R9 at 2026-12-10T15:30:54Z (05-62 SUMMARY: the tray tooltip was never seen on screen before)
- reproduction: scratch data with the tray visible; leave the scratch `ServiceRunning` marker so the next service start raises the service notice (05-75 runbook r8/r9 scripts in target/round-d-probe/runbook); start the release service; hover the tray icon and read the tooltip

## Eliminated

- hypothesis: "the Windows tray never shows the tooltip at all (tray-icon missing NIF_SHOWTIP / not refreshed)"
  evidence: "tray-icon 0.26.1 sets NIF_TIP on NIM_ADD and NIM_MODIFY and copies up to 128 units; the maintainer saw the rule tooltip 'Paused: Focus Mode' on screen in 04-71 P2 (passed)"
  timestamp: 2026-12-10T17:01:12.989Z
- hypothesis: "the tray is built before the notice is known, or on another thread than the notices thread-local (SHOWN)"
  evidence: "service::run calls Marker::begin + Notices::new (line ~2531) before build_tray (line ~2650) on the same loop thread; log order 15:30:55.299549 'service notice pending' before 15:30:55.317 'tray menu built'; create_tray -> tray_tooltip reads notices::shown_line() at build time"
  timestamp: 2026-12-10T17:01:12.989Z
- hypothesis: "the OS / tray-icon crate cuts the appended line at 128 units (the 05-75 SUMMARY guess)"
  evidence: "the cut never reaches the OS: Tray::new/set_tooltip receive at most 127 units because tooltip_with_notice already returned the lead line alone; the cut is the app's own deliberate drop"
  timestamp: 2026-12-10T17:01:12.989Z

## Evidence

- timestamp: 2026-12-10T17:01:12.989Z
  checked: "apps/sucrose/src/notices.rs tooltip_with_notice; service.rs tray_tooltip/create_tray/show_tray and the end-of-pass refresh (line ~4688)"
  found: "tray_tooltip(status, rule) = tooltip_with_notice(base, shown_line()); tooltip_with_notice returns base alone when truncate_tooltip(base + ' · ' + notice) != joined, i.e. when the joined text passes 127 UTF-16 units. The base is the rule line (Paused/Closed) OR the status line (Playing <title>, No wallpaper: <reason>, Failed: <reason> <hint>, RendererStopped...), each itself up to 127 units"
  implication: "the notice line is shown only when the lead line is short; long status lines always win"
- timestamp: 2026-12-10T17:01:12.989Z
  checked: "UTF-16 length of Portal.TrayIcon.ServiceNotice in all 25 apps/sucrose/locales/service.*.yml"
  found: "pl 101, el 96, de 92, id 88, tr 85, ru 82, ro 81, nl 80, uk 80, sv 79, cs 78, hi 77, da/it/ms/nb/pt 75, fr 71, es 70, en 67, he 65, ar 64, ko 48, ja 47, zh 34. Room left for the lead line = 124 - notice: pl 23 (less than 'Sucrose Wallpaper Engine' = 24, so in Polish the notice can never show), tr 39 ('Sucrose — <title> oynatılıyor' fits only titles <= 17 chars)"
  implication: "in most languages the notice is dropped in every normal state (playing any real title, any no-wallpaper or failure reason)"
- timestamp: 2026-12-10T17:01:12.989Z
  checked: "target/round-d-logs/Service.2026-12-10.log R9 run (pid 13940, 15:30:55Z)"
  found: "service notice pending report_saved=false; service language applied code=tr; tray module started; status 'Sucrose — no wallpaper: The folder of the selected theme gif-anim does not exist.' (the gate sentence has no key, it stays English in the Turkish tooltip): Turkish lead 'Sucrose — duvar kağıdı yok: The folder of the selected theme gif-anim does not exist.' ~85 units + 3 + 85 = ~173 > 127"
  implication: "R9 is exactly the drop branch of tooltip_with_notice; the maintainer saw the status line alone"
- timestamp: 2026-12-10T17:01:12.989Z
  checked: "05-UI-SPEC Copywriting row (line 426, maintainer 2026-12-03) vs Layout text (line 615) vs FEATURES row"
  found: "row 426: notice 'shown after the rule line, cut first when the tooltip would pass 127 UTF-16 units'; line 615: 'the line is dropped before the rule is cut'; the spec only speaks of the rule line (Paused/Closed), the code applies the drop to the status line too. Legacy C# TrayIconManager.Start set TrayIcon.Text = Launcher.TrayText only (no status, no notice: D-31 notices are new behaviour)"
  implication: "no legacy order to keep; the rule-line-stays-whole intent is the spec's, the status line is not protected by it"

- timestamp: 2026-12-10T17:02:19.491Z
  checked: "RED test service::tests::the_r9_tooltip_in_turkish_carries_the_service_notice on HEAD 0d9001d7 (target/vlog/ttn-red.log)"
  found: "FAILED: tooltip = 'Sucrose — duvar kağıdı yok: The folder of the selected theme gif-anim does not exist.' (no notice line)"
  implication: "reproduces R9 deterministically in a unit test"
- timestamp: 2026-12-10T17:02:19.491Z
  checked: "rule line (Paused/Closed x 15 conditions) + ' · ' + service notice per language"
  found: "fits whole in 23 languages; el (worst rule 44, notice 96) and pl (worst rule 37, notice 101) leave 80 and 87 units for the notice"
  implication: "with the rule kept whole, the notice is cut by at most ~16 units in el/pl only; deliberate and testable"

- timestamp: 2026-12-10T17:16:25.611Z
  checked: "fix f5b184ca: notices::tooltip_with_notice(Lead::Rule | Lead::Status, notice); service::tray_tooltip passes the rule or the status"
  found: "GREEN: the R9 test, the every-language test (25 languages x {service, renderer} notice x 5 status lines + 15 rules x {Pause, Close}), notices boundary tests; revert-and-reconfirm and 3 manual mutants all killed; cargo fmt --check, clippy -D warnings and cargo test --workspace pass"
  implication: "the notice line is whole beside every status line in every shipped language; beside a rule it is whole except el/pl (cut <= 1/4 with an ellipsis)"

- timestamp: 2026-12-10T17:21:47.269Z
  checked: "maintainer on-screen check (orchestrator run 2026-12-10, release build of f5b184ca at HEAD f5b184ca, scratch target/ttn-check, SUCROSE_LOG=info, Turkish)"
  found: "17:17:44Z service --no-portal pid 19412: 'service notice pending report_saved=false', 'service language applied code=\"tr\" source=settings', 'module started name=\"tray\"'; 17:17:47Z status 'Sucrose — playing Animation fixture (gif-anim)'; 17:17:56Z Portal pid 38236 registered. The maintainer hovered the tray icon (expected 'Sucrose — Animation fixture (gif-anim)… · Sucrose bir sorundan sonra yeniden başlatıldı. Bildirimi okumak için Sucrose'yi açın.'), clicked Bildirimi Kapat on the Portal banner, hovered again (expected 'Sucrose — Animation fixture (gif-anim) oynatılıyor') and answered 'tamam'. 17:19:16Z 'notice dismissed kind=Service kind=Service'. Portal 38236 and service 19412 stopped by PID (taskkill /F); renderer 40280 had already exited; no sucrose process left"
  implication: "the notice line reaches the tray tooltip on screen beside a real playing status line (the lead is cut, the notice is whole) and goes away after Dismiss; the R9 symptom is gone"

## Resolution

root_cause: "notices::tooltip_with_notice dropped the notice line whenever lead line + ' · ' + notice passed the 127 UTF-16 units of NOTIFYICONDATAW::szTip (AND-gate: the drop rule AND notice translations of 34..101 units, which leave 23..90 units for the lead, less than nearly every real status line: R9's Turkish no-wallpaper line was ~85 units). The OS never cut anything; the service never sent the line"
fix: "f5b184ca: tooltip_with_notice takes a Lead. Rule line (Paused/Closed): stays whole, the notice line is cut with '…' when both do not fit (05-UI-SPEC copywriting row: the notice is cut first; dropped only when not one character fits). Status line: cut with '…' so the notice line is always whole. docs/FEATURES.md service-notice row updated (behavior + the R9 finding fixed); 05-UI-SPEC layout line 615 still says 'dropped' (the copywriting row 426 says 'cut first') - FEATURES is the record of the change"
verification:
  target_test: { result: pass, test: "service::tests::the_r9_tooltip_in_turkish_carries_the_service_notice (RED on 0d9001d7: tooltip was the status line alone)" }
  mutation_check: { result: pass, reason_if_skipped: "no cargo-mutants/Stryker; 3 manual mutants at the fix site instead", mutant_killed: "revert_to_drop (4 tests fail), off_by_one_cut used>=room (3 fail), status_drops_notice (3 fail); logs target/vlog/ttn-mut-*.log" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "the diff removes only the drop branch the RCA names and adds the two give-way branches" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace (all ok, target/vlog/ttn-test.log)", "cargo clippy --workspace --all-targets -D warnings", "cargo fmt --check"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  oracle_type: specified (05-UI-SPEC copywriting row 426 + the 127-unit szTip limit) with boundary neighbours 126/127/128 and the smallest room (one char + ellipsis)
  guardrail_verdict: accepted
  human_verify: { result: passed, by: maintainer, date: 2026-12-10, answer: "tamam", run: "release build of f5b184ca, scratch target/ttn-check, Turkish, service notice pending, tooltip with the notice line seen before Bildirimi Kapat and without it after, notice dismissed logged, Portal and service stopped by PID" }
proves: "SVC-05 R9 tooltip cell can be re-run with the maintainer; requirement status is left to /gsd-verify-work"
test_names: "the plan-listed name notices::tests::the_tooltip_keeps_the_rule_first_and_drops_the_notice_before_cutting_the_rule is kept (05-62/05-75 lists) with the new rule-branch body; new: notices::tests::a_status_line_gives_way_so_the_notice_line_is_whole, service::tests::the_r9_tooltip_in_turkish_carries_the_service_notice, service::tests::the_notice_line_reaches_the_tray_tooltip_in_every_language"
files_changed: [apps/sucrose/src/notices.rs, apps/sucrose/src/service.rs, docs/FEATURES.md]
follow_ups:
  - "observation only, not fixed in this session: the service log line 'notice dismissed kind=Service kind=Service' repeats the kind (apps/sucrose/src/notices.rs line 187 logs it as a field, kind = ?kind, and again inside the message, kind={kind:?})"
  - "05-UI-SPEC layout line 615 still says the notice line is 'dropped'; the copywriting row 426 and docs/FEATURES.md say it is cut first (FEATURES is the record of the change)"

## Prevention

five_whys:
  - "Why no notice line? tooltip_with_notice returned the lead line alone. Why? It dropped the notice whenever lead + ' · ' + notice passed 127 UTF-16 units. Why in R9? The Turkish lead (the no-wallpaper line with the gate's English reason, ~85 units) plus the Turkish notice (85 units) is ~173. Why a drop for the status line? 05-UI-SPEC spoke of the short rule line (Paused/Closed) only; the code applied the same drop to the free-text status line."
  - "Branch (data): the notice translations are 34..101 units, so the lead keeps 23..90 units; in Polish not even 'Sucrose Wallpaper Engine' (24) fits, so the notice could never show there."
why_not_caught: "the 05-62 unit test the_tooltip_keeps_the_rule_first_and_drops_the_notice_before_cutting_the_rule pinned the drop as intended behaviour with synthetic strings ('r' x 100 + 'n' x 40 gives the rule alone); no test joined a real status line with the shipped translations; the 05-75 checks.py R9 read only the log ('service notice pending'), which proves the notice exists, not what the tray was given; the tooltip was first seen on screen in 05-75 R9"
recurrence_guard: "apps/sucrose/src/service.rs service::tests::the_r9_tooltip_in_turkish_carries_the_service_notice and service::tests::the_notice_line_reaches_the_tray_tooltip_in_every_language (25 languages x {service, renderer} notice x 5 status lines + 15 rules x {Pause, Close}); apps/sucrose/src/notices.rs notices::tests::a_status_line_gives_way_so_the_notice_line_is_whole and the rewritten notices::tests::the_tooltip_keeps_the_rule_first_and_drops_the_notice_before_cutting_the_rule; three hand mutants killed; KB pattern in the knowledge-base entry"

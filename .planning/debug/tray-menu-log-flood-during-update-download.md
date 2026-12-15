---
status: diagnosed
trigger: "tray-menu-log-flood-during-update-download: While an update downloads, the tray's progress item follows the percent without the service writing an INFO \"tray menu updated\" line at every percent step (05-99 S7: about every 250 ms, about 100 lines in a 25 s download)."
created: 2026-12-15T20:40:36.870Z
updated: 2026-12-15T20:44:12.609Z
---

## Current Focus

bug_class: Bohrbug (deterministic: every download produces one INFO line per distinct percent seen at the 250 ms report cadence)
known_pattern_candidate: none (knowledge-base.md has no tray-log or progress-log entry; nearest is tray-tooltip-notice-missing, unrelated)
hypothesis: CONFIRMED. refresh_tray (apps/sucrose/src/service.rs:2441-2462) logs every MenuChange::Relabel at INFO with no regard to what changed; during a download every UpdateReport::State (4 per second, sucrose-http PROGRESS_EVERY) sets tray_memo.update to a new TrayUpdate::Progress(percent) (service.rs:4294-4295), and the refresh that runs after every loop event (service.rs:5156-5167) relabels the Check for Updates item and logs one INFO line per distinct percent.
test: done (code trace + timing of both Sandbox logs + byte-rate arithmetic)
expecting: -
next_action: none in this session (goal find_root_cause_only); hand the fix direction to /gsd-plan-phase --gaps (G-05-14)

reasoning_checkpoint:
  hypothesis: "Each 'tray menu updated' line during a download is a real relabel of the Check for Updates item from 'Update Progress N%' to 'Update Progress M%'; it is logged at INFO because refresh_tray logs every Relabel at INFO, and it happens once per distinct percent because the update thread reports progress every 250 ms and the tray memo takes every report."
  confirming_evidence:
    - "service.rs:2447 returns before logging when the entries are equal (MenuChange::Same), so a line is only written when a label or flag actually changed; the platform only calls set_text when the text differs (crates/sucrose-platform/src/os_windows/tray.rs:231-236)"
    - "S7 log (out/7): 72 lines from 19:02:05.162Z to 19:02:25.558Z, intervals 250-254 ms; the package is 347 MB held to 20 MB/s (docs/MEASUREMENTS.md M2), so one 250 ms step is about 5 MB = 1.44 percent: every report is a new percent, predicted about 70 lines, observed 72 including the stage lines"
    - "UAT log (out-uat): download 20:07:32.01Z to 20:07:36.68Z (about 4.7 s, about 75 MB/s), one step is about 5.4 percent, predicted about 18 progress lines, observed 18 (20:07:32.271Z .. 20:07:36.528Z plus the final 100 percent at 36.677Z), the rest being Checking (31.998Z), Found=0% (32.005Z), Update window registered (32.065Z, Open/Settings disabled), Portal disconnected (36.526Z), Preparing (36.681Z)"
  falsification_test: "A line during a download with identical entries (would need refresh_tray to skip its Same check) or an interval shorter than 250 ms between progress lines; neither occurs in either log or in the code"
  fix_rationale: "Not applied (diagnose only). The noise is the INFO level of a progress-only relabel; lowering that one case to DEBUG removes the flood at any download speed, while throttling alone leaves up to ~100 lines on a slow download (one per percent)"
  blind_spots: "Not run: a unit test of the line count (no product or test changes allowed in this session); the label text itself is not in the log, so that the item showed the percent rests on the maintainer's 05-99 S7 answer"
  candidate_causes:
    - "code: refresh_tray logs every Relabel at INFO (service.rs:2453-2457) - CONFIRMED"
    - "code: the update path forwards every 250 ms report without a percent filter (update.rs:773-781, unlike store_ops.rs:828-845) - contributes rate on slow downloads only, not the INFO level"
    - "config/environment: a raised log level in the Sandbox - ELIMINATED (the line is tracing::info!, the default level)"
    - "data: the downloader reporting faster than 250 ms - ELIMINATED (intervals 250-254 ms, PROGRESS_EVERY = 250 ms)"
  and_gate: "yes, two conditions together: (a) a live percent label that changes up to 100 times a download (a Round E addition; the legacy tray had none) AND (b) refresh_tray's single INFO level for every relabel, whose items field names actions only (so 100 identical-looking lines). Removing (b) for progress-only relabels is enough; (a) is wanted behaviour (UI-SPEC item 11)"

## Symptoms

expected: While an update downloads, the tray's progress item (TRAY-02, "Update Progress" with the percent) follows the download, without the service rewriting the menu and logging an INFO line at every step.
actual: The tray menu was rewritten and an INFO "tray menu updated" line logged about every 250 ms during the 25 s update download, about 100 lines (05-99 finding 4; maintainer answered "Düzeltilsin (Önerilen)" = fix it).
errors: Service log (target/sandbox/round-e/out-uat/now/Log/Service.2026-12-15.log, 20:07:31.998Z to 20:07:36.681Z; target/sandbox/round-e/out/7/Log for the 05-99 S7 run): "INFO sucrose::service: tray menu updated locale=\"tr\" items=[Open, Settings, CreateLogFile, ReportIssue, CheckForUpdates, Exit]" every 250 ms, plus two lines 6 ms apart at the start of the check.
reproduction: Test 14 in UAT (05-UAT.md, gap G-05-14).
started: Discovered in the 05-99 run, recorded during Round E UAT on 2026-12-15.

## Eliminated

- hypothesis: The same label is rebuilt and logged every 250 ms (a Same change not detected)
  evidence: refresh_tray returns on MenuChange::Same before logging (service.rs:2446-2449); tray_menu::changes returns Same for equal entries (tray_menu.rs:333-341); the platform sets a text only when it differs (os_windows/tray.rs:231-236). At the measured byte rates each 250 ms report is a new percent (S7 about 1.44 %, UAT about 5.4 % per report), so every line is a real change of the percent.
  timestamp: 2026-12-15T20:44:12.609Z

- hypothesis: A raised log level (config/environment) makes the Sandbox log noisy
  evidence: the line is tracing::info! (service.rs:2456), written at the default level; the Sandbox ran without SUCROSE_LOG overrides for the service.
  timestamp: 2026-12-15T20:44:12.609Z

- hypothesis: The downloader reports progress more often than intended
  evidence: intervals between progress lines are 250-254 ms in both logs; sucrose-http PROGRESS_EVERY = 250 ms (crates/sucrose-http/src/lib.rs:90, used at :811 and :993).
  timestamp: 2026-12-15T20:44:12.609Z

## Evidence

- timestamp: 2026-12-15T20:44:12.609Z
  checked: knowledge base (.planning/debug/knowledge-base.md) for tray / log flood / progress patterns
  found: no matching entry (tray-tooltip-notice-missing is about the tooltip budget)
  implication: no known-pattern candidate

- timestamp: 2026-12-15T20:44:12.609Z
  checked: apps/sucrose/src/service.rs:2441-2462 refresh_tray
  found: builds entries from the state, returns on MenuChange::Same, otherwise applies and logs "tray menu built" (Rebuild) or "tray menu updated" (Relabel) at INFO with items = tray_menu::actions(&entries)
  implication: every relabel, whatever caused it, writes one INFO line

- timestamp: 2026-12-15T20:44:12.609Z
  checked: apps/sucrose/src/tray_menu.rs:321-331 actions, 202 and 227-238 update_entry, 73-89 TrayUpdate::of
  found: the log field lists TrayAction names only (Open, Settings, CreateLogFile, ReportIssue, CheckForUpdates, Exit), never texts; the progress item IS in the list as CheckForUpdates, relabelled to Launcher.UpdateText.Progress with the percent (Progress(u8) from done*100/total)
  implication: all ~100 lines look identical because the only thing that changes (the label text) is not logged

- timestamp: 2026-12-15T20:44:12.609Z
  checked: progress path: apps/sucrose/src/update.rs:766-783 (download_resumable callback reports UpdateReport::State(Downloading, done, total) on every call), crates/sucrose-http/src/lib.rs:90 PROGRESS_EVERY = 250 ms (:811 stream_to, :993 paced path), service.rs:4285-4296 (Event::Update State sets tray_memo.update = TrayUpdate::of(view) and forwards to the Portal), service.rs:5156-5167 (tray_state + refresh_tray after every loop event)
  found: up to 4 state reports a second reach the loop; each sets the tray memo; the next refresh relabels when the percent differs
  implication: the INFO line rate is min(4 Hz, rate of percent change); per download at most ~101 percent lines plus the stage lines (Checking, Found 0 %, Preparing, Idle)

- timestamp: 2026-12-15T20:44:12.609Z
  checked: target/sandbox/round-e/out/7/Log/Service.2026-12-15.log (05-99 S7)
  found: 72 "tray menu updated" lines between 19:02:05.162Z (Checking, after "update check already running") and 19:02:25.558Z; gaps 250-254 ms for most of the download, a few longer gaps (1377, 1025, 816, 842 ms) at the end where no new percent or no report came; package 347 MB at the 20 MB/s limit (docs/MEASUREMENTS.md M2) = about 1.44 % per 250 ms
  implication: one line per report because each report is a new percent; the count follows the download size and speed, capped by 100 percent steps

- timestamp: 2026-12-15T20:44:12.609Z
  checked: target/sandbox/round-e/out-uat/now/Log/Service.2026-12-15.log (UAT test 14)
  found: 23 lines in the check: 31.998Z Checking, 32.005Z Found (Progress 0; the two lines 6 ms apart), 32.065Z right after "portal registered pid=2484" (the Update window registers: main_window_open() true, portal_link.rs:197-199, Open/Settings flags change), 18 progress lines 32.271Z..36.528Z at 250 ms plus 36.677Z (the final 100 % from stream end), 36.526Z right after "the portal disconnected" (flags back), 36.681Z Verifying = Preparing
  implication: the flood is the progress relabels; the start and end lines are useful stage/Portal lines that a fix must keep at INFO

- timestamp: 2026-12-15T20:44:12.609Z
  checked: other relabel/rebuild triggers in normal use (TrayState fields, tray_menu.rs:39-55; foundation.rs:135)
  found: Portal register/disconnect (Open/Settings enabled), performance rule pause/close ("(Paused)"/"(Closed)"), language change (tests/foundation.rs:135 a_culture_change_relabels_the_tray_within_a_second asserts the INFO line 'tray menu updated locale="de"'), General.AppExit (exit label), Open Wallpaper/Change Wallpaper/Customize/running wallpapers (Rebuild, "tray menu built"), and the update stage changes Idle/Checking/Progress(0)/Preparing/Idle
  implication: all of these are rare, user-meaningful and relied on by tests and checkpoints (05-18 used 'tray menu updated locale="ar"'); only the Progress(a) -> Progress(b) relabel is high-rate

- timestamp: 2026-12-15T20:44:12.609Z
  checked: legacy src/Shared/Sucrose.Shared.Launcher/Manager/TrayIconManager.cs:318-342, 364-372, 387-396 and the locale files
  found: the legacy menu is built on each right click (MouseClick -> Initialize -> Show) and cleared on close; while Sucrose.Update runs it shows "Preparing Update" (UpdateText.Done, when Update.State) or "Checking for Updates" (UpdateText.Check), both disabled; the key Launcher.UpdateText.Progress exists (Launcher.EN.xaml:45 "Update Progress {0}") but no C# code reads it
  implication: the live percent in the tray is a Rust addition (05-UI-SPEC line 602, item 11); legacy had no live relabel and so no such noise; keeping the percent is not a parity question

- timestamp: 2026-12-15T20:44:12.609Z
  checked: apps/sucrose/src/store_ops.rs:828-845 progress_sender
  found: the store install path already filters progress: it sends only when the percent changed and 250 ms passed
  implication: a percent filter in update.rs is a ready pattern but would not reduce the line count where each report is already a new percent (both Sandbox runs); it only removes no-op events on slow downloads

## Resolution

root_cause: refresh_tray (apps/sucrose/src/service.rs:2441-2462) writes an INFO "tray menu updated" line for every MenuChange::Relabel, and during an update download the Check for Updates item is relabelled once per distinct percent: every UpdateReport::State from the download callback (apps/sucrose/src/update.rs:773-781, every 250 ms by crates/sucrose-http/src/lib.rs:90 PROGRESS_EVERY) sets tray_memo.update = TrayUpdate::Progress(percent) (service.rs:4294-4295), and the refresh after every loop event (service.rs:5156-5167) relabels it. With the 347 MB package at 20 MB/s (S7) or about 75 MB/s (UAT) each 250 ms report is a new percent, hence one INFO line every 250 ms (72 lines in S7, 18 in the UAT run), and at most about 100 per download at any speed. The line names actions only (tray_menu::actions, tray_menu.rs:321-331), so the changing text is invisible and every line looks the same. AND-gate: the live percent label (a Round E addition the legacy tray never had) together with a single INFO level for every relabel.
fix: (not applied, diagnose-only) Suggested smallest change: in refresh_tray, log a relabel whose only difference is the update item moving from Progress(a) to Progress(b) at DEBUG (with the update state as a field, e.g. update = ?state.update), keep INFO for every other relabel and rebuild (stage changes Idle/Checking/Progress(0)/Preparing/Idle, Portal, rule, language, AppExit). Implement it as a pure decision next to tray_menu::changes (e.g. remember the TrayUpdate the shown menu was built with in TrayMemo and treat Relabel with old and new both Progress(_) and the other entries equal as progress-only), unit-tested. A throttle is not needed for the log; a percent filter in update.rs like store_ops::progress_sender is optional (fewer loop/Portal events on slow downloads) and does not keep the line count down by itself.
verification:
files_changed: []

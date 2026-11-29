---
status: resolved
trigger: "S4 (04-71): enerji tasarrufu açıkken Battery Saver kuralı hiç tetiklenmiyor, servis her zaman saver=false okuyor — ayrıntılar 04-71-SUMMARY.md'de"
created: 2026-11-29T20:45:41.473Z
updated: 2026-11-29T21:49:00.000Z
---

## Current Focus
<!-- OVERWRITE on each update - always reflects NOW -->

bug_class: Bohrbug (deterministic: the rule input never changes; no timing involved)
hypothesis: CONFIRMED H1 and FIXED - on Windows 11 build 26300 the Quick Settings Energy Saver never sets GetSystemPowerStatus.SystemStatusFlag (nor GUID_POWER_SAVING_STATUS nor WinRT PowerManager.EnergySaverStatus); it is visible in GUID_ENERGY_SAVER_STATUS and in the legacy EnergySaverState registry value; the rule now reads flag OR EnergySaverState == 1
test: done - maintainer toggle on the fixed release build passed (paused on, resumed off)
expecting: n/a (resolved)
next_action: none - session resolved (fix 7c9018ed); PERF-08 and the 04-71 SUMMARY stay for the re-check plan
reasoning_checkpoint:
  hypothesis: "The Battery saver rule never fires because PowerSample.saver_on comes only from GetSystemPowerStatus.SystemStatusFlag, which Windows 11 26H2 (build 26300) leaves at 0 when the Energy Saver is turned on from Quick Settings; the state is only in GUID_ENERGY_SAVER_STATUS and the EnergySaverState registry value (1 on / 2 off)"
  confirming_evidence:
    - "probe-run.log (150 s, 9 toggles on AC at 100 %): reg went 2->1->2 and es 0->1->0 in the same second at every toggle (t=13,16,19,23,36,46,128,148); ssf stayed 0, ps stayed 0/1 call, winrt stayed Disabled(0) the whole run"
    - "Round D Service log: every power sampled line in the armed windows had saver=false, has_battery=true; governor.rs:471 gates BatterySaver on has_battery && saver_on, so only saver_on fails"
    - "power.rs from_raw: saver_on = system_status_flag == 1, the only saver input of the rule; the legacy rule (Performance.cs:671, Condition.cs:673) acted on EnergySaverType from GetEnergySaverState, the EnergySaverState registry value"
  falsification_test: "With the fix, a run where EnergySaverState reads 1 but the service still logs saver=false, or the rule does not pause with saver=true logged, would prove the source is not the (only) cause"
  fix_rationale: "The rule's saver input becomes SystemStatusFlag == 1 OR EnergySaverState == 1: the registry value is the legacy rule's own source and follows the Energy Saver at the same 1 s resolution as GUID_ENERGY_SAVER_STATUS; keeping the flag covers battery saver on builds that set it. The registry read is one RegGetValueW per 1 s sample, only while a Battery rule is armed (the worker already wakes every second), so no notification thread, callback or new unsafe lifetime is needed (D-008, D-011)"
  blind_spots: "Only build 26300 in Standard mode on AC was observed; High savings and battery operation were not probed (the flag may also be set there, which the OR covers); older Windows 10/11 builds may not write EnergySaverState (the OR keeps the flag); the registry value is undocumented and could change in a later build (GUID_ENERGY_SAVER_STATUS is the documented successor)"
  candidate_causes:
    - "code: the rule reads SystemStatusFlag, which tracks the old battery saver only (CONFIRMED)"
    - "environment: Energy Saver not really on during S4 (ELIMINATED by the probe: the toggle works on AC and every source but the flag-based ones followed it)"
    - "data/OS: Windows 11 24H2+ Energy Saver is a different feature from the old Battery Saver and has its own notification (part of the confirmed cause)"
  and_gate: "no: one condition (the flag-only source) explains the symptom on AC and on battery; the OS change is the reason that source is blind, not a second independent cause"
tdd_checkpoint: null

## Symptoms
<!-- Written during gathering, then immutable -->

expected: with "Battery Saver" (BatterySaverPerformance) = Pause, turning on Energy Saver from the Windows 11 quick settings pauses the wallpaper (tray/banner "Paused: Battery Saver") and turning it off resumes it, as the legacy C# Backgroundog does (src/Project/Sucrose.Backgroundog/Helper/Performance.cs BatterySaverPerformance, Condition.cs BatterySaverCondition)
actual: in 04-71 step S4 the maintainer turned Energy Saver on both on battery and on AC; the wallpaper never paused. The Service log has no BatterySaver rule line; per 04-71-SUMMARY every "power sampled" line says saver=false. Maintainer's words: "s4 battery saver pildeyken de fişteyken de açtım fakat duraklamadı duvar kağıdı"
errors: none
reproduction: on the maintainer's Windows 11 laptop set Performance > "Battery Saver" = Pause, turn on Energy Saver in the quick settings (unplug first if it is greyed out), watch the wallpaper and the Service log
started: since 04-62, which reads the saver state from the GetSystemPowerStatus SystemStatusFlag (crates/sucrose-sysinfo/src/power.rs) instead of the legacy EnergySaverState registry value; it has never worked on this machine. Note: the copied Service log in target/round-d-logs/Service.2026-11-29.log contains no "power sampled" line at all, so the SUMMARY's saver=false claim must be checked against the real S-part log

## Eliminated

- hypothesis: H2 - Energy Saver was not really on during the armed S4 windows (greyed toggle / maintainer timing)
  evidence: probe-run.log 00:24:41-00:27:11 local - the maintainer toggled Energy Saver 9 times on AC at 100 %; GUID_ENERGY_SAVER_STATUS and EnergySaverState followed every toggle, so the toggle works on AC on this machine and the sources did change; only SystemStatusFlag, GUID_POWER_SAVING_STATUS and WinRT EnergySaverStatus stayed off
  timestamp: 2026-11-29T21:30:39.000Z

## Evidence

- timestamp: 2026-11-29T20:50:11.412Z
  checked: target/round-d-logs/Service.2026-11-29.log (593 lines, 18:57:07Z to 19:47:20Z) for "power sampled" and BatterySaver
  found: the copy does contain "power sampled" lines (lines 529-573; the orchestrator note that it has none is wrong). BatterySaver was armed 19:37:10-19:38:07Z and 19:38:09-19:38:49Z; the samples in those windows are ac=true then ac=false, percent 97..95, battery=true, saver=false every time; no line ever has saver=true; no "rule active condition=BatterySaver" line
  implication: the S4 window is covered by the copy; the rule input (saver_on) stayed false while the maintainer says Energy Saver was on, on battery and on AC. has_battery is true, so the governor's has_battery && saver_on gate fails only on saver_on

- timestamp: 2026-11-29T20:50:11.412Z
  checked: code path crates/sucrose-sysinfo/src/power.rs (PowerStatus::from_raw saver_on = SystemStatusFlag == 1), apps/sucrose/src/signals.rs power_sample/pack_power, apps/sucrose/src/governor.rs:471 (BatterySaver = has_battery && saver_on)
  found: the only saver source of the rule is GetSystemPowerStatus.SystemStatusFlag; the EnergySaverState registry value is read only for the Battery payload (EnergySaverType). Legacy Backgroundog Performance.cs:671 / Condition.cs:673 act on BatteryData.EnergySaverType == On, filled from Skylark SWUPR.GetEnergySaverState() (Specification.cs:340), which FEATURES.md (04-62) records as the EnergySaverState registry value (1 On, 2 Off)
  implication: the Rust rule reads a different source than the legacy rule (recorded behavior change of 04-62)

- timestamp: 2026-11-29T20:50:11.412Z
  checked: the maintainer's OS (reg query CurrentVersion) and HKLM\SYSTEM\CurrentControlSet\Control\Power (reg query, read-only)
  found: Windows 11 26H2, build 26300 (UBR 0x26f6); EnergySaverState REG_DWORD = 2 now (Energy Saver presumably off)
  implication: the legacy registry value exists on this machine; whether it turns 1 with Energy Saver on is unknown yet

- timestamp: 2026-11-29T20:50:11.412Z
  checked: Microsoft docs (MicrosoftDocs/win32 power-setting-guids.md, sdk-api SYSTEM_POWER_STATUS, Windows-classic-samples PowerSettingRegisterNotification) and community reports
  found: SystemStatusFlag is documented as the *battery saver* status (GUID_POWER_SAVING_STATUS). Windows 11 26100+ has a three-state Energy Saver with its own notification GUID_ENERGY_SAVER_STATUS (550E8400-E29B-41D4-A716-446655440000, DWORD ENERGY_SAVER_OFF 0 / STANDARD 1 / HIGH_SAVINGS 2); Microsoft's sample says toggling Energy Saver in Quick Settings or Settings fires it. Community reports (WindowsAppSDK issue 6483, a Q&A thread) say SystemStatusFlag and PowerManager.EnergySaverStatus stay 0/Off in Standard mode and report on only in High savings. windows 0.62.2 has no GUID_ENERGY_SAVER_STATUS constant (it has GUID_POWER_SAVING_STATUS, PowerSettingRegisterNotification, PowerRegisterForEffectivePowerModeNotifications)
  implication: strong candidate: on build 26300 the Quick Settings Energy Saver (Standard) never sets SystemStatusFlag; the documented source is GUID_ENERGY_SAVER_STATUS. Needs a direct observation on this machine

- timestamp: 2026-11-29T20:51:28.169Z
  checked: built the read-only probe target/saver-probe (standalone Cargo project, empty [workspace], windows =0.62.2, not committed) and ran it 4 s on the maintainer's machine (on AC, 100 %, Energy Saver off)
  found: every source reads: PowerSettingRegisterNotification(GUID_ENERGY_SAVER_STATUS 550E8400-...) returned 0 and the OS delivered the initial value at once (es=0, 1 call); GUID_POWER_SAVING_STATUS 0; effective power mode 4 (MaxPerformance); SystemStatusFlag 0; EnergySaverState 2; WinRT PowerManager.EnergySaverStatus Disabled(0)
  implication: the documented GUID is accepted by this build and gives its current value on registration (usable without a window); baseline is all-off, so a toggle run will show which source follows Energy Saver

- timestamp: 2026-11-29T21:30:39.000Z
  checked: target/saver-probe/probe-run.log (saver-probe.exe 150, 00:24:41 to 00:27:11 local UTC+3, exit 0, "done"; maintainer: "Açtım, kapattım", on AC at 100 %)
  found: registration ok for GUID_ENERGY_SAVER_STATUS, GUID_POWER_SAVING_STATUS and the effective power mode. Changes: t=13 reg 2->1 and es 0->1; t=16 reg 1->2, es 1->0; t=19 on; t=23 off; t=36 on; t=46 off; t=128 on; t=148 off (reg and es in the same 1 s sample each time). epm went 4 (MaxPerformance) -> 1 (BetterBattery) one sample after each on and back to 4 with each off or one sample later (t=148 es off, epm still 1 until t=149). ssf=0, ps=0 (1 call, the initial one), winrt=Disabled(0) and ac=1, pct=100 for all 150 samples
  implication: H1 confirmed and H2 eliminated: on build 26300 the Energy Saver is invisible to SystemStatusFlag (the rule's only saver source), GUID_POWER_SAVING_STATUS and WinRT PowerManager; the legacy EnergySaverState registry value follows it as fast as the documented GUID_ENERGY_SAVER_STATUS, so reading it (the legacy rule's source) restores the rule; the effective power mode is not a usable saver source (it lags and also reflects the power slider)

- timestamp: 2026-11-29T21:38:29.000Z
  checked: the fix (power.rs PowerStatus::saving_energy = flag || EnergySaverState == 1, pub energy_saver_state with a non-Windows stub; signals.rs power_sample takes the registry value, the power source reads it each sample; lib.rs export) with the new tests, and three mutants of the fix line (revert to the flag only, == Some(2), && instead of ||)
  found: target/saver-fix-sysinfo.log and saver-fix-app.log green (new tests power::tests::the_energy_saver_value_one_or_the_battery_saver_flag_means_saving_energy, signals::tests::the_rules_take_..., governor::tests::battery_saver_acts_with_a_battery_on_the_charger_and_off_it); every mutant fails both the sysinfo test (power.rs:451) and the signals test (target/saver-mut-*-*.log); cargo fmt --check, clippy --workspace --all-targets -D warnings and cargo xtask ci exit 0 (target/saver-fix-ci.log, 0 FAILED); cargo test -p sucrose-sysinfo -p sucrose: 650+1+38+97+22+4 passed
  implication: the rule input now follows EnergySaverState; the tests pin the observed 26300 state (flag 0, value 1, on AC and on battery) and the boundary values 0, 2, 3, None

- timestamp: 2026-11-29T21:40:15.000Z
  checked: unattended smoke run of the fixed release build (cargo build --release -p sucrose, 42 s): target/release/sucrose.exe --no-portal on scratch target/saver-check (copy of the round-d migrated settings, every *Performance Resume except BatterySaverPerformance Pause), ~20 s, Energy Saver off, then taskkill /IM sucrose.exe /F and tasklist.exe (none left)
  found: Service log 21:39:25Z - settings loaded; performance governor on pause_level=Light; performance rules armed conditions=[BatterySaver]; power sampled battery=true ac=true percent=Some(100) saver=false; mpv renderer on DISPLAY1; no rule line
  implication: the worker runs the new source in the real service and reads saver=false with EnergySaverState 2, as expected; the on-state needs the maintainer's toggle

- timestamp: 2026-11-29T21:49:00.000Z
  checked: maintainer check on the fixed release build (target/release/sucrose.exe --no-portal, built 00:39 local after the fix edits at 00:34) on scratch target/saver-check, SUCROSE_LOG=info, only BatterySaverPerformance = Pause armed; the maintainer toggled Energy Saver once on AC; then taskkill /IM sucrose.exe /F (two processes; the background task's exit code 1 is that forced kill) and tasklist.exe (none left)
  found: maintainer: "Durdu, devam etti (Açınca duraklattı, kapatınca kaldığı yerden devam etti)" (it paused when turned on and resumed where it was when turned off). Service log (UTC): 21:42:14.798 power sampled battery=true ac=true percent=Some(100) saver=false; 21:42:32.953 saver=true; 21:42:37.810 rule active condition=BatterySaver action=Pause monitors=["\\.\DISPLAY1"] (4.9 s, 5 polls); 21:42:44.016 saver=false; 21:42:46.805 rule recovered condition=BatterySaver (2.8 s, 3 polls). No ERROR or panicked line in target/saver-check/Log/*.log
  implication: the fix works end to end on the maintainer's machine; this also re-proves 04-71 step S4 on the fixed build on AC (on battery not re-run by hand; the charger does not enter the rule and is unit-tested). The 04-71 SUMMARY and PERF-08 are left to the re-check plan (STATE.md)

- timestamp: 2026-11-29T21:49:00.000Z
  checked: closing checks after the orchestrator review (signals.rs module doc rewrapped to the 120-column width), cargo xtask ci > target/saver-close-ci.log, git ls-files --eol and git diff --stat of the five files before the commit
  found: cargo xtask ci exit 0 (fmt --check, clippy -D warnings, test --workspace: 2289 passed, 0 failed, 58 ignored over 58 result lines); lib.rs and FEATURES.md stay w/crlf (FEATURES.md 202 CRLF lines, no final newline), governor.rs, signals.rs and power.rs stay w/lf; diff stat 119 insertions, 21 deletions, FEATURES.md one line. Fix commit 7c9018ed (the five files only)
  implication: ready to archive

## Resolution

root_cause: "The Battery saver rule's saver input (PowerSample.saver_on) came only from GetSystemPowerStatus.SystemStatusFlag (04-62), which the Windows 11 24H2+ Energy Saver does not set (observed on build 26300, Standard mode); the legacy rule read the EnergySaverState registry value, which follows the Energy Saver"
fix: "The Battery saver rule's saver input is now SystemStatusFlag == 1 OR the EnergySaverState registry value == 1 (PowerStatus::saving_energy), the registry value read in the same 1 s sample as GetSystemPowerStatus, only while a battery rule is armed; payload keys SavingMode/SaverStatus keep the flag, EnergySaverType keeps the registry value; FEATURES.md row updated"
verification:
  target_test:          { result: pass, tests: ["power::tests::the_energy_saver_value_one_or_the_battery_saver_flag_means_saving_energy", "signals::tests::the_rules_take_the_battery_the_charger_the_charge_and_the_saver_from_the_status", "governor::tests::battery_saver_acts_with_a_battery_on_the_charger_and_off_it"] }
  mutation_check:       { result: pass, reason_if_skipped: "no Stryker for Rust; three hand mutants of the fix line instead (flag only, == Some(2), && for ||)", mutant_killed: true }
  no_op_deletion:       { result: pass, deletion_justified_by_rca: n/a (the fix adds a source, deletes nothing) }
  adjacent_tests:       { result: pass, suites_run: ["cargo test -p sucrose-sysinfo -p sucrose", "cargo xtask ci (target/saver-close-ci.log: 2289 passed, 0 failed, 58 ignored)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true (the flag-only mutant is the pre-fix line; both tests fail; the pre-fix build logged saver=false in 04-71 S4), fixed_on_reapply: true (the fixed build logged saver=true and the rule acted) }
  oracle_type:          specified (legacy Performance.cs:671 / Condition.cs:673: the saver rule acts while EnergySaverType, the EnergySaverState registry value, is On; PERF-08)
  boundary_neighbors:   "registry value None, 0, 1, 2, 3; flag 0, 1, 2; on AC and on battery; percent 100, 60, 18 and unknown"
  guardrail_verdict:    accepted
files_changed: [crates/sucrose-sysinfo/src/power.rs, crates/sucrose-sysinfo/src/lib.rs, apps/sucrose/src/signals.rs, apps/sucrose/src/governor.rs, docs/FEATURES.md]
human_verification: passed - maintainer checks on the fixed release build: on AC (2026-11-29T21:42Z, local 00:42 on 2026-11-30, "Durdu, devam etti"; saver=true -> rule active 4.9 s later, saver=false -> rule recovered 2.8 s later) and on battery (2026-11-29T21:55Z, ac=false at 99 %, two toggles, "Durdu, devam etti"; rule active 4.8 and 4.7 s, rule recovered 2.7 and 2.5 s); no ERROR line
commit: 7c9018ed (fix(04-62): the Battery saver rule follows the Windows 11 Energy Saver)
docs: docs/FEATURES.md Battery level, battery saver row: source change, the probe finding, the re-check of S4 on the fixed build, status ✅. No DECISIONS entry: the change goes back towards the legacy source (04-62 had recorded the flag as a behavior change)
s4_note: these checks re-prove 04-71 step S4 on the fixed build on AC and on battery; at the maintainer's choice PERF-08 was marked Complete in the 04-71 SUMMARY addendum (2026-11-30)
blind_spot: High savings mode and older Windows 10/11 builds were not observed; EnergySaverState is undocumented (GUID_ENERGY_SAVER_STATUS is the documented notification to move to if a later Windows stops writing it)

## Prevention

whys:
  - branch: code
    why_1: "the Battery saver rule never fired with the Energy Saver on: PowerSample.saver_on came only from GetSystemPowerStatus.SystemStatusFlag"
    why_2: "04-62 replaced the legacy source (the EnergySaverState registry value) with the documented SystemStatusFlag, recorded as a behavior change in FEATURES.md"
    why_3: "Windows 11 24H2+ turned battery saver into the three-state Energy Saver with its own notification (GUID_ENERGY_SAVER_STATUS); in Standard mode it sets neither the flag, GUID_POWER_SAVING_STATUS nor WinRT PowerManager.EnergySaverStatus, while the SYSTEM_POWER_STATUS docs still describe the flag as the saver state"
    why_4: "the new source was chosen from the documentation; nothing observed it on the maintainer's OS before the 04-71 hand check, because toggling the real state needs the maintainer"
    actionable: "when a port swaps the OS source a legacy rule acts on, observe both sources on the maintainer's OS (read-only probe while the maintainer toggles) before dropping the legacy one; the rule now reads flag OR EnergySaverState"
  - branch: test
    why_1: "the 04-62 unit tests built the saver state from the flag the code read, so they encoded the assumption"
    why_2: "no automated gate can turn the Energy Saver on (system power settings are off-limits), so the first real observation was 04-71 S4"
    actionable: "the tests pin the observed build 26300 state (flag 0, registry value 1, on AC and on battery) and the neighbouring values"
why_not_caught: "review and the 04-62 unit tests: the tests derived the saver from the flag they assumed; no gate observes the real Energy Saver (only the maintainer can toggle it), and the 04-71 hand check, which caught it, was the first observation"
recurrence_guard: "crates/sucrose-sysinfo/src/power.rs power::tests::the_energy_saver_value_one_or_the_battery_saver_flag_means_saving_energy and apps/sucrose/src/signals.rs signals::tests::the_rules_take_the_battery_the_charger_the_charge_and_the_saver_from_the_status (both fail for the flag-only, == Some(2) and && mutants), apps/sucrose/src/governor.rs governor::tests::battery_saver_acts_with_a_battery_on_the_charger_and_off_it; PowerStatus::saving_energy as the one saver answer of the rule; KB pattern: on Windows 11 24H2+ the Energy Saver (Standard) is invisible to SystemStatusFlag, GUID_POWER_SAVING_STATUS and WinRT PowerManager.EnergySaverStatus; read EnergySaverState (1 on, 2 off) or GUID_ENERGY_SAVER_STATUS"

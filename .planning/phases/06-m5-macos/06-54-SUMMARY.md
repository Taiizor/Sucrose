---
phase: 06-m5-macos
plan: 54
subsystem: testing
tags: [macos, ci, probe, swift, iokit, sysctl, pcblist, ifmib, icmp, tcc, verdict]

requires:
  - phase: 06-m5-macos
    provides: "06-52 and 06-53: the job round_d, its helpers and the sound, permission, input, capture and pane checks"
provides:
  - "xtask/data/macos-probe/RoundDSystem.swift: zone, memory, processor, gpu, network, ping, storage, power, firmware, processes, tcp"
  - "06-PROBE.md, section Round D verdict (plan 06-54): 48 keys for the four images with evidence and the reading plan"
  - "06-REAL-MAC.md rows RM-104 and RM-105"
  - "A second probe run prepared in 607c0cb8d: desktop focus read by a trusted process, three grants with a notification"
affects: [06-55, 06-56, 06-57, 06-58, 06-59, 06-60, 06-61, 06-62, 06-63, 06-64, 06-65, 06-66, 06-67, 06-68, 06-69, 06-70, 06-71, 06-75]

actuals:
  tokens: 22057
  tasks: 2
  commits: 27
plan_head_before: 57511532ecf5e6f7ad1a78a2072ab274b6788b0e
plan_head_after: 607c0cb8ddbc6ffe2837548cd2721ef24e3a353f
commits: 27

tech-stack:
  added: []
  patterns:
    - "Private kernel tables are read by hand-written offsets, computed with a C compiler from the xnu headers of the tags named in the comment"

key-files:
  created:
    - xtask/data/macos-probe/RoundDSystem.swift
  modified:
    - .github/workflows/macos-probe.yml
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "Round D verdict (run 51989344290): no stop M, S or T is met"
  - "Second run 51997365085: a desktop click beside an open Finder window reads like the window, so the precise way of D-13 is not shown to work; maintainer before 06-68"
  - "d_focus_live=yes rests on the posted com.apple.accessibility.api; with the row alone it was no"
  - "d_tap_device is unknown on the arm64 images: SwitchAudioSource is not on the hosted images"

requirements-completed: []

coverage:
  - id: D1
    description: "A check for every source of the system data, each with Apple's own tool beside it, run on the four hosted images"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "macOS probe run 51989344290, jobs round D (four images), artifacts round-d-<os>"
        status: pass
      - kind: other
        ref: "first <automated> command of 06-54-PLAN.md, exit 0"
        status: pass
    human_judgment: false
  - id: D2
    description: "The verdict of the whole Round D probe, with the plan that reads each key"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "second <automated> command of 06-54-PLAN.md, exit 0"
        status: pass
    human_judgment: true
    rationale: "The command checks the form and the run; that each value says what its artifact says was read, and some values are interpreted"

duration: 104 min
completed: 2026-12-26
status: complete
---

# Phase 06 Plan 54: System data probe and the Round D verdict Summary

**The four hosted Macs answered the Round D probe in one run: the tap, the mouse, the keys, the web views, CEF and every system data source work there, no stop is met, and the desktop side of desktop focus stayed unanswered.**

**Addendum below.** A second probe run changed some values; the verdict block quoted here is the updated one. See "Addendum: second probe run".

## Performance

- **Duration:** about 1 h 45 m of wall time, the review and the CI run included
- **Started:** 2026-12-26T17:41Z
- **Completed:** 2026-12-26T19:25Z
- **Tasks:** 2 of 2
- **Files:** 4

## Task Commits

1. **Task 1: the system data sources beside Apple's own tools** (tracer) - `711c3e0b1` (feat)
2. **Task 2: the Round D verdict** - `40ba308b7` (docs)

After the verdict: `607c0cb8d` (fix(06-53), the second look). Between the tasks the reviewers' fixes: `acc77176`, `66893b31`, `d00ea9b1`, `1dd6287a`, `b96fb73c`, `2736c362` (06-54). The measured count of 27 commits in the range also holds the review fixes and records of 06-52 and 06-53.

## The runs

- "macOS probe" **51989344290**, push 1, success, commit 274ed77cb905714a8a27f8e4cf0d88cbc1638faa. round D (macos-latest) 19.7 m, (macos-15) 18.0 m, (macos-15-intel) 22.9 m, (macos-26-intel) 24.1 m. No failing step. This is the run of the verdict.
- "Rust" **51989343274** of the same commit: cancelled at 19:48Z by a later push of develop-rust (03cc75804, by the maintainer). Until then Windows, Linux and macos-26-intel were green; on macos-latest `every_engine_shares_one_time_base_over_two_displays` failed (libVLC sample 9 `[6, 3]`, a Round C test, recorded for push 2). It changes no verdict line.

## The verdict

```
d_run_probe: 51989344290
d_tcc_client: macos-latest=app+agent macos-15=app+agent macos-15-intel=app+agent macos-26-intel=app+agent
d_responsible: macos-latest=app:self+shell:/opt/hca/hosted-compute-agent macos-15=app:self+shell:/opt/hca/hosted-compute-agent macos-15-intel=app:self+shell:/opt/hca/hosted-compute-agent macos-26-intel=app:self+shell:/opt/hca/hosted-compute-agent
d_preflight_live: macos-latest=stale macos-15=stale macos-15-intel=stale macos-26-intel=stale
d_tap_hears: macos-latest=201 macos-15=204 macos-15-intel=233 macos-26-intel=200
d_tap_quiet: macos-latest=runs macos-15=runs macos-15-intel=runs macos-26-intel=runs
d_tap_denied: macos-latest=zeros macos-15=zeros macos-15-intel=zeros macos-26-intel=zeros
d_tap_writeback: macos-latest=same macos-15=same macos-15-intel=same macos-26-intel=same
d_tap_unasked: macos-latest=kAudioTapPropertyDescription-set:30.0+question:yes+others:stuck macos-15=kAudioTapPropertyDescription-set:30.0+question:yes+others:stuck macos-15-intel=kAudioTapPropertyDescription-set:30.0+question:yes+others:stuck macos-26-intel=kAudioTapPropertyDescription-set:30.0+question:yes+others:stuck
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
d_focus_desktop: macos-latest=AXWindow/AXStandardWindow macos-15=AXWindow/AXStandardWindow macos-15-intel=AXWindow/AXStandardWindow macos-26-intel=AXWindow/AXStandardWindow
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

Evidence and what each answer changes: 06-PROBE.md, "Round D verdict (plan 06-54)". Stops M, S and T: none met, so the maintainer was asked nothing.

## Answers the later plans should not miss

- `d_focus_live=yes` only with `com.apple.accessibility.api` posted (row alone: no): 06-69 Task 1 starts; a real Mac shows that the switch brings the notification.
- `d_focus_desktop`: a click on the desktop beside an open Finder window reads like the window. 06-68's precise way and its app test cannot work as planned; this contradicts D-13, for the maintainer before 06-68.
- `d_preflight_live=stale`, `d_tap_writeback=same`: 06-62 adds the Reopen sentence, 06-61 takes no second look. Not foreseen: a tap made after the grant in the same process heard the sound while preflight still said refused.
- `d_keys_live=stale`: 06-68 and 06-69 keep "after Sucrose is opened again".
- `d_tap_unasked`: with the question standing, Core Audio calls wait 30 s and fail (`MACH_RCV_TIMED_OUT`), teardown included; `others:stuck`. 06-60 keeps 70 s; 06-59 reads on a thread nothing waits for.
- `d_media_test` on macos-26-intel answered 4 in the first run and 0 in the second: 06-63 must try again before it calls the way closed.
- `d_media_own`: the app's own page is reported in some runs only (`com.apple.WebKit.GPU`, parent the app): 06-63 and 06-64 tell it by the parent and expect neither its report nor its absence.
- `d_media_orphan=stays`: 06-63 ends the reader itself (planned).
- `d_gpu=none` on all four: 06-56 sets `gpu_load: none` on every leg; the GPU load is proven on a real Mac only.
- `d_panes`: the Local Network address opens Privacy & Security only; macos-26-intel showed no System Settings window at all (unknown). Read by 06-71.
- `d_reveal=absent+still`: a posted click moved no window; 06-68 keeps the cause, a real Mac decides.
- `d_tap_device` unknown/single: `SwitchAudioSource` is not on the images ("command not found"), so the output was never changed. 06-60 rebuilds anyway; real Mac.
- `d_cef_media`: refusing rows did not stop CEF's audio and no image has a camera: 06-70 reads the answer of macOS itself and tests video with the made-up device (both planned). WKWebView asks no delegate when macOS refuses.
- For 06-57: the DF bit of an echo reply is in `reply[7]`, not `reply[6]`.
- For 06-58: `remotemanagementd` and `ScreenSharingSubscriber` run although nobody shares; neither may mark a session.
- For 06-66: a plain desktop window loses move and hover, and a right click opens WebKit's menu (both planned: `count_as_key`, an emptied menu).
- The answers about a running process come from rows written into the database, not from a switch in System Settings; the second run adds the notification.

## The second look (607c0cb8d, not run yet)

Only steps of 06-53 in the job `round_d` changed; no program changed.

- "Check: desktop focus around a grant" keeps its two runs and adds one process of ProbeI, started after the row, that reads through: the desktop clicked with no Finder window, a Finder window in front, the desktop clicked beside it, the window in front again, TextEdit in front. Facts "focus states: ..." carry the time of each.
- New step "Check: a permission with its notification": the names that `tccd` holds for a changed access (`tccd-strings.log`), then ProbeD preflight, ProbeI keys and ProbeI focus started without a row; after the row and the restart of `tccd` it posts the names with `notifyutil`, and for Accessibility also the distributed `com.apple.accessibility.api` through `osascript`. Facts "notification ...". With no name found the three runs are left out.
- Left as they are: `d_media_test` 4 on macos-26-intel (the log holds the exit code only); `d_tap_device` (`SwitchAudioSource` is "command not found" in the job log; installing it would add a package the probe does not have); `d_panes` on macos-26-intel (no window appeared, cause not visible).
- The step limits of `round_d` now add up to 120 minutes against the job's 60; the first run took 18 to 24 and this adds about 5 (estimate).

## Post-execution review

Nine of ten findings applied, the tenth asks for no change. Type-checked and run on Linux against stand-ins before the push.

- acc77176: `[statfs](repeating:count:)` does not compile (the name is the function's there); the whole program would have been missing.
- 66893b31: systemsetup refuses UTC, so the runner would have stayed in Asia/Tokyo; the link of /etc/localtime is put back.
- d00ea9b1: the DF bit is read from byte 7, and `milliseconds` no longer holds two file writes.
- 1dd6287a: `nc -d`, so that all 20 MB cross lo0; `netstat -ibn`; the download has 45 s instead of 90.
- b96fb73c: d_counters is `32bit` when `list_rounded` is true and `mib_in` or `mib_out` is no multiple of 1024.
- 2736c362: the UUID in the mount point of a simulator runtime becomes "(uuid)" in `volumes` and mount.log.
- For 06-57: XNU gives an ICMP socket the IPv4 header with ip_len and ip_off in host byte order (NTOHS in ip_input.c, xnu-12377.121.6). On arm64 and x86_64 the DF bit is `reply[7] & 0x40`, not `reply[6]`; the reader and its test bytes need this order. The TTL stays at byte 8.

## Decisions Made

No entry in docs/DECISIONS.md. In the verdict a value that a check could not give is `unknown` (d_focus_desktop; d_tap_device on arm64; d_panes on macos-26-intel); d_memory's `rosetta:same` and the call named in d_tap_unasked are interpretations that their evidence lines state.

## Deviations from Plan

**1. [Rule 3 - Blocking] The system steps stand before the CEF steps**
- Still before the last check. The job's limit would then have cut CEF before them. Commit 711c3e0b1; the workflow's comments say so.

**2. [Rule 2 - Missing] Two small changes of the steps**
- The permission log is read with `--info`, and Screen Sharing is switched off again only when the job had switched it on. Commit 711c3e0b1.

**3. [Rule 1 - Bug] Review fixes before the push**
- The six commits under "Post-execution review", made by the reviewers' round, not by this executor.

**4. [Rule 1 - Bug] The probe could not answer d_focus_desktop, and tried a running process with the row alone**
- Asked for by the orchestrator after the verdict. Commit 607c0cb8d, two runs added to the steps of 06-53.

**Process note:** the commit ledger file of protocol 0c was not written; `plan_head_before` is the HEAD recorded at the start of the plan.

**Total deviations:** 4. No file outside the plan's four.

## What was run and what was only read

Run on this machine: both `<automated>` commands of 06-54 (exit 0); after 607c0cb8d the automated commands of 06-52, 06-53 and 06-54 Task 1 again (all exit 0) and `bash -n` on every round_d step; the two changed steps and the new filters against stand-ins; `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -j 3 -- -D warnings` (exit 0). No Rust file changed, so no test was run and the container's clippy was not needed. No Sucrose app was started here.

Read only: the four artifacts of run 51989344290 (JSON objects, facts.log, logs, pictures) and one job log. A scan of their text files found no hardware address; the only UUIDs are `contentItemIdentifier` values of the probe's own player in the media logs. Serial numbers and platform UUIDs stand as lengths.

Offsets and key names of RoundDSystem.swift were checked against Apple's sources (xnu-11417.140.69, xnu-12377.121.6, IOStorageFamily, IOKitUser, configd) before the push.

Not run: the steps of 607c0cb8d on a Mac. That `tccd` holds such a name, that `notifyutil` and `osascript` can post it and that a running process reacts is not known.

## Names later plans rely on

Program `$RUNNER_TEMP/round-d-system` (x86_64 copy `round-d-system-x64`); checks `zone <s>`, `memory`, `processor`, `gpu`, `network`, `ping <address>`, `storage`, `power`, `firmware`, `processes`, `tcp <port>`; steps "Compile the system program", "Check: memory, the time zone, the processor and the graphics", "Check: the interface counters and the ping", "Check: the volumes and the disk counters", "Check: power, firmware and the process list", "Check: the TCP table and Screen Sharing", "Check: a permission with its notification"; `target/vlog/06-54-ci.txt`; the `d_*` keys in 06-PROBE.md.

## Next: what is not proven yet, and what will prove it

| Not proven | What proves it |
|---|---|
| d_focus_desktop, and the three *_live keys with a notification | the second run: the "focus states" and "notification" facts and their objects; else RM-104 |
| The readers' figures on a real Mac, the GPU load among them | RM-105 |
| A change of the default output under a tap | a real Mac |
| What a person's switch in System Settings tells a running process | a real Mac |
| The readers themselves | the runner lines of push 2 (06-58) |

## Issues Encountered

None beyond the unanswered keys above.

## User Setup Required

None.

## Addendum: second probe run

"macOS probe" **51997365085** (push 1, repeat 1) of 607c0cb8d: success, round D (macos-latest) 23.0 m, (macos-15) 21.1 m, (macos-15-intel) 23.6 m, (macos-26-intel) 29.4 m. `tccd` names `com.apple.tcc.access.changed`, `com.apple.TCC.configuration-profile-changed` and `com.apple.tcc.registry.changed`; all were posted.

- `d_focus_desktop`: AXWindow/AXStandardWindow beside an open Finder window (AXScrollArea with no window). Equal to `d_focus_window` where it matters.
- `d_focus_live`: yes, only when the distributed `com.apple.accessibility.api` was posted. `d_preflight_live`: still stale with the three names.
- `d_keys_live`: still stale; its notification run is void (Accessibility was still allowed, which alone opens the taps).
- Changed or unstable: `d_media_test` (macos-26-intel 4, then 0), `d_media_own` (reported in one run of two on three images), `d_tap_slowest` (up to 308 ms; the limit stays 5 s).
- A row plus a posted notification is closer to the switch in System Settings than a row alone, but it is not the switch.

## Self-Check: PASSED

- FOUND: xtask/data/macos-probe/RoundDSystem.swift, .github/workflows/macos-probe.yml, 06-PROBE.md, 06-REAL-MAC.md
- FOUND: 711c3e0b1, 40ba308b7, 607c0cb8d and the six review fixes of 06-54

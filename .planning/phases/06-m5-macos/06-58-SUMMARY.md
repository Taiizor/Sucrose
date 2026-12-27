---
phase: 06-m5-macos
plan: 58
subsystem: infra
tags: [macos, rust, sysinfo, process-list, screen-sharing, tcp-pcblist, performance-rules, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-54's probe keys d_processes, d_tcp, d_screen_sharing, d_apple_names; the macOS readers of 06-55 to 06-57 and the service test step"
provides:
  - "Remote and Virtual rules on macOS: lists of their own, the signed-in user's programs, and an incoming Screen Sharing session"
  - "Two hints of the Performance page on macOS"
  - "The system data readers of 06-55 to 06-58 ran on the three hosted Macs, with the cost of a read"
affects: [06-74, 06-75]

actuals:
  # chars/4 over the patches of this plan's nine commits; the files read and the output are not counted.
  tokens: 58100
  tasks: 3
  # Measured over plan_head_before..plan_head_after. Nine of them are this plan's; the others are 06-54, the 06-57
  # review and 06-59 to 06-62, which ran while this plan waited for push 2.
  commits: 54

tech-stack:
  added: []
  patterns:
    - "A private kernel table is parsed by safe code over a slice, with every length checked and None for another layout"
    - "A rule of the OS's programs is proven on a runner with copies of the test fixture under the listed names"

key-files:
  created: []
  modified:
    - crates/sucrose-core/src/process_lists.rs
    - crates/sucrose-sysinfo/src/process_watch.rs
    - crates/sucrose-sysinfo/tests/macos_system.rs
    - apps/sucrose/src/signals.rs
    - apps/sucrose/tests/common/macos.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/settings/performance.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "Parsec is matched by the end of its path, because a part of macOS is named parsecd (changes the word of D-64 (3), from the review)"
  - "The log names a session 'incoming Screen Sharing session', apart from the list entry 'Screen Sharing' of Apple's viewer"
  - "A table of connections that announces some and gives none that can be read is 'not known', never 'no session'"

patterns-established:
  - "Process names that unit tests make up are chosen by OS, so that they stand on the list of the OS the test runs on"

requirements-completed: []

coverage:
  - id: D1
    description: "A listed remote tool or virtual machine program of a Mac pauses the wallpaper by the user's rule, and its end lets it go"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/process_lists.rs#the_macos_lists_leave_out_what_runs_all_the_time, a_generic_name_needs_the_end_of_its_path"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#a_remote_tool_and_a_virtual_machine_program_pause_the_wallpaper (run 52031486178, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "The test uses copies of a test program; what the real products start is for a real Mac (RM-121), and the maintainer has an open question about three of them"
  - id: D2
    description: "An incoming Screen Sharing session counts for the Remote rule"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/process_watch.rs#an_established_connection_to_the_port_is_found; apps/sucrose/src/signals.rs#the_screen_sharing_session_counts_as_a_remote_tool"
        status: pass
      - kind: integration
        ref: "crates/sucrose-sysinfo/src/process_watch.rs#the_tcp_table_of_this_mac_shows_an_own_connection (run 52031486178)"
        status: pass
    human_judgment: true
    rationale: "No runner test turns Screen Sharing on; a real session is RM-120"
  - id: D3
    description: "The Performance page says on macOS what the Remote Desktop and Virtualization rules cover"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/performance.rs#the_remote_and_virtual_rows_say_what_they_cover_on_macos_only"
        status: pass
    human_judgment: true
    rationale: "The page was not looked at: Round D starts no app on the maintainer's machine and no runner picture of the Performance page was taken"
  - id: D4
    description: "The system data readers and rules of 06-55 to 06-58 ran on the three hosted Macs, and the cost of one read of each group is recorded"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "run 52031486178: step 'macOS service tests on system data (Round D)' 16 of 16, 16 of 16 and 13 of 13; step 'Test' green on the three Macs"
        status: pass
    human_judgment: false

duration: 4h 50m
completed: 2026-12-27
status: complete
plan_head_before: c14ae188670f63116eb75dc2f67acd257c2fec1b
plan_head_after: 69333a77b64c51bd81192c9b7f4b96de18b454fc
---

# Phase 6 Plan 58: Remote and Virtual rules on macOS, and system data on the hosted Macs Summary

**A listed remote tool, virtual machine program or incoming Screen Sharing session now pauses a Mac's wallpaper by the user's rule, and every system data reader of Round D so far ran on three hosted Macs.**

## Performance

- **Duration:** 4 h 50 min wall clock, most of it waiting for push 2; about 35 min of work by this executor (the review and its fixes were done by others)
- **Started:** 2026-12-26T21:47:49Z
- **Completed:** 2026-12-27T02:40Z
- **Tasks:** 3 of 3
- **Files modified:** 14

## Accomplishments

- macOS has its own Remote and Virtual lists (D-64 (3) to (5)); a name matches the last part of a program's path, or the end of the path for a generic name. Only the signed-in user's programs count.
- An incoming Screen Sharing session is told by `screensharingd` and an established connection to local port 5900, read from `net.inet.tcp.pcblist_n` with every length checked.
- Two muted lines on the Performance page, on macOS only; the awaited-translation filter is back in `xtask/src/localize.rs` with these two keys.
- Push 2 ran the readers and rules on the three hosted Macs; the costs are in `docs/MEASUREMENTS.md` "macOS system data readers (06-58)".

## Task Commits

1. **Task 1 (tracer): a program of the lists pauses the wallpaper** - `e87dd4b71` (test), `c4ef86cda` (feat), `111f12146` (test)
2. **Task 2: the two hints and the filter** - `e242c76ee` (test), `ce43736ef` (feat)
3. **Task 3: push 2 and its record** - `69333a77b` (docs)

After the review: `7d23dcf69`, `994a033e6`, `a8a7ce3df` (fix).

**Plan metadata:** the commit of this file with STATE.md and ROADMAP.md.

## Push 2

- **Run 52029150031** (head `0c01bcec`): the first sending, cancelled after 23 minutes by a later push of develop-rust from the maintainer's side; Windows and Linux were green.
- **Run 52031486178** (head `452d8585`): the run of this plan. It also holds 06-59, 06-60 and the fixes of 06-59. No further push was made for this plan.

| Job | Result | Minutes |
|---|---|---|
| check (macos-latest, aarch64) | failure (not this plan's steps) | 75.4 |
| check (macos-15-intel, x86_64) | failure (not this plan's steps) | 112.5 |
| check (macos-26-intel, x86_64) | failure (not this plan's steps) | 90.5 |
| check (windows-latest, x86_64) | success | 23.4 |
| check (windows-latest, i686) | success | 14.4 |
| check (windows-11-arm, aarch64) | success | 9 |
| check (ubuntu-latest, x86_64) | success | 16.3 |
| check (ubuntu-24.04-arm, aarch64) | success | 3.7 |
| deny | success | 1.5 |
| fmt | success | 0.5 |

The failed steps belong to other plans and are handled elsewhere: "macOS audio tests (Round D)" (06-60) on all three Macs, where `the_tap_comes_back_after_the_default_output_changed` found no SwitchAudioSource on the images (fixed after this commit) and the volume tests with CEF met a product defect (`Page.enable` is never sent; being fixed before push 3); and "macOS engine tests (Round C)" on macos-latest, where the judge of `every_engine_shares_one_time_base_over_two_displays` failed with libVLC (being fixed before push 3).

For this plan, on all three Macs: "macOS service tests on system data (Round D)" passed 16 of 16, 16 of 16 and 13 of 13 (none skipped, no renderer crashed) and "Test" was green. Intel minutes: macos-15-intel took 112.5 min, above the 110 of the plan's rule about leaving tests out; the step of this plan was not the failing one and nothing was left out, and it is noted here for 06-75.

Tests that did not run on a leg: `a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame`, `a_heavy_pause_suspends_a_web_theme_on_webview2` and `system_data_reaches_a_web_theme_on_cef` on macos-26-intel, which has the short engine set.

### Measurement lines (CI runner, debug build)

```
macos-latest macos system measurement memory 21 per read
macos-latest macos system measurement processor 135 per read
macos-latest macos system measurement graphics 44 per read
macos-latest macos system measurement network 3 per read
macos-latest macos system measurement storage 4845 per read
macos-latest macos system measurement battery 80 per read
macos-latest macos system measurement firmware 99 per read
macos-latest macos system measurement processes 727 per read
macos-latest macos system measurement service rss 51 MB cpu 1.2 % (nine groups, mean of 30 s)
macos-15-intel macos system measurement memory 30 per read
macos-15-intel macos system measurement processor 214 per read
macos-15-intel macos system measurement graphics 262 per read
macos-15-intel macos system measurement network 4 per read
macos-15-intel macos system measurement storage 23113 per read
macos-15-intel macos system measurement battery 215 per read
macos-15-intel macos system measurement firmware 1034 per read
macos-15-intel macos system measurement processes 1906 per read
macos-15-intel macos system measurement service rss 27 MB cpu 1.1 % (nine groups, mean of 30 s)
macos-26-intel macos system measurement memory 13 per read
macos-26-intel macos system measurement processor 149 per read
macos-26-intel macos system measurement graphics 138 per read
macos-26-intel macos system measurement network 2 per read
macos-26-intel macos system measurement storage 5235 per read
macos-26-intel macos system measurement battery 139 per read
macos-26-intel macos system measurement firmware 338 per read
macos-26-intel macos system measurement processes 918 per read
macos-26-intel macos system measurement service rss 29 MB cpu 0.9 % (nine groups, mean of 30 s)
```

### Other lines of the readers and rules

```
macos-latest graphics adapters=1 accelerators=1
macos-latest tcp table ipv4 bytes=83208 listening=Some(false) connected=Some(true)
macos-latest tcp table ipv6 bytes=83824 listening=Some(false) connected=Some(true)
macos-latest disk drivers=15 images=12
macos-latest processes own=323 read_ms=2.3 screen_sharing_session=Ok(false) session_ms=3.9
macos-latest network labels=["Ethernet (en0)", "Ethernet Adapter (en1)"] list_ms=32.2
macos-latest volumes=1 disks=15 read_ms=33.1 total_write=Some(15173697.0)
macos-latest ping host=Yandex round_trip=199
macos-latest UTM held the Virtual rule after 5.9 s
macos-latest the wallpaper went on 4.9 s after UTM ended
macos-latest AnyDesk held the Remote rule after 5.8 s
macos-latest the wallpaper went on 4.1 s after AnyDesk ended
macos-15-intel graphics adapters=1 accelerators=1
macos-15-intel tcp table ipv4 bytes=91832 listening=Some(false) connected=Some(true)
macos-15-intel disk drivers=2 images=0
macos-15-intel tcp table ipv6 bytes=91832 listening=Some(false) connected=Some(true)
macos-15-intel processes own=273 read_ms=2.3 screen_sharing_session=Ok(false) session_ms=3.9
macos-15-intel network labels=["Ethernet (en0)"] list_ms=20.3
macos-15-intel volumes=1 disks=2 read_ms=36.2 total_write=Some(12066708.0)
macos-15-intel ping host=Baidu round_trip=197
macos-15-intel UTM held the Virtual rule after 5.9 s
macos-15-intel the wallpaper went on 3.8 s after UTM ended
macos-15-intel AnyDesk held the Remote rule after 5.8 s
macos-15-intel the wallpaper went on 4.1 s after AnyDesk ended
macos-26-intel graphics adapters=1 accelerators=1
macos-26-intel tcp table ipv4 bytes=89368 listening=Some(false) connected=Some(true)
macos-26-intel disk drivers=2 images=0
macos-26-intel tcp table ipv6 bytes=89368 listening=Some(false) connected=Some(true)
macos-26-intel processes own=313 read_ms=1.8 screen_sharing_session=Ok(false) session_ms=2.8
macos-26-intel network labels=["Ethernet (en0)"] list_ms=8.4
macos-26-intel volumes=1 disks=2 read_ms=23.8 total_write=Some(18383322.0)
macos-26-intel ping host=Baidu round_trip=177
macos-26-intel UTM held the Virtual rule after 5.9 s
macos-26-intel the wallpaper went on 3.8 s after UTM ended
macos-26-intel AnyDesk held the Remote rule after 5.9 s
macos-26-intel the wallpaper went on 3.9 s after AnyDesk ended
```

- **Volume list:** `read_ms` 33.1 (macos-latest), 36.2 (macos-15-intel), 23.8 (macos-26-intel). None is above the reviewer's limit of about 50 ms for the hub's thread.
- **Disks:** `disk drivers=15 images=12` on macos-latest, `drivers=2 images=0` on both Intel Macs. **Graphics:** `adapters=1 accelerators=1` and `load=none` on all three; the Graphic rule logged "the driver reports no utilization".

The full record is `target/vlog/06-58-ci.txt` (copy `06-58-ci-52031486178.txt`), not committed.

## What was run and what was only read

- **Run here (Windows):** the two tasks' verify commands; `cargo fmt --all -- --check` and the workspace clippy; `cargo xtask localize --check` (exit 1 with the two awaited keys in 24 languages, no stale file).
- **Run in the Linux container:** clippy for the Linux workspace, for `sucrose-core` and `sucrose-sysinfo` on both Apple targets, and for the `apps/sucrose` tests on both Apple targets.
- **Run on the hosted Macs:** everything of "Push 2" above.
- **Run by the reviewer, as its record says:** Windows clippy and tests of `sucrose-core`, `sucrose-sysinfo` and `sucrose`, and the container clippy.
- **Not run:** the full workspace suite (the orchestrator's gate); no Sucrose app was started on this machine.
- **Task 3's verify command as the plan writes it exits 1**, on its one check that each macOS job concluded with success. Those three jobs failed in the other plans' steps named above, and the record says so. With that single check taken out of a scratch copy, the command exits 0: the record, the commit, the lines, the named tests, the docs and the real-Mac rows all hold.
- **Tracer gate:** the automated verify of Task 1 passed and Task 2 followed without a separate second run.

## What differs on a Mac in the switched-on test

The one test this plan adds to the step: the quiet periods are a window and not a time bound (nothing may act in them); a rule needed 5.8 to 5.9 s and the recovery 3.8 to 4.9 s on the hosted Macs, inside the 60 s the log waits take. The programs are copies of `macos_fixture` in a per-process folder of the temporary directory, ended by closing their stdin.

## Deviations from Plan

**1. [Rule 1 - Bug] The signal worker's unit tests used Windows process names**
- With the macOS lists, `AnyDesk.exe`, `VBoxSVC.exe` and `vmware.exe` would have matched nothing on a Mac. The names are now chosen by OS. Committed in `e87dd4b71`.

**2. [Rule 2 - Verification] Two macOS tests beyond the behaviour list**
- The private table is read from the real kernel with an own loopback connection, and another user's program is found by its path. Committed in `e87dd4b71` and `111f12146`.

**3. Parsec is no longer matched by name alone** (from the review, `a8a7ce3df`): the entry is `Parsec.app/Contents/MacOS/parsecd`.

**4. Log texts:** the line is the existing `remote tool matched` (the plan says "remote tool found"), and a session is named `incoming Screen Sharing session` (the plan says "Screen Sharing").

**5. The existing Battery Saver hint test** now expects lines on the Remote and Virtual rows too.

**6. Task 3's verify fails as written** (see "What was run"); nothing was changed to make it pass.

No new entry in `docs/DECISIONS.md`.

## Issues Encountered

- Task 1's verify failed once because a line of cargo on stderr split an `ok` line in the log; the second run passed.
- The first container clippy found the unused result of `battery_snapshot` in the cost test; fixed before the commit.

## Post-execution review

A review of Tasks 1 and 2 found one warning and five minor points. All held; four were applied as they stood and points 1 and 2 as corrected text only.

- `7d23dcf69`: `process_lists.rs` and FEATURES say which listed names run all the time (RustDesk's service; AnyDesk and TeamViewer probably; a part of macOS named parsecd) and that `vmware-vmx` is root's; the lists were left unchanged. `established` answers "not known" when the header announces connections and none could be read (new unit test, seen failing without the fix).
- `994a033e6`: the log says `name="incoming Screen Sharing session"`; the user's list holds no `/sbin/launchd`; the Screen Sharing daemon's file is where it is looked for (new macOS test `the_screen_sharing_server_is_where_it_is_looked_for`); the quiet periods count from the start of the service.
- Found while applying, then fixed in `a8a7ce3df`: `parsecd` on the Remote list was also a program of macOS (seen on macos-15-intel in run 51999306994), so an armed Remote rule would probably never have let go on any Mac.

Run 52031486178 holds these three commits.

## Open question for the maintainer (nothing decided)

The orchestrator asks it at the end of the round (`question-remote-list.md`).

1. **RustDesk, AnyDesk, TeamViewer:** their names can run all the time as the signed-in user once installed (RustDesk's service for certain, the other two probably), and the Remote rule then holds all the time. Choices: keep as it is, as with installed services on Windows; leave out the process that only waits, told by its argument; or take the three off the list.
2. **`vmware-vmx`:** a process of root by VMware's own guide, so a virtual machine without the Fusion window probably does not hold the Virtual rule under D-64 (5). Choices: count a program whose real user is the signed-in one; name it as one exception; or leave it.

RM-121 asks a real Mac to note the processes and their users.

## Known Stubs

None.

## Names later plans rely on

Nothing the plan named was renamed.

- `sucrose_core::process_lists`: `REMOTE_TOOLS_MACOS`, `VIRTUAL_APPS_MACOS`, `ALWAYS_RUNNING_MACOS`, `remote_tools(os)`, `virtual_apps(os)`.
- `process_watch.rs`: `ProcessWatch::incoming_session`, `established`; `signals.rs`: `Sources::session`.
- Keys `Portal.PerformanceSettingPage.RemoteHint` and `VirtualHint`; `AWAITING_TRANSLATION` and `is_awaiting_translation` in `xtask/src/localize.rs` (06-74 removes them).
- Tests: `a_remote_tool_and_a_virtual_machine_program_pause_the_wallpaper` (in the Round D system data step), `what_each_reader_costs`, `the_processes_of_this_user_are_listed`; `common::macos::fixture_program` is public.
- Docs and records: `docs/MEASUREMENTS.md` "macOS system data readers (06-58)", RM-114 to RM-122, `target/vlog/06-58-ci.txt`.

## Next

Not proven by any runner:

| What | What would prove it |
|---|---|
| A real incoming Screen Sharing session | RM-120 |
| What the listed products start, and that an installed one holds no rule | RM-121; the names marked "not checked on a Mac" |
| A GPU load | RM-114 (and RM-105) |
| Battery figures | RM-115 |
| External and network volumes | RM-116 |
| Real adapters, counters above 4 GB, sleep | RM-117 to RM-119 |
| macOS 14.2 | RM-122 |

## Assumptions about macOS that could not be checked here

- What `proc_listpids` and `proc_listallpids` answer in (bytes, processes): taken from the probe's Swift and libproc as remembered, not from its source; the runs agree with it.
- A zeroed slot in the table of connections would end the walk early, as in `netstat`; none was seen.
- That `proc_pidpath` gives the path of `screensharingd` while a session runs: its file is where it is looked for (tested), the running process was seen by the probe.

## Noticed, left alone

- Section 2.3 of `.github/PRIVACY_POLICY.md` mentions neither the process list (read on Windows before this plan too) nor the table of connections of macOS.
- `docs/ARCHITECTURE.md` names the process list of the slow signals and not the Screen Sharing question beside it.

## Threat Flags

None beyond the plan's register.

## User Setup Required

None - no external service configuration required.

## Self-Check: PASSED

The files named above are there (the two records under `target/vlog` included), the nine commits are ancestors of HEAD, and the coverage block classifies without errors. `requirements-completed` stays empty (the plan's Complete rule: only 06-75 decides MAC-03) and `REQUIREMENTS.md` is unchanged.

---
phase: 06-m5-macos
plan: 52
subsystem: testing
tags: [macos, ci, probe, core-audio, process-tap, tcc, now-playing, mediaremote-adapter, swift, bash]

requires:
  - phase: 06-m5-macos
    provides: "06-51: Rounds A to C proven on the hosted Macs; round-d-facts/c-audio-media.md"
provides:
  - "Job round_d of .github/workflows/macos-probe.yml on the four hosted images, with the helpers in round-d.sh"
  - "xtask/data/macos-probe/RoundDAudio.swift: devices, responsible, preflight, tap, look, tone, processes, player, nowplaying"
  - "Steps that try the tap allowed, refused, refused then allowed and never asked, the programs that play sound, and mediaremote-adapter v0.9.1"
affects: [06-53, 06-54, 06-59, 06-60, 06-61, 06-62, 06-63, 06-64]

actuals:
  tokens: 20000
  tasks: 2
  commits: 2
plan_head_before: 6b42da9350d0202aae3b183ed741c34a5690eda2
plan_head_after: f40b3edc861cdb8f65c999fae68d79979da2cd51
commits: 2

tech-stack:
  added: []
  patterns:
    - "Probe helpers: each check is one process under a limit, its object or its partial facts go to round-d.jsonl, shell facts to facts.log"
    - "A tap that met a question or hung ends UserNotificationCenter and coreaudiod before the next check"

key-files:
  created:
    - xtask/data/macos-probe/RoundDAudio.swift
  modified:
    - .github/workflows/macos-probe.yml

key-decisions:
  - "The apps' executable is named after the bundle: ProbeD.app/Contents/MacOS/ProbeD"
  - "The follow-up taps run the way that heard the tone (shell if a shell trial did, else ProbeD), with every client that heard allowed; with none, every client"

requirements-completed: []

coverage:
  - id: D1
    description: "Job round_d with its helpers, the permission trials and the last check nobody was asked for"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "both <automated> commands of 06-52-PLAN.md, exit 0; bash -n on every step script; the helpers run against stand-ins"
        status: pass
    human_judgment: true
    rationale: "The job has not run on a runner; it runs first at push 1 (06-54)"
  - id: D2
    description: "RoundDAudio.swift with its nine checks"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Nothing on this machine compiles Swift; the program compiles and runs first at push 1 (06-54)"

duration: 20 min
completed: 2026-12-26
status: complete
---

# Phase 06 Plan 52: Probe of system sound, its permission and now playing Summary

**A round_d probe job and one Swift program that ask the four hosted Macs what a Core Audio tap gives when allowed, refused or never asked, which programs play sound, and whether mediaremote-adapter reads now playing. Neither has run on a Mac yet.**

## Performance

- **Duration:** about 20 min
- **Started:** 2026-12-26T16:52:52Z
- **Completed:** 2026-12-26T17:12:00Z
- **Tasks:** 2 of 2
- **Files:** 2

## Task Commits

1. **Task 1: the tap end to end** - `2306dc44` (feat)
2. **Task 2: programs that play sound and the now playing adapter** - `f40b3edc` (feat)

## What was run and what was not

Run on this machine:

- Both `<automated>` commands of the plan: exit 0 (the Task 1 one also again after its commit, as the tracer gate).
- `bash -n` on each step script of round_d.
- The shell helpers of round-d.sh and the reader's output filter against stand-ins, in a throwaway folder: the permission statements against temporary SQLite files with the 17 columns, `check`, `check_app`, `bundle`, the partial and no-result paths.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -j 3 -- -D warnings`: exit 0.

Not run: the Swift program (not even compiled), any macOS command, the Linux container's clippy and `cargo test` (no Rust changed). No app was started and no permission database of this machine was touched.

## Time limits

The step limits of round_d add up to **44 minutes** (2, 5, 1, 3, 5, 2, 5, 5, 2, 2, 6, 5, 1); the job's limit is 60. The about 15 minutes of 06-53 and 06-54 fit (59) with almost nothing to spare, so their step limits should stay tight. A step limit is a ceiling; a normal run is expected to be far shorter, but no time has been measured.

A push of these commits starts two workflows: **macOS probe** (both paths) and **Rust** (its filter holds `xtask/**`).

## Names later plans rely on

Kept as the plan names them: job `round_d`, artifact `round-d-<os>`, `$RUNNER_TEMP/round-d.sh` with `limited`, `check <program> <check> <seconds> [arguments]`, `check_app <bundle> <check> <seconds> [arguments]`, `bundle`, `grant`, `forget`, `rows`; `round-d.jsonl`; ProbeD.app, ProbeN.app; program `$RUNNER_TEMP/round-d-audio`; output folder `round-d-out`.

New:

- Helpers `kill_tree`, `fact` (step log and `facts.log`), `mark` (a `{"check":"mark"}` line that says what the next objects are about), `new_label`, `result_of`, `tcc_sql`, `sql_text`, `xml_text`, `play`/`hush`, `heard`, `after_tap`; `$RUNNER_TEMP/round-d.py heard|stuck|empty <stem>`.
- The place for the steps of 06-53 and 06-54 is the comment before the step "Check: the tap before anybody was asked".
- **06-53:** `check` exports `ROUND_D_PARTIAL` only; add `ROUND_C_PARTIAL` for `round-c-cef`. `check_app` needs the program to accept `--out <stem>` and to write `<stem>.pid`, `.partial`, `.json` and `.log`, as RoundDAudio.swift does.
- **06-64:** the player to copy is `checkNowPlaying` with `answerCommands` and `probeArtwork`.
- Added by the review: `tccd_anew` (ends tccd and waits until it answers; `grant` and `forget` call it), `MORE_ROWS=1` before a `grant` or `forget` that another one follows at once, and the calls "TCCAccessPreflight" and "name of the default output" in the objects' `calls`.
- Verdict sources in the artifact: `round-d.jsonl` (the checks), `facts.log` (rows, "heard with only ...", the media lines), `media-*.log` (the reader's output, artwork as its length).

## Deviations from Plan

**1. [Rule 2 - Missing] A check that met a question no longer spoils the next one**
- A client trial whose row does not count would raise macOS's question. `after_tap` then ends UserNotificationCenter and restarts coreaudiod and writes a fact. The last check (ProbeN) keeps its question as the plan says.
- Commit 2306dc44.

**2. [Rule 3 - Blocking] Watchdog times differ per check**
- 45 s stays for `tap`, `look` and `tone`. `devices` 15 s and `processes` 20 s (so the object is written before the outer limit), `responsible` 30 s, `preflight` its seconds + 30, `player` + 25, `nowplaying` + 20.

**3. [Rule 2 - Missing] Small additions in the adapter step**
- Shell facts also go to `facts.log`, because 06-54 reads the artifacts. A fact when the adapter does not compile, `-install_name` on the framework, `PERL5LIB` and `PERL5OPT` cleared, and `get --micros` once beside each stream.

**Process note:** the root pin guard ran after the first write of RoundDAudio.swift instead of before it. It passed then and before both commits.

**Total deviations:** 3 auto-fixed. No scope added beyond the two files.

## Post-execution review

Ten findings, all applied; the steps ran in bash 3.2 and the program on Linux against stand-ins, before and after. Nothing has run on a Mac.

- `339a7751`: with no trial heard, no client got a row for the follow-ups. `124166e1`: the refused-then-allowed run always read as "a question or a hang".
- `27a7128f`: a new afplay after coreaudiod was ended, and a player left by a step that ended at its limit is stopped. Effect on afplay unverified.
- `2da9472a`: the list is read during four seconds of beeps, under the mark "while the alert sound plays".
- `4c4377f6`: one restart of tccd per group of rows, and the wait for it stands outside of the checks (launchd holds a job back for 10 s).
- `4c2c0078`: an earlier question is closed before ProbeN. `c66002b2`: a hanging tap gives up after 30 s, not 45.
- `60e3304a`: a hang of the permission question or of the output name is named; the watchdog of `preflight` is now its seconds + 10. `c7abd822`: `ms` holds the call alone.

## Next: what is not proven yet, and what will prove it

All at push 1 (06-54), on each of the four images:

| Assumption | Line that proves it |
|---|---|
| RoundDAudio.swift compiles | `compile-round-d-audio.log` without errors, then objects with `"ok":true` |
| `open -W` ends with the app, and the app writes its files | objects of the `check_app` calls without `no_result` |
| A row with a NULL `csreq` counts, and which client's | `facts.log`: "heard with only ...: yes" |
| The image's `access` table has the 17 columns | `facts.log`: the printed schema and no "grant FAILED" |
| A tap with the permission hears the tone (also on the Null Audio Device) | `peak_thousandths` near 200 |
| Ending UserNotificationCenter dismisses a question and coreaudiod comes back | `devices` and the taps after an "a question or a hang" fact |
| SwitchAudioSource is on the images | `facts.log`: "outputs SwitchAudioSource lists" |
| A plain program with an NSApplication is read as the player | "media get-tool" and "media stream-tool": `title=Probe` |
| The two clang lines build the adapter | `compile-media-adapter.log`, `compile-media-client.log`, "media test: exit 0" |

## What was checked for the APIs, and what could not be

- Swift names, signatures and availability read in Apple's documentation (the JSON behind developer.apple.com): `CATapDescription` initializers and properties, `CATapMuteBehavior.unmuted`, the tap, aggregate device, IO proc and property functions and constants, `AVPlayer` (`@MainActor`), `WKWebView.evaluateJavaScript` and `loadFileURL`, the MediaPlayer keys and calls.
- Headers of the macOS 26.5 SDK (alexey-lysiuk/macos-sdk): `CATapDescription.h`, `AudioHardwareTapping.h`, `AudioHardware.h` (the caller releases the CFString properties). Ownership of `kAudioTapPropertyDescription` is taken from Chromium's `catap_audio_input_stream.mm`.
- The adapter at the pinned commit: the archive's SHA256 matched, and `stream.m`, `get.m`, `test.m`, `keys.m`, `NowPlayingTest.m` and the script were read.
- **Not found or not looked up:** a documentation page for `UnsafeMutableAudioBufferListPointer`, for `AVPlayer(url:)` and for `timeControlStatus` (not used); `proc_pidpath` through `import Darwin`, `sysctl`'s Swift signature, `kAudioObjectSystemObject`'s imported type and `CGWindowListCopyWindowInfo` were written from memory or from earlier probes. `TCCAccessPreflight` and `responsibility_get_pid_responsible_for_pid` have no header: their signatures are from the facts file (AudioCap and other projects).

## Issues Encountered

None.

## User Setup Required

None.

## Self-Check: PASSED

- FOUND: .github/workflows/macos-probe.yml, xtask/data/macos-probe/RoundDAudio.swift
- FOUND: 2306dc44, f40b3edc

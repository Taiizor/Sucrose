---
phase: 06-m5-macos
plan: 26
subsystem: testing
tags: [macos, integration-tests, ci, libmpv, pmset, runner]

requires:
  - phase: 06-08
    provides: "the macOS service, the libmpv dylibs and the tone video fixture on the macOS legs"
  - phase: 06-25
    provides: "the macOS app test steps and their evidence folder"
provides:
  - "the service integration tests of apps/sucrose run on Windows and macOS; enum Need and needs() in tests/common say what a test waits for"
  - "rust.yml step 'macOS service tests that play (Round B)': six ignored tests by exact name, checked against their own log"
  - "a 30 minute limit on the Test step"
affects: [06-29, "Round C (flip Cef, WebView2, Vlc, BuiltInGif)", "Round D (flip AudioSessions, SystemData)"]

actuals:
  tokens: 18773
  tasks: 2
  commits: 2

commits: 2
plan_head_before: b2fe613b1ef622b9a487bf326cac8e2b8e73d1be
plan_head_after: 02fe9d00bc6dc743af281136107f9c0798a83e12

tech-stack:
  added: []
  patterns:
    - "A service test that needs something macOS lacks returns through needs(test, Need) right after service_runs, and prints why"
    - "An OS difference in a test is a runtime cfg!() branch, so Windows and Linux clippy compile the macOS side"

key-files:
  created: []
  modified:
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/foundation.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose/tests/engines.rs
    - apps/sucrose/tests/store.rs
    - .github/workflows/rust.yml

key-decisions:
  - "A test that needs two later rounds names the later one: the libVLC heavy pause test is Need::SystemData, not Need::Vlc"
  - "Media Foundation and Application wallpaper tests are Need::Windows (macOS gets AVFoundation, not Media Foundation)"
  - "No decision number was taken: D-080 stays the last entry of docs/DECISIONS.md"

requirements-completed: []

coverage:
  - id: D1
    description: "The settings, IPC, launcher, tray, second Portal, library, showcase, move, system, backup, restore, log, cache, culture, Use refusal and desktop icons tests run on macOS; the rest say why they do not"
    requirement: "MAC-01"
    verification:
      - kind: integration
        ref: "Windows: cargo test -p sucrose, the same passed/failed/ignored counts per test binary before and after"
        status: pass
      - kind: integration
        ref: "macOS: the Test step of rust.yml, at the push of 06-29"
        status: unknown
    human_judgment: true
    rationale: "Nothing of this has run on macOS yet"
  - id: D2
    description: "Six tests that play through libmpv run on the macOS legs in a step of their own"
    requirement: "MAC-04"
    verification:
      - kind: other
        ref: "Task 2 verify (names, order, limits of the step) and a dry run of its script with a fake cargo: pass, short count and skip cases"
        status: pass
      - kind: e2e
        ref: "rust.yml step 'macOS service tests that play (Round B)', at the push of 06-29"
        status: unknown
    human_judgment: true
    rationale: "The tests play only on a GitHub macOS runner"

duration: 16 min
completed: 2026-12-24
status: complete
---

# Phase 6 Plan 26: Service tests on macOS Summary

**The service integration tests of apps/sucrose are switched on for macOS capability by capability, with six playing tests in a CI step of their own; Windows results are unchanged and nothing has run on macOS yet.**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-24T13:04:18Z
- **Completed:** 2026-12-24T13:20:42Z
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments

- `service_runs` answers true on Windows and macOS (D-48 item 2 ends).
- `Need` and `needs` make every test left out on macOS visible, with its reason and round.
- Six tests that are ignored on Windows play on the macOS legs: loop change, brightness, stretch and layout, Stay Awake, Use between two mpv themes, restart of a renderer.
- The Test step of rust.yml has `timeout-minutes: 30` (longest leg in run 51462151886: 419 s, without these tests).

## Task Commits

1. **Task 1: settings, library, system and Portal tests on macOS** (tracer) - `f2e44633`
2. **Task 2: the tests that play through libmpv, and their CI step** - `02fe9d00`

The tracer gate re-ran the Task 1 verify command (exit 0) before Task 2 was committed. Both tasks were edited together and then split: the Task 1 verify command ran on a tree that held only the Task 1 changes.

## Runs on macOS / stays off

| File | Runs on macOS | Stays off, with its Need |
|---|---|---|
| portal.rs | welcome, engine report, memory reports, tray switch, quick toggles, second Portal, launcher, exit rule, pipe end, garbage frame, restart, settings round trips, refused image, failed write, the four Use refusals, engine choice, showcase, library moves, log bundle, clear logs/store/cache/library, Discord off, migrated start, backup, restore, the two ignored live update tests; in the new step: loop change, stretch and layout, brightness | setup close, update window, Task Scheduler (Windows); CEF tests (Cef, C); WebView2 tests (WebView2, C); GIF engine change, two-monitor GIF tests, clear cache while playing (BuiltInGif, C); volume and silent tests (AudioSessions, D); memory, processor, graphics, network, rule change, heavy pause and resume, system data (SystemData, D) |
| foundation.rs | culture, tray relabel, user agent, desktop icons read; in the new step: Stay Awake | none |
| themes.rs | export/import, save, the six creates, refused address, two imports, delete of a missing folder, the ignored bin and measurement drivers | delete of the playing theme (BuiltInGif, C) |
| engines.rs | in the new step: Use between two mpv themes, restarted renderer | libVLC (Vlc, C), libVLC heavy pause (SystemData, D), Media Foundation and Application tests (Windows) |
| store.rs | the live tests stay ignored; the auto start one takes Need::Libmpv | none |

The `startup_guard_*` tests compare strings only and are unchanged. macos_app.rs alone owns starting at login on macOS: no test here stores a startup mode there, and none turns startup off.

## What the switched tests assume on macOS

| Test (group) | Assumes | Why it holds (by reading) |
|---|---|---|
| all of them | a scratch service starts from a test binary and listens | macos_tracer.rs does so on CI; the socket is `$TMPDIR/sucrose-<uid>/<hash>.sock`, short whatever the data folder |
| all, in parallel | no shared name or state | own data folder and endpoint each; the socket folder accepts "already exists"; no start entry under SUCROSE_DATA_DIR; no test hides icons or sets the picture |
| engine report | 7 engines, libVLC ready or missing, no Media Foundation player | the list is the same on every OS; libVLC is found by files only |
| memory reports | own and test process memory, two reports within 3 s | sysinfo reads this user's processes; timer 1 s |
| second Portal, launcher | made-up pids are fine | a pid is watched only on a close |
| pipe end | the peer pid, or none | asserted only when the OS gives one |
| failed write | a save can be refused | Unix replaces by rename, so the helper makes the folder read-only too; runners are not root |
| exit, tray, relabel | the menu bar icon comes and goes, the log says "tray menu updated" | tray and menu code are shared; the icon is built before the first event |
| Use refusals | no rule holds the wallpaper, same gate | the playable list is the same; a .bat source is refused before anything OS specific |
| desktop icons | test and service read the same Finder preference | read only |
| migrated start, restore, reset | classic folders in $TMPDIR, no startup work | paths are compared inside one data folder; restore and reset write settings and Properties only |
| system actions | only the logs and cache files the test made | clear library of an empty library moves nothing |
| themes create | cover and preview | Quick Look waits at most 30 s and falls back to the default; video preview is the default without Media Foundation |
| video create | the tone video | the helper now takes target/tone-video, where the macOS legs make it |
| loop change | tone video on mpv | scratch service; the classic folder of a Mac is Sucrose's own data folder |
| stretch and layout | GIF on mpv, work area differs from the display | earlier runner logs show the menu bar (work top 25 or 31) |
| Stay Awake | `pmset -g assertions` lists the service's display assertion | awake.rs takes PreventUserIdleDisplaySleep; macos_reads.rs reads it by pid and name |
| two mpv tests | the tone AVI passes for an H.264 clip; `kill -9` on a renderer | mpv probes the content; kill_process has a macOS arm |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The failed-write test would not have failed a write on macOS**
- **Found during:** Task 1 (reading `write_atomic`)
- **Issue:** a read-only file does not stop a rename over it on Unix, so the Portal would have got Changed.
- **Fix:** `ReadOnly` also makes the folder read-only on Unix and restores the old permissions.
- **Committed in:** `f2e44633`

**2. [Rule 3 - Blocking] themes.rs looked for the tone video only in the Windows fixture folder**
- **Found during:** Task 2
- **Issue:** `themes_create_a_video_theme_through_the_service` would have panicked on macOS.
- **Fix:** on macOS the helper takes `tone_video_file()`.
- **Committed in:** `02fe9d00`

**3. [Orchestrator note] Time limit on the Test step and wider waits**
- `START_TIMEOUT` 10 to 30 s, `EXIT_TIMEOUT` 10 to 30 s, `EVENT_TIMEOUT` 5 to 20 s, engine starts 30 to 60 s, and the shorter waits inside the tests. No asserted value or bound of product behavior changed (the 3 s and 1 s checks stay).

### Choices the plan did not spell out

- `themes_delete_of_the_playing_theme_is_refused` is off (BuiltInGif), although mpv would play its GIF as a fallback: its service is set to the built-in renderer.
- The two ignored live update tests got no Need: no variant fits (the updater is Round E on macOS), no step runs them, and they read the real server.
- The new step stands after "macOS login item that starts nothing (Round B)".
- `gsd-tools` was run with `bun`, not `node`.

**Total deviations:** 3 (1 bug, 1 blocker, 1 asked). **Impact:** test and CI files only; no product code changed.

## Names later plans rely on

No plan name was renamed. New: `Need` (Windows, Cef, WebView2, Vlc, BuiltInGif, AudioSessions, SystemData, Libmpv) and `needs` in `apps/sucrose/tests/common/mod.rs`; `web_engine_need` in portal.rs; `execution_state` and `power_assertions` in foundation.rs; the step "macOS service tests that play (Round B)", its line `macos service tests: 6 of 6 passed, none skipped` and `target/macos-app/service-tests.log` in the artifact `macos-app-<os>`.

## Verification: what was run and what was only read

- **Run on Windows:** both task verify commands (exit 0; the native Linux clippy of the whole workspace in the container with rustc 1.100.1 is part of the second); `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test -p sucrose --no-fail-fast` before and after with the same counts (1313/2 ignored, engines 3/26, foundation 7/1, manifest 2, portal 60/45, store 2/6, themes 15/3).
- **Run as a dry run:** the new step's script under bash with a fake cargo (pass, wrong count, skip).
- **Compiled, not run:** the six ignored tests.
- **Only read:** everything macOS does. No `#[cfg]` arm was added, so there was nothing to type-check by another route.
- Not run: `cargo test --workspace` (the orchestrator's gate). No Sucrose app was started outside the test processes; no `sucrose.exe` was left running. `Cargo.lock` is unchanged.

## Next

Not proven until the push of 06-29. The lines that prove it are `test <name> ... ok` and `<test>: skipped on macOS, ...` in the "Test" step, and `macos service tests: 6 of 6 passed, none skipped` in the new one. Read these first, they are the least certain:

1. `memory_reports_arrive_while_connected`: two reports within 3 s on a loaded Intel runner.
2. `stay_awake_holds_while_a_wallpaper_plays`: the process name `pmset` prints for this service was not seen (the assertion name is the second match); it prints every line it counts.
3. The two mpv tests in engines.rs assert that no renderer log holds ERROR; what libmpv reports on a runner without GPU was seen only for plain playback.
4. `a_stretch_and_a_layout_change_...`: that mpv logs "stretch changed" for a GIF on macOS.
5. `a_culture_change_relabels_the_tray_within_a_second`: the 1 s bound with services starting beside it.
6. `themes_create_a_gif_theme_through_the_service` and the video create: Quick Look on a busy runner.
7. The duration of the Test step under its new 30 minute limit.

## User Setup Required

None.

## Known Stubs

None.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-24*

## Self-Check: PASSED

The commits `f2e44633` and `02fe9d00` are ancestors of HEAD and the files named above exist.

## Post-execution review

A review of `b2fe613b..c9ca1b81` found one blocker, three warnings and a note. Each finding was checked in the code first; all four held.

| Finding | What was wrong | Fix |
|---|---|---|
| 1, blocker | Only on macOS the service reads its start entry at every start, and the answer (`PortalEvent::Startup`) goes to the Portal registered by then. 11 strict reads (nine tests in portal.rs, two in foundation.rs) would have got it in place of their own answer. | `e9b56c89`: `PortalClient::next_event` skips a Startup on macOS only. The service keeps sending it; its comment said that no Portal could be there and is corrected. |
| 2, warning | `next_event` started its 20 s again with each event it skipped, and a Portal gets a Memory report every second, so a missing answer never ended a wait. The loops had the same gap. | `a965f535`: one limit for each whole wait. A failed wait names what it waited for, and the client prints the last ten events with their times. |
| 3, warning | The 30 s of `EXIT_TIMEOUT` are longer than the 20 s after which a closing service gives up on a hanging startup request (`STARTUP_EXIT_WAIT_MS`), which 10 s had caught on Windows. | `85b80cdc`: 30 s on macOS only, 10 s elsewhere. On macOS such a hang shows only in the service log ("the startup request did not end in time"). |
| 4, warning | The logs of the service tests' scratch services were not uploaded, and a start that ran out of time printed none. | `7e5cec1e`: the collect step copies them, and a scratch service whose test fails prints the last 40 lines of its log on any OS. |

No other strict read has the trap of finding 1: themes.rs, engines.rs and store.rs wait for their own answer and skip the rest, a second Portal is never registered, and the other events the service sends unasked need a wallpaper, a check for updates or a change.

Beyond the findings: the answer to a launcher was read with no limit at all in two tests that run on macOS, and now has one (`launch_reply`).

**New names** in `apps/sucrose/tests/common/mod.rs`: `PortalClient::wait_for(what, limit, pick)`, `PortalClient::next_event_before(deadline)`, `ANSWER_TIMEOUT` (30 s), `launch_reply`, `print_log_end` (called when a `TestService` is dropped by a failing test). **Gone:** `PortalClient::next_event_any` (`wait_for` sees every event), and portal.rs's own copies of `use_theme`, `open_properties` and `wait_for_engines`, which it now takes from tests/common. New in the artifact `macos-app-<os>`: `service-tests/<scratch folder>/Log`.

**For 06-29, in the macOS logs:**

1. After a failed test, read its lines "the service sent this Portal ..." and "the last N of M lines of the service log in ..." first, then `service-tests/<scratch folder>/Log` in the artifact.
2. A Startup among those events is expected on macOS and is no failure by itself.
3. Note 5 of the review, not fixed: on macOS interprocess creates a socket and sets close-on-exec in two calls, so a process that another test starts in that moment can inherit a client connection, and the service then does not see that Portal leave. One exit test that fails once after its 30 s points there.

**Run on Windows:** `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p sucrose --no-fail-fast` with the same counts as before (1313/2 ignored, engines 3/26, foundation 7/1, manifest 2, portal 60/45, store 2/6, themes 15/3), then portal and foundation five times more without a failure. The python checks of both task verify commands pass. Temporary tests, removed again, showed the output of a wait that ends, a strict read that ends after 20 s of Memory reports, a service that died and a start that ran out of time, and that a passing test prints none of it. **In containers:** clippy of the whole workspace on native Linux (rustc 1.100.1), and the script of the collect step under bash 3.2 with and without scratch folders. **Only read:** everything macOS does; the changes are `cfg!()` branches, so they compile on every OS.

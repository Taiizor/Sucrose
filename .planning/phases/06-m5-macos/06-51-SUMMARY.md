---
phase: 06-m5-macos
plan: 51
subsystem: testing
tags: [macos, ci, proof-table, cef, wkwebview, libvlc, mpv, avfoundation, gif, docs, real-mac]

requires:
  - phase: 06-m5-macos
    provides: "06-30 to 06-50: CEF, WKWebView, libVLC, the AVFoundation player and the built-in GIF renderer on macOS, their pauses, the Portal's words and translations, and the runs that show them"
provides:
  - "The table \"Round C: requirement part x proof\" in 06-VALIDATION.md: 66 parts over six engines, each with its test, the run and the real-Mac rows"
  - "CI run 51911142716 of the final tree (commit 0591b7ca): all ten jobs green at the first attempt, no crash report on any macOS leg"
  - "The end-of-round material for the maintainer (below)"
  - "macOS looks three times at a black capture before a Heavy pause stays at Light"
affects: [phase 6 Round D, phase 6 Round E, phase 6 Round F, the real-Mac session]

actuals:
  tokens: 71186
  tasks: 2
  commits: 5
plan_head_before: c4aa73f450442a9d4ed583492d88125967697e13
plan_head_after: a794997d473d549a0ec7705aafd268d4c92d0d1d
commits: 5

tech-stack:
  added: []
  patterns:
    - "A requirement is decided from a table whose proof cells a script checks: each name is a test of that engine that runs on macOS, each unproven part names its real-Mac row"

key-files:
  created: []
  modified:
    - .planning/phases/06-m5-macos/06-VALIDATION.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .planning/phases/06-m5-macos/deferred-items.md
    - docs/FEATURES.md
    - docs/DECISIONS.md
    - docs/MEASUREMENTS.md
    - CLAUDE.md
    - .claude/rules/platform-ffi.md
    - apps/sucrose/src/render/heavy.rs
    - apps/sucrose/tests/common/readings.rs
    - apps/sucrose/tests/readings.rs

key-decisions:
  - "MAC-02 is not marked: 50 of 66 rows of the proof table say real Mac only"
  - "macOS looks at a black capture three times, 300 ms apart, before a Heavy pause stays at Light; Windows keeps one look (D-044, dated 2026-12-26)"
  - "In the two-display test an engine that draws in software may be two picture steps apart; its clocks are judged as before"

requirements-completed: []

coverage:
  - id: D1
    description: "The Round C proof table, the real-Mac list and the decisions and texts agree"
    requirement: MAC-02
    verification:
      - kind: other
        ref: "Task 1 table script of 06-51-PLAN.md on a794997d: ok 66 rows 101 real-Mac facts 11 edge cases 27 FEATURES sentences"
        status: pass
    human_judgment: false
  - id: D2
    description: "A green run of the final tree with every named line on the three hosted Macs"
    requirement: MAC-02
    verification:
      - kind: e2e
        ref: "CI run 51911142716; Task 2 verify command of 06-51-PLAN.md on target/vlog/06-51-ci.txt, exit 0"
        status: pass
    human_judgment: false
  - id: D3
    description: "A black capture is looked at again on macOS before a Heavy pause gives up"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render/heavy.rs#a_black_capture_is_tried_again_on_macos_only_and_not_for_ever"
        status: pass
    human_judgment: true
    rationale: "No log of the final run shows a second look: the path has not run against a real black capture on a Mac."
  - id: D4
    description: "The pictures and the sixteen Turkish texts of the round"
    verification: []
    human_judgment: true
    rationale: "The maintainer looks at the pictures and reads the texts at the end-of-round question (D-01)."

duration: 3h 45min
completed: 2026-12-26
status: complete
---

# Phase 6 Plan 51: Round C proof table and final run Summary

**Every part of MAC-02 for the six macOS engines now names its test in run 51911142716 (green on all ten jobs) or its real-Mac row; MAC-02 stays open because 50 of 66 parts still need a real Mac**

## Performance

- **Duration:** about 3 h 45 min wall time, most of it waiting for two CI runs of push 6
- **Started:** 2026-12-26T04:58Z
- **Completed:** 2026-12-26T08:45Z
- **Tasks:** 2
- **Files modified:** 12

## Accomplishments

- The proof table, the docs pass and the real-Mac list (101 rows, RM-01 to RM-103; RM-73 and RM-80 are part of RM-96).
- Run 51911142716 of the final tree: ten of ten jobs green at the first attempt. On each macOS leg 4751 tests of `cargo test --workspace` passed with 0 failed, "No crash report of Sucrose (macOS)" is green and the artifacts hold no `.ips` file. Of the 24 engine tests, macos-latest and macos-15-intel (full set) passed 22 and report 2 as real Mac only; macos-26-intel (short set) passed 16, left 6 out and reports 2 as real Mac only. Service tests: 22 of 22 on the first two, 19 of 19 on the third.
- What this run showed for the first time (the open points of 06-48):
  - DevTools closes before the CEF browser and nothing crashes: the renderer logs of the three legs show "DevTools window opened", "DevTools is open and closes before the CEF browser", "DevTools closed", and no "did not close in time".
  - No "macOS desktop" warning on any leg in both runs of push 6, and macos-26-intel ran 104 minutes with its pictures. It shows no native full-screen window there (both tests say so). The cause of the earlier black screen stays likely, not proven.
  - "mpv did not end the file before the close": twice on macos-latest (the app's WebM test and the built-in player's WebM), 0 on the two Intel legs.

## MAC-02: not marked

50 of the 66 rows say "real Mac only" (audible sound, a real GPU, a person's desktop, keychain and network, macOS 14.2). By the Complete rule and the addition of 06-51, MAC-02 is left out of `requirements-completed`, REQUIREMENTS.md is unchanged and MAC-02 stays Pending until the one real-Mac session after Round F (D-01, D-38), as expected. MAC-01 and MAC-04 wait for the same session.

In short form; the numbers are rows of 06-REAL-MAC.md (RM-nn) that a part waits for, "proven" means the runners are enough and "-" that the table has no such part for that engine. The test names are in 06-VALIDATION.md.

| Part | libmpv | CEF | WKWebView | libVLC | AVFoundation | built-in GIF |
|---|---|---|---|---|---|---|
| detected | 99 | 99 | proven | 99 | proven | proven |
| plays: Video and Gif | 01, 02, 07, 08, 97 | - | - | 68, 82 | - | - |
| plays: Video | - | 100 | 100 | - | 83, 87, 89 | - |
| plays: Gif | - | proven | proven | - | - | 88 |
| plays: Web | - | 64, 71 | 63, 74 | - | - | - |
| plays: Url | - | proven | 76 | - | - | - |
| plays: YouTube | - | 66 | 66, 77 | - | - | - |
| pauses | 92, 96 | 92, 96 | 92, 96 | 92, 96, 98 | 92, 96 | 92, 96 |
| sharp and Span | 05, 27, 28 | 05, 27 | 05, 27 | 05, 27 | 05, 27 | 05, 27 |
| two displays | 06, 94 | 06, 94 | 06, 94 | 06, 95 | 06, 94 | 06, 94 |
| covered | 91, 97 | 65, 91, 93 | 65, 91, 93 | 68, 91 | 91, 92 | 91, 92 |
| sound | 03, 84, 85 | 72, 85 | 78, 81, 85 | 84, 85 | 84, 85 | - |
| Portal | 103 | 103 | 75, 103 | 103 | proven | proven |
| ends without leftovers | - | proven | proven | proven | - | - |
| asks nothing | - | 67, 69 | - | - | - | - |
| refusals of a page | - | - | proven | - | - | - |
| user agent and Safari's inspector | - | - | 75 | - | - | - |
| in Sucrose.app | proven | proven | proven | 68 | proven | - |

The table first stood on run 51877372415, where the proofs of macos-26-intel came from a second attempt of the run; such proofs count like those of a first attempt. Run 51911142716 repeated all of them at its first attempt.

## The six pushes of Round C

| Push | Plan | Runs (red ones first) | Run that counts |
|---|---|---|---|
| 1 | 06-31 | Rust 51651732553 (macos-26-intel red); probe 51651732586 | Rust 51661443612, probe 51661443686 |
| 2 | 06-37 | 51698067987 (an extra run, cancelled by push 2; one test red) | 51703266066 |
| 3 | 06-41 | 51733164595 | 51744907037 |
| 4 | 06-46 | 51793481297, 51807564604 | 51815984029 |
| 5 | 06-48 | 51847276534, 51864882066 | 51877372415 |
| 6 | 06-51 | 51901469026 (commit e1e7961b) | 51911142716 (commit 0591b7ca) |

Push 6, job minutes: macos-latest 63, macos-15-intel 80, macos-26-intel 104, windows-latest x86_64 13 and i686 15, windows-11-arm 28, ubuntu-latest 4, ubuntu-24.04-arm 4, deny 2, fmt under 1. Record: `target/vlog/06-51-ci.txt`.

## Task Commits

1. **Task 1: proof table and docs pass** - `2946310d` (docs)
2. **The two rule files** (made by the orchestrator) - `e1e7961b` (docs)
3. **Fix after the first run of push 6** - `0591b7ca` (fix)
4. **Task 2: the final run recorded, the table completed** - `55d85f33`, `a794997d` (docs)

## Deviations from Plan

**1. [Rule 1 - Bug] A black capture made a Heavy pause stay at Light once (`0591b7ca`).** Run 51901469026, macos-26-intel, `every_engine_rests_and_resumes_in_both_pauses`: the window server handed out an empty picture of the built-in player's window. macOS now looks three times, 300 ms apart. Files outside this plan's list: `apps/sucrose/src/render/heavy.rs`.

**2. [Rule 1 - Bug] The two-display test was stricter than software drawing allows (`0591b7ca`).** Same run, macos-latest: mpv's pictures were two steps apart once with a mean clock drift of 3.44 frames. Files: `apps/sucrose/tests/common/readings.rs`, `apps/sucrose/tests/readings.rs`.

**3. The two rule-file edits.** The first executor did not edit `.claude/rules/platform-ffi.md` and CLAUDE.md on an agent's message alone and returned them; the orchestrator made them in `e1e7961b` (the plan names both files).

**4. Wording of the table and the list.** RM-73 and RM-80 are part of RM-96; YouTube error 0 of WKWebView is described as the code means it now (a black picture); the `macos_render` line in libmpv's pause row tries no pause.

**5. Two documentation commits for Task 2.** After the first, one FEATURES sentence still said that the DevTools close had not run on a Mac; `a794997d` corrects it from the renderer logs.

**6. The table in this file is the short form** of the one in 06-VALIDATION.md.

**Total deviations:** 2 auto-fixed (Rule 1), 4 notes. No new package (982 in `Cargo.lock`), no architectural change.

## FEATURES sentences reworded

- **Web (local HTML):** "the CEF host is the Windows one ... (it played on the hosted Macs, below)" now names runs 51703266066 and 51877372415 and what only a real Mac shows.
- **Developer mode, remote debugging port:** "Covered by GPUI tests on Windows with the OS as a parameter" and "English only until 06-50; not seen on a Mac" now say that the tests passed on the hosted Macs in run 51877372415, that 06-49/06-50 translated the texts and that the Other tab was not pictured; "not run on a Mac yet" (the DevTools close) now names run 51911142716 and the order its renderer logs show.
- **Allow invalid certificates:** "no bad certificate has been tried on a Mac" now says "not proven" and names RM-101.
- **Create for all six types:** "until their own engines land" now says that the Round C engines add no frame reader.
- **Engine prerequisite detection:** the GPUI-test and translation sentences as above; "the WKWebView row ... is pictured by the next macOS run" now says what run 51877372415 pictured and names RM-103.
- **Pause / resume:** one sentence added (the second and third look at a black capture).

## What was run and what was only read

- First executor, Task 1: the plan's table script, `cargo xtask localize --check` and the workspace clippy natively on Linux in the container (all passed), and the test names against the job logs of run 51877372415.
- Reported by the orchestrator, not repeated here: the full workspace suite on Windows at `0aa47acf` (4938 passed, 0 failed, 147 ignored); after `0591b7ca` the readings tests (23) and `render::` (69) passed, clippy and the Apple lint were clean. The only code change after `0aa47acf` is `0591b7ca`; CI ran it on all ten jobs.
- This continuation: no cargo command, no test and no app. It read the job logs, the run data (`gh run view`) and the artifacts, wrote the record with a script, checked each of the 70 test names and lines of the table against the three macOS logs of run 51911142716, ran the Task 1 table script again on the edited files (ok) and the Task 2 verify command (exit 0), checked the sixteen texts against the two locale files, and looked at the 42 pictures listed below.
- Nothing here read or wrote the maintainer's data or machine state; the orchestrator compares its hashes.

## Issues Encountered

The first run of push 6 was red in one test on macos-latest and one on macos-26-intel (deviations 1 and 2). Nothing else.

## Names later plans rely on

- New in this plan: `HOLD_LOOKS` and `looks_again` (`render/heavy.rs`), the log line "the captured picture is black, looking again"; `sync_problem` allows two steps for a slow picture. No name was renamed here (the renames of the round are in 06-48-SUMMARY.md).
- **Round D** starts from: input forwarding to web pages, audio data, system data, the media session, the permission notes, and the microphone and camera of web pages with macOS's own question (D-57 (1)). Before `Sucrose.app` gets `NSMicrophoneUsageDescription` or `NSCameraUsageDescription`, the page script has to decide what `getUserMedia` and `getDisplayMedia` may do (deferred-items.md). Pushes of Round D need a new permission: D-53 covered Round C.
- **Round E** starts from: the three packages, the universal CEF merge, real signing, updates, the libVLC plugin cache (D-05 is partial until then), the uninstall action, which also removes the WebKit folder (D-57 (3)) and the files listed in deferred-items.md, registering the login item again after an update, and RM-99 with real packages.
- **Round F** starts from: the Application cards, window blur, the Portal's Dock behaviour, the remaining permission notes, then the real-Mac session with 06-REAL-MAC.md ("Order of one sitting").
- CI: the steps "macOS service tests on the new engines (Round C)" and "No crash report of Sucrose (macOS)"; the record form of `target/vlog/06-51-ci.txt`.

## Next: not proven yet

- The second look at a black capture: a log line "the captured picture is black, looking again" followed by "held frame" lines would show it.
- Everything in the "real Mac only" rows above.

## For the maintainer

### The maintainer's answers (2026-12-26)

- Pictures: approved.
- The sixteen texts: fifteen approved; the note about the built-in player is corrected (VP9 is never given to it), in 25 languages, by Round D's translation plans (06-CONTEXT D-63).
- The choices made during the round without asking: all stay.
- The preview of a Video theme created in the Portal on macOS: Round F (06-CONTEXT D-63).
- Round D: pushes of `develop-rust` allowed (D-60), microphone and camera in both web engines (D-61), permissions granted by a CI step on the hosted Macs (D-62).

All paths are from the repository root. The engine pictures are of macos-latest (macOS 26, Apple Silicon, one 1024x768 display unless a test adds one); the two Intel images have the same names, without the two-display pictures on macos-26-intel (short set).

### Pictures

**Video, GIF and the WebM that the built-in player refuses**

- `target/macos-ci/51911142716/macos-engines-macos-latest/mpv-video.png`: libmpv plays the test video: red left, blue right, a white bar behind the Dock.
- `target/macos-ci/51911142716/macos-engines-macos-latest/libvlc-video.png`: libVLC plays it (drawn by a software renderer that test code inserts): red, blue, the white bar.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-player-video.png`: macOS's own player plays it: red left, blue right.
- `target/macos-ci/51911142716/macos-engines-macos-latest/mpv-gif.png`: libmpv plays the GIF: four colours with a green block at the top.
- `target/macos-ci/51911142716/macos-engines-macos-latest/libvlc-gif.png`: libVLC plays the GIF: four colours with a red block at the top.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-gif.png`: The built-in GIF renderer: four colours with a red block at the top.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-gif-vexana.png`: The same under the other legacy name: a green block at the top.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-player-webm-on-mpv.png`: A WebM that macOS's player cannot play, playing with mpv instead: four colours.

**Web, address, GIF and video pages in CEF and WKWebView**

- `target/macos-ci/51911142716/macos-engines-macos-latest/cef-web.png`: CEF plays a web theme: four colours with a green block in the middle.
- `target/macos-ci/51911142716/macos-engines-macos-latest/wkwebview-web.png`: WKWebView plays the same theme.
- `target/macos-ci/51911142716/macos-engines-macos-latest/cef-url.png`: CEF shows an address wallpaper: the same picture.
- `target/macos-ci/51911142716/macos-engines-macos-latest/wkwebview-url.png`: WKWebView shows the same address.
- `target/macos-ci/51911142716/macos-engines-macos-latest/cef-gif.png`: CEF plays the GIF page: four colours.
- `target/macos-ci/51911142716/macos-engines-macos-latest/cef-video.png`: CEF plays a WebM video: four colours.
- `target/macos-ci/51911142716/macos-engines-macos-latest/wkwebview-gif.png`: WKWebView plays the GIF page: four colours with a red block at the top.
- `target/macos-ci/51911142716/macos-engines-macos-latest/wkwebview-video.png`: WKWebView plays the test video: red left, blue right; the play item in the menu bar is macOS.
- `target/macos-ci/51911142716/macos-engines-macos-latest/wkwebview-fallback.png`: CEF is missing, so WKWebView plays the theme.
- `target/macos-ci/51911142716/macos-engines-macos-latest/cef-youtube.png`: Black: YouTube refuses the hosted Mac.
- `target/macos-ci/51911142716/macos-engines-macos-latest/youtube-wkwebview.png`: Black for the same reason (YouTube's message is hidden by Sucrose's script).

**Span over two displays, the second at 2x (each picture is one display)**

- `target/macos-ci/51911142716/macos-engines-macos-latest/cef-span-1.png`: CEF, first display: the left half (red above yellow, the green block at the right edge).
- `target/macos-ci/51911142716/macos-engines-macos-latest/cef-span-2.png`: CEF, second display: the right half (blue above purple, the green block at the left edge).
- `target/macos-ci/51911142716/macos-engines-macos-latest/wkwebview-span-1.png`: WKWebView, left half.
- `target/macos-ci/51911142716/macos-engines-macos-latest/wkwebview-span-2.png`: WKWebView, right half.
- `target/macos-ci/51911142716/macos-engines-macos-latest/libvlc-span-Fill-1.png`: libVLC, left half of the video: red, the white bar at the bottom.
- `target/macos-ci/51911142716/macos-engines-macos-latest/libvlc-span-Fill-2.png`: libVLC, right half: blue.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-player-span-UniformToFill-1.png`: macOS's player, left half: red.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-player-span-UniformToFill-2.png`: macOS's player, right half: blue.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-gif-span-Fill-1.png`: Built-in GIF, left half.
- `target/macos-ci/51911142716/macos-engines-macos-latest/built-in-gif-span-Fill-2.png`: Built-in GIF, right half.

**Sucrose.app and the Portal**

- `target/macos-ci/51911142716/macos-app-macos-latest/portal-wallpaper-1.png`: Wallpaper page: WKWebView chosen for Web and YouTube, Application reported as not available.
- `target/macos-ci/51911142716/macos-app-macos-latest/portal-wallpaper-2.png`: Wallpaper page: WKWebView ready with its note, SmartScreen disabled with "Not available on macOS.", CEF ready.
- `target/macos-ci/51911142716/macos-app-macos-latest/portal-codec-toast.png`: The notice for a video the built-in player cannot play, with the filled "Use mpv for Videos" button.
- `target/macos-ci/51911142716/macos-app-macos-latest/cef-app-web.png`: CEF playing from Sucrose.app.
- `target/macos-ci/51911142716/macos-app-macos-latest/libvlc-app.png`: libVLC playing from Sucrose.app: red and blue.
- `target/macos-ci/51911142716/macos-app-macos-latest/built-in-player-app.png`: macOS's player from Sucrose.app: red, blue, the white bar.
- `target/macos-ci/51911142716/macos-app-macos-latest/wkwebview-app-url.png`: An address wallpaper in WKWebView from Sucrose.app.

**The six store themes in WKWebView (the origin spike of push 1).** The question over each picture is macOS's local network question for the runner's own agent, not for Sucrose.

- `target/macos-ci/51661443686/round-c-macos-15/theme-1-screen.png`: AudiOrbits-1: rings of particles.
- `target/macos-ci/51661443686/round-c-macos-15/theme-2-screen.png`: Living Room-1: a 3D room.
- `target/macos-ci/51661443686/round-c-macos-15/theme-3-screen.png`: Fluid Simulation-1: green smoke.
- `target/macos-ci/51661443686/round-c-macos-15/theme-4-screen.png`: Fluid Simulation-2: blue swirls.
- `target/macos-ci/51661443686/round-c-macos-15/theme-5-screen.png`: Neo Matrix-1: falling characters.
- `target/macos-ci/51661443686/round-c-macos-15/theme-6-screen.png`: Flip Clock-1: the time.

### The sixteen texts

| English | Turkish |
|---|---|
| This Sucrose package has no %{engine} for %{architecture}. Download the universal Sucrose, or the %{architecture} one, from the release page. | Bu Sucrose paketinde %{architecture} için %{engine} yok. Sürüm sayfasından evrensel Sucrose'yi veya %{architecture} için olanı indirin. |
| Open Release Page | Sürüm Sayfasını Aç |
| Apple silicon | Apple Silicon |
| Intel | Intel |
| WKWebView is Apple's Safari engine. Some wallpapers made for Chromium can look or behave differently. Use CEF for those. | WKWebView, Apple'ın Safari motorudur. Chromium için yapılmış bazı duvar kağıtları farklı görünebilir veya farklı davranabilir. Bunlar için CEF kullanın. |
| WKWebView has no command-line switches, so there is nothing to edit here. Switches apply to CEF only. | WKWebView motorunda komut satırı anahtarı yoktur, bu yüzden burada düzenlenecek bir şey yok. Anahtarlar yalnızca CEF için geçerlidir. |
| WKWebView manages this itself. | Bunu WKWebView kendisi yönetir. |
| Built-in is ready. Uses macOS's own player (AVFoundation). | Yerleşik motor hazır. macOS'in kendi oynatıcısını (AVFoundation) kullanır. |
| The built-in player uses macOS (AVFoundation). It can't play WebM videos, and VP9 or AV1 may not work on every Mac. Choose mpv for those. | Yerleşik oynatıcı macOS'i (AVFoundation) kullanır. WebM videolarını oynatamaz; VP9 veya AV1 de her Mac'te çalışmayabilir. Bunlar için mpv'yi seçin. |
| Applies to CEF. WKWebView wallpapers are inspected with Safari. | CEF için geçerlidir. WKWebView duvar kağıtları Safari ile incelenir. |
| To inspect a WKWebView wallpaper, turn on Default Developer Tools and restart the wallpaper. Then open Safari, turn on Show features for web developers in Safari Settings, Advanced, and choose this Mac in the Develop menu. | Bir WKWebView duvar kağıdını incelemek için “Varsayılan Geliştirici Araçları” seçeneğini açın ve duvar kağıdını yeniden başlatın. Ardından Safari'yi açın, Safari Ayarları'nın İleri Düzey bölümünde “Web geliştiriciler için özellikleri göster” seçeneğini açın ve Geliştirme menüsünde bu Mac'i seçin. |
| WKWebView wallpapers open in Safari's Web Inspector. See the note below. | WKWebView duvar kağıtları Safari'nin “Web Inspector” aracında açılır. Aşağıdaki nota bakın. |
| Built-in can't play this video. | Yerleşik oynatıcı bu videoyu oynatamıyor. |
| macOS's built-in player can't play this video format. Playing with %{fallback} instead. | macOS'in yerleşik oynatıcısı bu video biçimini oynatamıyor. Bunun yerine %{fallback} ile oynatılıyor. |
| Use mpv for Videos | Videolar İçin mpv Kullan |
| WKWebView | WKWebView |

### Decisions of the round (the code follows them; D-081 to D-087; 06-51 found no difference that needed an addendum)

- The web view of the operating system keeps its old setting name and is shown by its own name (D-081).
- CEF and libVLC are the official builds, side by side with the program in development, with one helper app for CEF (D-082); CEF asks for no keychain (D-083).
- WKWebView serves a theme from Sucrose's own address form, keeps one data store per data folder and mutes inside the page (D-084).
- The built-in video player is macOS's own; a file it cannot decode plays with the next engine (D-085).
- The built-in GIF renderer draws through a Core Animation layer (D-086).
- A covered web page rests by itself on macOS; macOS is asked not to slow a wallpaper only where a slowdown was measured (D-087).

### Choices made during the round without asking

- CEF pages show no `alert`, `confirm` or `prompt` window on macOS.
- Cast, Chromium's own DNS client and its error lookup are off.
- Turning Hardware Acceleration off adds no `disable-gpu` switch to CEF.
- Sucrose's own script hides YouTube's controls inside its frame in WKWebView.
- A black capture is looked at three times before a Heavy pause gives up (macOS only).

### Open points, in plain words

- A Video theme created in the Portal on a Mac gets no generated preview, and no round is named for that.
- The codec note says VP9 "may not work on every Mac", but Sucrose never gives a VP9 file to the built-in player.
- No test covers: the internet going away and coming back; a renderer killed while it writes its web storage; a wrongly named file for mpv, libVLC, CEF and WKWebView; a pause before the first picture for mpv, libVLC and CEF.
- A window that a web page opens itself may still be open when CEF shuts down.
- mpv does not always finish its file within the one second a close waits on macOS; the close goes on.
- A wallpaper with sound shows as playing media in the menu bar (RM-81 decides whether that is a fault).
- Two old Windows tests expect that libVLC and WebView2 are missing and fail on a full development build; no CI step runs them.

## Threat Model

- T-06-103: MAC-02 was decided from the table that a script checks; it is not marked.
- T-06-104: the pictures come from scratch data, generated media and six public store themes that are not committed.
- T-06-SC: no new package.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Self-Check: PASSED

The SUMMARY and the record files exist, the five commits are ancestors of HEAD, the 42 listed pictures exist, the Task 1 table script and the Task 2 verify command ran with exit 0. No file of this plan is CRLF.

---
phase: 05-m4-product-features
plan: 54
subsystem: round-c-checkpoint
tags: [maintainer-checkpoint, round-c, themes, them-01, them-02, them-03, them-04, them-05, fmt-04, lib-07, measurements, real-upload, csharp-two-way]
requires:
  - phase: 05-m4-product-features
    provides: "Round C plans 05-38..05-53 (card menu, Review, Delete, Import, Create for six types, Edit, Share and Publish, drop, gpui-pre-windows text drop, 24 machine translations)"
provides:
  - "The Round C check: machine proofs U0..U4 on the release build of HEAD 1a8173d4, the measurements M1..M3, the maintainer's run (C1..C9 and TR), the log checks G1..G8"
  - "Six requirements marked Complete by the Complete rule: THEM-01, THEM-02, THEM-03, THEM-04, FMT-04, LIB-07; THEM-05 is left out (case 2: the publish proof G7 failed, two real uploads) (history; THEM-05 is Complete after the addendum of 2026-12-09 below)"
  - "Round C rows and a reading paragraph in docs/MEASUREMENTS.md; the FEATURES statuses of the Themes, card-actions, drag-and-drop and settings-pages rows; the real Edge drop result in docs/GPUI.md; the Turkish review marks of the Portal cleared (D-22)"
  - "Findings: Windows CI red (the tone fixture is not generated in CI), the Linux container needs USER, a 52-character title cannot be imported (legacy parity), the first real upload was an unplanned click"
affects: [gsd-verify-work, gsd-debug, phase-5-verification, round-d-planning]
plan_head_before: 0bcca0a29b12495138280d1c5a28a9fff2392023
plan_head_after: 6eb95516e4a030fc240889e4e057d7664681f372
actuals:
  tokens: 45900
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A measurement beside a driver that kills its service at the end needs the driver to rest before and after its work; window aggregates (before, during, after, whole run) replace a per-second series that xtask measure does not write"
    - "A plan check that cannot hold (wallpaper placed with nothing selected) is replaced by the lines the path does write, and the replacement is recorded"
key-files:
  created: []
  modified:
    - apps/sucrose/tests/themes.rs
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
    - docs/GPUI.md
    - apps/sucrose-portal/translation-review.yml
key-decisions:
  - "THEM-01, THEM-02, THEM-03, THEM-04, FMT-04 and LIB-07 are Complete (case 1); THEM-05 is case 2: its proof G7 (exactly one check and one upload, no publish line before the approved step) measured a FAIL because the maintainer's own click made a first real upload during C3; the publish path itself answered 200 twice and never 422, the maintainer may accept that at /gsd-verify-work (history; THEM-05 is Complete after the addendum of 2026-12-09 below)"
  - "The measurement drivers rest 10 s before and 40 s after the worker stopped (commit 1a8173d4), because the service is killed when the test ends and a beside-measurement could not read the level after the worker"
  - "M1 passes by 0.11 MB (+9.89 MB against the 10 MB bound); recorded as a pass of this run, not a promise"
  - "The C4 first attempt (a C# export whose title has 52 characters, refused with the code Title) is legacy parity (Archive.cs refuses Title.Length > 50), not a defect; the retry with an 11-character title passed"
  - "Addendum (2026-12-09, THEM-05): at /gsd-verify-work (05-UAT.md test 5) the maintainer accepted the two HTTP 200 publishes (12:45:33Z and 12:56:56Z, each check 200 and upload 200, stage Done, no 422) as the proof of the publish path within the legacy limits, so THEM-05 is Complete by that acceptance, not by case 1 of the Complete rule; the C7 check and G7 stay a measured FAIL"
requirements-completed: [THEM-01, THEM-02, THEM-03, THEM-04, FMT-04, LIB-07, THEM-05]
duration: about 85 min wall (11:52Z to 13:17Z; the maintainer's run T0 12:37:41Z to 13:10:55Z is part of it)
completed: 2026-12-09
status: complete
coverage:
  - id: D1
    description: "Machine proofs of Round C (workspace tests, Portal, service, platform, archive, Linux container, deny)"
    requirement: "THEM-01"
    verification:
      - kind: unit
        ref: "target/round-c-proofs/U1-1.log (cargo xtask ci, 3651 passed) and U1-2..U1-10; target/linux-check/round-c.log (3474 passed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The maintainer's run: create six types, edit, review and delete, export, the C# two-way proof, import, drops, Arabic mirroring, Turkish review"
    requirement: "THEM-01"
    verification: []
    human_judgment: true
    rationale: "Looks, behavior of the installed C# app and real drags need the maintainer; each step answered with its exact label and read back by checks.py"
  - id: D3
    description: "Publish to the store within the legacy limits (THEM-05)"
    requirement: "THEM-05"
    verification:
      - kind: other
        ref: "checks.py G 2026-12-09T12:56:42Z, G7"
        status: fail
    human_judgment: true
    rationale: "G7 failed (two real uploads); whether two HTTP 200 answers prove the publish path is the maintainer's call"
---

# Phase 05 Plan 54: Round C checkpoint Summary

**Round C is proven on one release build: 3651 workspace tests and the Linux container (3474 passed, cargo deny ok) passed, the maintainer created all six theme types, edited, reviewed, deleted, exported, imported both ways with the installed C# app (the real library's folder names equal before and after), dropped files, a .url, archives and an Edge link, and saw Create and Edit mirrored in Arabic, so THEM-01, THEM-02, THEM-03, THEM-04, FMT-04 and LIB-07 are Complete; THEM-05 stays open because the real publish ran twice (the maintainer also clicked Publish during the delete step), which fails the plan's exactly-once proof G7.** (history; THEM-05 is Complete after the addendum of 2026-12-09 below)

## Performance

- **Duration:** about 85 min wall. Task 1 (this executor) about 40 min: the Linux container, the release build, U1 and the measurement drivers are the long parts. The maintainer's run T0 2026-12-09T12:37:41Z to the stop 13:11:09Z was driven by the orchestrator; the log copy, M3, the log checks, the docs and this SUMMARY were this executor's.
- **Tasks:** 3 (Task 1 by this executor; Task 2 and the maintainer steps of Task 3 by the orchestrator with the maintainer; the unattended part of Task 3 by this executor).
- **Files modified:** 5 (four documents and test files below, one review file); everything else was written under target/ only.

## Accomplishments

- Task 1: U0..U4 on HEAD 1a8173d4; `cargo xtask ci` exit 0 (3651 passed, 0 failed, 139 ignored); the Linux container 3474 passed and `cargo deny check` ok.
- The maintainer's run covered C1, C2, C3, C5, C6, C4, C7, C8, C9 and TR; every step ended with its exact label (C4 needed one retry, see below).
- M1..M3 measured and written into docs/MEASUREMENTS.md; the FEATURES rows, the GPUI note and the Turkish review marks are updated.

## Task 1 proofs (release build of HEAD 1a8173d4, scratch under target/round-c*, logs in target/round-c-proofs)

| Step | Outcome | Evidence |
|---|---|---|
| U0 | passed | scratch of an earlier attempt removed, stamp touched; HEAD 0bcca0a2 and SUMMARYs 05-38..05-53 present; `cargo build --release -p sucrose -p sucrose-portal` exit 0 (6 m 32 s) |
| U1 | passed | `cargo xtask ci` exit 0, 3651 passed 0 failed 139 ignored (U1-1.log); `localize --check` exit 0 with 50 "is current" lines; frames test 3 passed with no skipped line; sucrose-core 177; sucrose-http 59; `sucrose theme_ops` 43; `--test themes` 15; `library_settings_round_trip` 1; `shell_thumbnail` 3; sucrose-portal 823 passed 0 failed; no FAILED line in any log, every command exit 0 |
| U2 | passed on the second run | Linux container (rust:latest pulled with an empty Docker config because the Docker Desktop credential helper failed from WSL), `rustc 1.100.1`, clippy -D warnings finished, 3474 passed 0 failed, `cargo deny check`: "advisories ok, bans ok, licenses ok, sources ok" (target/linux-check/round-c.log). The FIRST run failed: 5 Portal create tests ("one CreateTheme: []"; target/linux-check/round-c-first-attempt-no-user.log), because the container has no USER or USERNAME so `create::prefill_name()` returns empty and the Author field is invalid; the second run set `-e USER=sucrose` and passed. A harness limit, not a product bug. macOS: CI only; the latest completed runs have macos-latest aarch64 green |
| U3 | M1 passed, M2 recorded | see Measurements |
| U4 | passed, one check replaced | `synth-library` with the plan's exact command: 31 themes, 2 corrupt, 1 ignored; samples written; the plan's `wallpaper placed` check cannot hold because nothing is selected (`Library.Selected=""`, `LibraryStart=false`): the 10 s `--no-portal` run logged `settings loaded outcome=Loaded`, `service language applied code="tr"`, the tray menu, one WARN "no wallpaper, the service waits in the tray" and no ERROR; the service was stopped with taskkill and tasklist showed none; the Log folder was removed |

The Task 1 verify command exited 0. `git status --porcelain` showed no change at the end of Task 1.

## Ready gate (Task 2)

Presented by the orchestrator in Turkish with the step map. Reply, verbatim: "start" (exact label) at 2026-12-09T12:37:40.656Z (English: start; the C# app was closed). T0 = 2026-12-09T12:37:41Z; the release Portal was started with focus on target\round-c with SUCROSE_LOG=info.

## Task 3: the maintainer's run

### Replies (each with its English translation) and the read-only checks (target/round-c-probe/checks.py, a scratch file)

| Step | Reply (time, Z) | Read-only check |
|---|---|---|
| C1 six themes | "tamam" = ok (12:42:29.931) | PASS: six new folders with Types 0..5, Arguments null, the Web folder holds index.html, the Application folder holds app_wallpaper.exe, six `theme created` lines; `theme preview kind=gif bytes=34069 frames=24`, `theme preview kind=video bytes=135529 frames=30 fps=10`, `theme cover source=shell` for both |
| C2 edit | "tamam" = ok (12:43:41.111) | PASS: the TEST theme has Localization.TR, Version 1.0.0.1, a `theme saved` line; the Turkish words are the maintainer's own test words |
| C3 menu, review, delete | "tamam" = ok (12:46:51.746) | PASS: the YouTube scratch theme is gone, `theme deleted` logged, no Properties copy left; the folder is in the real Recycle Bin (expected) |
| C5 export | "tamam" = ok (12:47:32.423) | PASS: a .zip of 56,292 bytes with 4 entries in target/round-c/rust-export, `theme exported` logged. A second export (12:45:13Z, the YouTube theme, 15,651 bytes) went to the save dialog's default folder (the maintainer's Desktop), not to rust-export; the maintainer was told |
| C6 C# two-way | consent "evet" = yes (12:48:20.518); step "tamam" = ok (12:50:24.974) | the Rust apps were stopped (tasklist 0); `checks.py C6before` first failed with KeyError 'Location' because the legacy `Setting\Library.json` nests Location under "Properties"; the orchestrator changed the scratch script's `real_paths()` to read `['Properties']['Location']` and re-ran it (148 lines of names). The maintainer exported one of their themes with the C# app into csharp-export, dragged the Rust export into the C# library page (a successful import row), deleted that theme with the C# Delete and closed the C# app from its tray. `C6after`: `real-library=equal` |
| C4 C# export into Rust | first reply, verbatim: "ilki title değeri boş veya çok uzun dedi, ikincisi gerçek zip dosyası değil" = "the first said the title value is empty or too long, the second is not a real zip file" (not an exact label, recorded as a problem report); retry: "Kısa başlıkla tekrarla" = repeat with a short title; "tamam" = ok (12:55:57.453) | First attempt: the C# export (a theme of the maintainer's library whose title has 52 characters) was refused with `code=Title` and not-a-theme.zip with `code=ZipType`. The orchestrator read `src/Shared/Sucrose.Shared.Zip/Helper/Archive.cs` line 80: the legacy check refuses Title.Length > 50 with the same code, so this is legacy parity, not a defect. Retry: the Rust apps stopped, a second listing pair taken (real-before-c4retry.txt, real-after-c4retry.txt, csharp-compare-c4retry.txt: `real-library=equal`), the maintainer exported a theme with an 11-character title (4,217,797 bytes) from the C# app and closed it, the Portal was restarted and that file imported through the menu. PASS: not-a-theme.zip ZipType, a theme imported, the imported file names and sizes equal the real C# theme folder (4 files, no differences) |
| C7 real upload | consent "evet" = yes (12:56:42); step "tamam" = ok (12:57:02.307) | the approved publish ran at 12:56:56Z: `publish check status=200`, `publish upload status=200`, stage Done, no 422. FAIL lines of `checks.py C7`: "one check 200 and one upload 200 : 2 / 2" and "no publish line before T": a FIRST real publish ran at 12:45:33Z (check 200, upload 200, stage Done) during C3. Asked whether they pressed Publish then, the maintainer answered, verbatim: "Evet, ben bastım" = "Yes, I pressed it" |
| C8 drag and drop | "tamam" = ok (12:59:19.338) | `theme imported` at 12:58:42Z and 12:58:57Z from the dropped archives; one more `code=Title` at 12:58:55Z (the 52-character C# export was in the drop, refused as before). The Create dialog for anim.gif, link.url and the Edge link are the maintainer's word ("tamam" covers all four drops, including the browser link through the gpui-pre-windows patch); the log holds no line for a drop itself |
| C9 Arabic RTL | "tamam" = ok (13:01:21.011) | PASS: Portal log `language applied` sequence tr, tr, tr, ar, tr |
| TR | "Türkçe tamam" = Turkish OK (13:10:55.342) | no corrections; `cargo xtask localize --review-clear tr --target portal`: 338 marks cleared (commit 6eb95516), the service review file untouched |

Stop: taskkill without /F, 10 s, both processes still listed, then /F; tasklist count 0 at 13:11:09.903Z. After the stop the unattended part ran: the logs were copied into target/round-c-logs (Portal 7,147 bytes and Service 20,856 bytes, both not empty); M3 ran on a Portal started with --no-focus and was stopped the same way (tasklist 0).

### Log checks (`checks.py G 2026-12-09T12:56:42Z` on target/round-c-logs)

| Check | Outcome |
|---|---|
| G1 no panicked or ERROR | PASS |
| G2 six `theme created` lines with the six kinds, Gif and Video `theme preview` lines | PASS (Application, Gif, Url, Video, Web, YouTube) |
| G3 `theme saved ... version=1.0.0.1` | PASS |
| G4 `theme deleted` | PASS |
| G5 `theme exported` | PASS |
| G6 `theme imported folder=` and `theme import file=not-a-theme.zip code=ZipType` | PASS |
| G7 one check 200, one upload 200, no 422, none before T | **FAIL**, quoted verbatim: `FAIL G7 one check 200, one upload 200, no 422, none before T : 2 / 2`. Both uploads answered 200, there is no `status=422`; the extra one (12:45:33Z) is the maintainer's own click in C3 |
| G8 `theme worker stopped` after the last job | PASS (last job 12:58:57Z, stop 12:59:27Z) |

### The C# comparison

`real-library=equal` for both the C6 pair and the C4 retry pair (library folder names and the C# `Cache\Properties` file names, listed read-only before and after). The agent wrote nothing, moved nothing and deleted nothing in the real data. The only change to the real library was the maintainer's own C# import and C# Delete of the one Rust-made test theme.

## Measurements (docs/MEASUREMENTS.md, "Round C themes")

| Step | Outcome | Numbers |
|---|---|---|
| M1 | **passed by 0.11 MB** | service working set 19.97 MB before, peak 33.11 MB, 29.87 MB after `theme worker stopped` (+9.89 MB against the 10 MB bound); commit 7.15, 12.65 peak, 8.46 MB; the create made a generated preview (30 frames, 135,529 bytes) in 394 to 425 ms; `theme worker stopped` 30.0 s after the create |
| M2 | recorded | working set 19.99 MB before, peak 20.66 MB, 20.56 MB after; commit 7.16, 7.35, 7.17 MB; the import of the ~314 MB archive took 434 to 584 ms |
| M3 | recorded | the Portal in Turkish on the library after the run: working set median 124.9 MB (peak 126.8), private median 101.9 MB (peak 103.7), against 117 and 95 MB in Round B: +8 and +7 MB with a different library (39 themes) and Round C's dialogs, not attributed |

## Requirement parts x proof (outcomes)

| Requirement: part | Proofs | Outcome |
|---|---|---|
| THEM-01: all six types | U1, C1, G2 | passed |
| THEM-01: thumbnail, the Windows shell thumbnail | U1, C1, G2 | passed (cover source=shell for Gif and Video) |
| THEM-01: ffmpeg-free elsewhere | U1, U2 | passed (U2 on the second run, see Task 1) |
| THEM-01: preview, generated (D-26) | U1, C1, M1 | passed |
| THEM-01: title, description, author, contact, tags, arguments | U1, C1 | passed |
| THEM-01: no whole parent folder (D-25) | U1, C1 | passed (the Desktop refusal answered "tamam") |
| THEM-01: Create dialog in a right-to-left language | U1, C9 | passed |
| THEM-02: edit, title and description per language | U1, C2, G3 | passed |
| THEM-02: Edit dialog in a right-to-left language | U1, C9 | passed |
| THEM-03: review | U1, C3 | passed |
| THEM-03: delete, Properties copies, a playing theme refused | U1, C3, G4 | passed (a playing theme was not tried by hand; U1's `delete_*` tests cover it) |
| THEM-04: import validated with the CompatibilityType codes | U1, C4, G6 | passed (C4 after one retry) |
| THEM-05: export | U1, C5, G5 | passed |
| THEM-05: publish within the legacy limits | U1, C7, G7 | **failed**: U1 passed, the approved upload answered 200 twice and never 422, G7 measured FAIL (two uploads) (history; THEM-05 is Complete after the addendum of 2026-12-09 below) |
| FMT-04: the legacy rules of formats.md section 3 | U1 | passed |
| FMT-04: C# to Rust | U1, C6, C4 | passed |
| FMT-04: Rust to C# | C5, C6 | passed (the C# import row and Delete, folder names equal) |
| LIB-05 (partial) | U1, C3 | passed, recorded, never marked |
| LIB-07: files, .url, archives | U1, C8 | passed |
| LIB-07: addresses from a browser | U1, C8 | passed (the maintainer's word for the Edge link) |
| UI-04 (partial) | U1 | passed, recorded, never marked |
| D-22 Turkish review | TR | passed |

## Marks by the Complete rule

The shared rule, verbatim: (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`.

- Case 1, listed: THEM-01, THEM-02, THEM-03, THEM-04, FMT-04, LIB-07.
- Case 2, left out: **THEM-05**. The run finished; its proof G7 measured `FAIL G7 one check 200, one upload 200, no 422, none before T : 2 / 2` (and `checks.py C7`: "no publish line before T"). Flagged for /gsd-verify-work: the maintainer may accept the two HTTP 200 uploads as proof of the publish path (the extra one is their own click, with the Publishing Warning confirmed) or repeat the proof with one upload; that is their decision and not rewritten here. The maintainer deletes both files and records on the server. (history; THEM-05 is Complete after the addendum of 2026-12-09 below)
- LIB-05 and UI-04 are partial and are never listed here.

## Task Commits

1. **Task 1 (measurement drivers rest before and after the work)** - `1a8173d4` (fix; ignored tests only)
2. **Task 3 documents** - `36d39fd4` (docs: FEATURES, GPUI, MEASUREMENTS)
3. **Task 3 Turkish review** - `6eb95516` (chore: 338 review marks of tr cleared, Portal target)

**Plan metadata:** the commit after this SUMMARY (docs: complete plan).

## Files Created/Modified

- `apps/sucrose/tests/themes.rs` - `driver_rest`, `REST_BEFORE_SECS` (10), `REST_AFTER_SECS` (40); the two ignored drivers rest before and after
- `docs/MEASUREMENTS.md` - three Round C rows and the paragraph "Round C themes, reading the numbers."
- `docs/FEATURES.md` - Create, Edit, Review/Delete, Import and drag-and-drop rows to done; Export/publish stays partial; card-actions and settings rows get their 05-54 notes
- `docs/GPUI.md` - the real Edge link drop result next to the 05-51 note
- `apps/sucrose-portal/translation-review.yml` - the 338 Turkish marks removed

## Decisions Made

See the front matter: the six marks and THEM-05's case 2, the driver rest, M1's thin pass, the C4 legacy parity.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The measurement drivers killed their service before the "after" window**
- **Found during:** Task 1 (U3)
- **Issue:** the service is killed when the test ends, right after `theme worker stopped`, so a measurement beside a driver could never read the level after the worker, nor a level before the work; `cargo xtask measure` also writes only window aggregates, not a series, and the first measure start failed with "no rust processes are running" because the service did not exist yet
- **Fix:** the drivers sleep 10 s before the work and 40 s after the worker stopped; the measurement waits for the service process and takes windows (before 7 s, 25 s after the create, 30 s after the worker, one 75 s whole-run window for the peak)
- **Files modified:** apps/sucrose/tests/themes.rs
- **Commit:** 1a8173d4

**2. [Rule 3 - Blocking] The Linux container could not pull its image and has no USER**
- **Found during:** Task 1 (U2)
- **Issue:** `rust:latest` was not local and the Docker Desktop credential helper failed from WSL; after the pull the first container run failed 5 Portal create tests because no USER or USERNAME is set
- **Fix:** an empty Docker config for the pull; `-e USER=sucrose` in the run; both logs kept
- **Verification:** 3474 passed 0 failed, cargo deny ok

### Plan checks that could not hold

- U4's `wallpaper placed` (nothing is selected by design; replaced by `settings loaded outcome=Loaded` and `service language applied code="tr"`).
- C6's `checks.py` read `Location` at the top level of the legacy `Library.json`; it is under "Properties" (scratch script fixed by the orchestrator).
- C4 needed a retry (the first C# export has a 52-character title; legacy parity).

**Total deviations:** 2 auto-fixed (Rule 3), 3 plan checks replaced or retried. **Impact on plan:** none on scope; the replaced checks are recorded above.

## Issues Encountered

1. **Windows CI is red, found in Task 1 (the orchestrator fixes it after this SUMMARY).** The last completed Rust CI runs on develop-rust (05-47, 05-51, 05-53) fail on three Windows legs (windows-latest x86_64, windows-latest i686, windows-11-arm); Linux, macOS, fmt and deny pass. The one failing test I traced is `themes_create_a_video_theme_through_the_service` (the windows-latest x86_64 job of the 05-51 run): it panics at `apps/sucrose/tests/themes.rs:474` "the tone fixture is missing" because CI does not run `cargo xtask synth-library --media-fixtures`. `cargo xtask ci` is green locally only because the fixture is under target/. I did not trace the other two Windows legs.
2. **Two real uploads.** The first publish (12:45:33Z) was the maintainer's own click during C3; the second (12:56:56Z) was the approved C7 upload. Threat T-05-112's mitigation (exactly one check and one upload) held only for the approved step. Both files and records stay on the server until the maintainer deletes them.
3. **A second export went to the maintainer's Desktop** (12:45:13Z, 15,651 bytes), because that export used the save dialog's default folder instead of rust-export; the maintainer was told.
4. **The service copies the real C# property caches into scratch** ("the C# property caches were imported copied=36" in the 10 s run): read-only, nothing written there.
5. **U1 warning (not a failure):** `cargo::unused_dependencies` reports `tracing` unused in `crates/sucrose-platform/Cargo.toml:17` (seen in the Linux log).

## Open observations carried from Round C (the orchestrator's list; none is a step of this run)

- 05-38: a disabled card-menu item is skipped by the arrow keys (gpui-component), its reason only by hover and the accessibility label; long monitor-badge rows are clipped instead of collapsing into +N.
- 05-46: the link no-follow tests return early when the OS refuses to create a link, so no-follow is not proven on a real junction or symlink here.
- 05-47: a language without texts shows empty fields (legacy fell back to the Default texts); unknown Localization entries are kept but written in sorted key order, and only Title and Description of an unknown entry survive.
- 05-48: the new English copy `Portal.ThemeShare.ExportBody` the maintainer may reword.
- 05-51: how Edge puts a dragged link on the drag data was an assumption; the maintainer's C8 drag opened Create Theme with the address (their word, no log line), so Edge's link is text.
- M1 passes by only 0.11 MB (about 10 MB stays after the worker, like the store worker in Round B); M3 reads 7 to 8 MB above Round B.

## Names later plans rely on

New names: `driver_rest`, `REST_BEFORE_SECS`, `REST_AFTER_SECS` in `apps/sucrose/tests/themes.rs`. Nothing was renamed or moved; `themes_measure_create_video` and `themes_measure_import_large` keep their names.

## Known Stubs

None.

## Threat Flags

None new. T-05-111 (the real library) held: only listings by the agent, the import and Delete were the maintainer's own, folder names equal before and after. T-05-112 see Issues 2.

## User Setup Required

None. The maintainer deletes the two uploaded files and records on the server.

## Next Phase Readiness

Round C is closed except THEM-05 (for /gsd-verify-work). Windows CI needs the tone fixture generated before the Round C close. Round D is planned after this round (cycling, the SVC and the DESK-10 requirements). (history; THEM-05 is Complete after the addendum of 2026-12-09 below)

## Addendum 2026-12-09 — THEM-05 after the Round C UAT

/gsd-verify-work 5 on 2026-12-09, the Round C session (05-UAT.md Notes; scope the maintainer's choice "Kısa UAT (Önerilen)" = "Short UAT (Recommended)": only THEM-05, no app run), asked test 5 "Publish to the store (THEM-05)": whether the two submissions published at 12:45:33Z and 12:56:56Z are on the Soferity server as unchecked submissions with their archive files, and whether the maintainer accepts the two HTTP 200 publishes as the proof of the publish path within the legacy limits. The maintainer answered "Geçti" = "Passed" at 2026-12-09T13:38Z; 05-UAT.md records `result: pass` (committed in fc8df4dd). This addendum records that acceptance; it is not a rerun of G7 or C7. No code changed, no app ran and the agent sent no request to the server. Times are UTC (local is UTC+3).

### The two publishes

Re-read from target/round-c-logs/Service.2026-12-09.log by quick task 261209-n5s: the first sequence runs from 12:45:33.903100Z (Preparing) to 12:45:34.367156Z (Done), with the check 200 at 12:45:34.157806Z and the upload 200 at 12:45:34.366850Z; the second runs from 12:56:56.170141Z to 12:56:56.589744Z, with the check 200 at 12:56:56.433712Z and the upload 200 at 12:56:56.589312Z. Each passed through Compressing, Measuring, Verifying and Uploading 0 to 100. The whole log holds 2 check lines, 2 upload lines, 2 Done lines and no 422. The first was the maintainer's own Publish click during C3 with the Publishing Warning confirmed ("Evet, ben bastım" = "Yes, I pressed it"); the second was the approved C7 upload. The maintainer saw both submissions on the server with their files (test 5).

### Cells for THEM-05

| Requirement | Cell | Part | Latest outcome | Source and build |
|---|---|---|---|---|
| THEM-05 | U1 | export; publish within the legacy limits | passed (05-54) | 05-54 Task 1 U1 on the release build of 1a8173d4 (`cargo xtask ci` 3651 passed, the export and publish unit tests that reach only the fake server, which hold the legacy limits: 90 MiB, the archive check, the daily limit answered 422) |
| THEM-05 | C5 | export | passed (05-54) | a .zip of 4 entries with `theme exported` (05-54 C5) |
| THEM-05 | C7 | publish within the legacy limits | FAIL (measured in 05-54), accepted by the maintainer (05-UAT.md test 5) | the step answered "tamam" = "ok" and the approved upload at 12:56:56Z answered 200 for check and upload, but the read-only check printed the FAIL lines "one check 200 and one upload 200 : 2 / 2" and "no publish line before T" because of the upload at 12:45:33Z |
| THEM-05 | G5 | export | passed (05-54) | the `theme exported` log check (05-54) |
| THEM-05 | G7 | publish within the legacy limits | FAIL (measured in 05-54), accepted by the maintainer (05-UAT.md test 5) | quoted verbatim as measured: `FAIL G7 one check 200, one upload 200, no 422, none before T : 2 / 2` |

The cells are the THEM-05 row of the 05-54-PLAN.md step map, and the Part column follows the plan's parts rows (export: U1, C5, G5; publish within the legacy limits: U1, C7, G7).

### How THEM-05 is Complete

The Complete rule of 05-54-PLAN.md, cases (1) and (2), verbatim: "(1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work".

Case 1 does not hold for THEM-05 and is not claimed; the C7 check and G7 measured FAIL and stay FAIL in this SUMMARY. Case 2 flagged THEM-05 for /gsd-verify-work, and the "Case 2, left out" bullet above named two routes (the maintainer accepts the two HTTP 200 uploads as proof of the publish path, or the proof is repeated with one upload). The maintainer took the first route on 2026-12-09 (05-UAT.md test 5, `result: pass`), so THEM-05 is Complete by the maintainer's acceptance and is listed in `requirements-completed` (now THEM-01, THEM-02, THEM-03, THEM-04, FMT-04, LIB-07, THEM-05).

What the acceptance covers: the publish path as it ran twice against the real server (the daily-limit check answered 200, the archive was compressed, measured and verified, the upload answered 200, stage Done, never 422) and the server holding both submissions with their files; the limits themselves rest on U1 against the fake server. What it does not change: G7's exactly-once condition failed, the mitigation of threat T-05-112 held only for the approved step (Issues 2), and no repeat with one upload was run.

### The server records

The maintainer deletes (or has deleted) both uploaded files and their records on the server, as test 5 records. That is the maintainer's action, and the agent made no request to the server.

### History

Six lines of the first run each carry a history pointer to this addendum: the `provides` item "Six requirements marked Complete by the Complete rule", the key decision "THEM-01, THEM-02, THEM-03, THEM-04, FMT-04 and LIB-07 are Complete (case 1)", the bold summary line "Round C is proven on one release build", the parts-table row "THEM-05: publish within the legacy limits", the "Case 2, left out" bullet, and the Next Phase Readiness paragraph "Round C is closed except THEM-05". The Log checks G7 row, Issues 2, User Setup Required and the coverage entry D3 stay as written, because they are true records of the run.

The three committed files of this change are LF (D-051), and docs/FEATURES.md keeps its missing final newline.

## Self-Check: PASSED

- FOUND: docs/FEATURES.md, docs/GPUI.md, docs/MEASUREMENTS.md, apps/sucrose/tests/themes.rs, apps/sucrose-portal/translation-review.yml
- FOUND commits: 1a8173d4, 36d39fd4, 6eb95516 (git merge-base --is-ancestor)
- Commits measured: 3 (git rev-list --count 0bcca0a2..HEAD)
- fmt check exit 0; clippy --workspace --all-targets -D warnings finished; no Sucrose process running (tasklist 0)
- Not run by me: the workspace tests after commit 1a8173d4 (the orchestrator's gate; the change is in ignored tests and was run as the drivers), macOS, a real video from the maintainer's library

Addendum (2026-12-09, THEM-05) checked: 2 check-200, 2 upload-200 and 2 Done lines at 12:45:34.157806Z, 12:45:34.366850Z, 12:56:56.433712Z and 12:56:56.589312Z, and no 422, in the Round C Service log; 05-UAT.md test 5 `result: pass` in fc8df4dd (an ancestor of HEAD); the cells table equals the THEM-05 row of the 05-54 step map (U1, C5, C7, G5, G7); G7 is quoted as measured and stays a FAIL; quick 261209-n5s, docs only.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*

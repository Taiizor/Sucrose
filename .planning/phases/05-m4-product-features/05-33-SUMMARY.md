---
phase: 05-m4-product-features
plan: 33
subsystem: round-b-checkpoint
tags: [maintainer-checkpoint, round-b, store, stor-04, stor-05, fmt-05, ui-06, measurements, real-writes]
requires:
  - phase: 05-m4-product-features
    provides: "Round B plans 05-21..05-32 (Rust 1.100.1 and gpui-kit 0.13, the store page, previews, install, auto start, Download and Search posts, report, Personal store rows, 24 translations)"
provides:
  - "The Round B check: Task 1 machine proofs U0..U6 on the release build of HEAD 410a4d4d, the maintainer's run (B1, B6, B5, B2, B3, B4), the measurements M1..M4 and the log checks G1..G5"
  - "Three requirements marked Complete by the Complete rule: STOR-04, STOR-05, FMT-05 (the two-way proof with the C# cache, the install with its marker and auto start, the report)"
  - "Round B rows and a reading paragraph in docs/MEASUREMENTS.md; the FEATURES statuses of the store rows; the right-to-left limits of docs/GPUI.md measured"
  - "Findings for /gsd-debug: category order, English theme texts, the final period drawn at the wrong end in Arabic and Hebrew, the missing flag icon, the M4 margin, an unplanned second install"
affects: [gsd-debug, verify-work, phase-5-verification]
plan_head_before: 410a4d4da691aa0e612abc5e16ba47ee0e8b67f4
plan_head_after: 9069ec1b8f45a6bc27a048f0a51b4ce902496cdb
actuals:
  tokens: 9000
  tasks: 3
  commits: 1
tech-stack:
  added: []
  patterns:
    - "A plan's log check that names a line the path does not write (wallpaper placed for a Per display Use) is replaced by the line the path does write plus the maintainer's word, and the replacement is recorded"
    - "A backup of real data is verified equal before the swap, again before the restore, and a rerun of the swap script only prints the state"
key-files:
  created: []
  modified:
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
    - docs/GPUI.md
key-decisions:
  - "STOR-04, STOR-05 and FMT-05 are Complete; STOR-01, STOR-02, STOR-03 and UI-06 are left out (case 2): B1 was answered with a problem, M1 has one round and M4 failed by 0.8 MB, the A2 isolate capture failed"
  - "G4 is read as passed through `theme used` and the maintainer's confirmation that the installed theme played, because the Per display Use path does not write `wallpaper placed`"
requirements-completed: [STOR-04, STOR-05, FMT-05]
duration: about 35 min of agent time over about 65 min of wall time (the maintainer's run T0 22:35:53Z to about 23:10Z is part of it)
completed: 2026-12-07
status: complete
---

# Phase 05 Plan 33: Round B checkpoint Summary

**Round B is proven on one release build of HEAD 410a4d4d: 3366 workspace tests, the live store reads, the Linux container and the identity cross-check passed; the maintainer's run completed the install, report and two-way C# cache proof (backup restored equal and confirmed) and marks STOR-04, STOR-05 and FMT-05, but it measured a failed A2 isolate capture (the final period of an Arabic or Hebrew sentence is drawn at the wrong end), two store defects the maintainer named (category order, English theme texts), a service memory step 0.8 MB over its bound and an incomplete browsing series, so STOR-01, STOR-02, STOR-03 and UI-06 stay open.**

## Performance

- **Duration:** about 35 min of agent time (Task 1 about 18 min, the documents and this SUMMARY about 17 min); the maintainer's run is not counted. The orchestrator ran the machine steps of Task 3.
- **Started:** 2026-12-07T22:15Z. **Completed:** 2026-12-07T23:20Z. **T0** 22:35:53Z, **T2** 23:03:05Z.
- **Tasks:** 3 (Task 1 by this executor; Task 2 and the machine steps of Task 3 by the orchestrator with the maintainer; the documents and this SUMMARY by this executor).
- **Files modified:** 3 (docs); everything else was written under target/ only.

## Accomplishments

- Task 1: `cargo xtask ci` passed on HEAD (3366 passed, 0 failed, 136 ignored, 84 binaries); U1..U6 below.
- The maintainer's run covered B1, B6, B5, B2, B3 (inside B2), B4; B5 restored the real `Cache\Store` equal and the maintainer confirmed it.
- M1..M4 measured, the Round B rows and the reading paragraph are in docs/MEASUREMENTS.md.

## Task 1 proofs (release build, scratch under target/round-b*, logs in target/round-b-proofs)

| Step | Outcome | Evidence |
|---|---|---|
| U0 | passed | backup guard: no `target/csharp-store-backups` folder; `cargo xtask ci` exit 0 (U0-ci.log: 3366 passed, 0 failed, 136 ignored, 84 binaries); `cargo build --release -p sucrose -p sucrose-portal` exit 0; the pseudo-locale Portal built into target/pseudo exit 0 |
| U1 | passed | `localize --check` exit 0; sucrose-store 42, sucrose-core 139 (1 ignored), sucrose-http 54 (5 ignored), `sucrose store_ops` 53, `settings_host` 52, `store_settings_round_trip` 1, sucrose-portal 682 passed, no FAILED line |
| U2 | passed | the 6 `live_` tests, 6 passed 0 failed; no `csharp-store-seed: skipped` line; the seed test asserts `fetched=false` on the index and every card; seed = read-only copy of 624 files of the real C# `Cache\Store` (not Temporary), touched fresh; install theme Workshop "Fenerbahce Bayragi-1" ("Fenerbahçe Bayrağı", 74807 bytes, percents [0, 30], `store install done`, marker with source `src/Workshop`); auto start used Workshop "MT Ebot-1"; no Rust process left; the desktop picture was not looked at (desktop-safety rule) |
| U3 | **FAILED** | A2: the final period is drawn at the right end (the start of the sentence) in Arabic and in Hebrew, where the Edge reference has it at the left (see below) |
| U4 | passed | the Rust identity equals the .NET one for the same three inputs ("equal"; nothing printed; GUID files only under target/round-b-probe/identity) |
| U5 | passed | Linux container: `rustc 1.100.1`, clippy `-D warnings` finished, 3202 passed 0 failed (docker-exit=0, target/linux-check/round-b.log); `cargo deny` not re-run (the RUSTSEC-2026-0649/-0650 and yanked pin-project-lite result of 05-21 stands); CI run 47933974493 at HEAD: all check jobs success including macos-latest aarch64, `deny` failure (that advisory) |
| U6 | passed | C# `Portal.json` (read-only): StorePagination 30, StoreAdult true, StoreDuration 1 hour; scratch data built with the plan's exact command; a 10 s `--no-portal` run logged `wallpaper placed`, its Log folder removed; snapshot of the real `Cache\Store` 1057 entries; `cp -a` keeps whole-second modification times and truncates the fractions (see Deviations) |

**A2 (U3).** Captures `target/round-b-captures/a2-general-ar.png`, `-he.png`, reference `a2-reference.png` (Edge headless, `dir="rtl"`, Segoe UI 20 px, four General page sentences per language). Enlarged crops show the period of the first description line at the right end in both languages; the reference has it at the left of the last word. No General page sentence holds a number or version (checked in the English, Arabic and Hebrew locale files), so the digit order was not testable; the capture covers the final period only. The maintainer saw the same in B6.

## Ready gate (Task 2)

Presented by the orchestrator in Turkish with the step map. Reply, verbatim: "Başla" (option text: "C# Sucrose kapalı; 3–6. adımların hepsine onay veriyorum") = "Start", the C# app closed, consent for steps 3 to 6 (B5, B2, B3, B4); no cut; no push was mentioned. The backup guard re-run after "start" passed.

## Task 3: the maintainer's run

### Replies (verbatim, with translations)

- **B1 (Adım 1)**, first reply (option) "Sorun var" = "There is a problem". Follow-up: "kategori sıralamasında ç ve ş harfleri z'den sonra geliyor. türkçe metinler hiç görünmüyor, yani arayüz türkçe olmasına rağmen mağazadaki hiç bir tema türkçe görünmüyor hepsi ingilizce." = "In the category order the letters ç and ş come after z. Turkish texts do not show at all, i.e. although the UI is Turkish, no theme in the store shows in Turkish, they are all English." "Türkçe tamam" was not given; no wrong Portal string was named, so `sucrose.tr.yml` and the review marks are unchanged and `--review-clear tr` was not run.
- **B6 (Adım 2)**: "noktalar sağ tarafta görünüyor. diğer kısmı anlamadım. arapça ve ibranice çok kavrayamıyorum sorduğun şeyi teyit edemem" = "The periods appear on the right side. I did not understand the other part. I cannot really grasp Arabic and Hebrew, I cannot confirm what you ask." Pseudo capture: "Tıkladım" = "I clicked".
- **B5 (Adım 3)**: "Kapattım" (option: "Mağaza sayfası açıldı, ilk sayfanın kartları göründü; C# Sucrose kapatıldı" = "the store page opened, the first page's cards showed; the C# app was closed"); after the comparison and the restore: "Geri yükleme tamam" = "the restore is fine".
- **B2 (Adım 4)**: "kuruldu duvar kağıdı olarak da oynuyor ama çok hızlı indiğinden halka falan görmedim." = "It installed and also plays as the wallpaper, but it downloaded so fast I did not see the ring or anything."
- **B3 (Adım 5)**: no separate reply; the maintainer's searches while finding the B2 theme sent the Search posts below, and the orchestrator told them this counted as step 5 (consent was given at the gate).
- **B4 (Adım 6)**: first ask not understood: "test bildirimi ne amk? ne yapmam gerektiğini söylersen yapıp öyle cevaplarım. anlamıyorum ne dediğini tam olarak.." = "What the hell is a test report? If you tell me what to do I will do it and then answer. I don't fully understand what you mean." Re-asked with the steps inside the question: "Gönderildi" = "Sent".

### Steps

- **B1 (store browse, Part 1):** M4 before 22:36:02Z; the series started 22:41:04.664Z (by the orchestrator, not `m1-start.sh`). Read-only: `store index stage=Full source=Pattern fetched=true` at 22:37:24Z, `ready=true` card lines, no post line before T2 (a search post at 22:43:39Z logged `skipped telemetry="off"`). The two defects above came from this step.
- **B6:** captures `b6-general-ar.png` and `b6-general-he.png` (4 s after `language applied`). The period sits at the right end in both (the maintainer's words and my reading of the captures agree). No Arabic or Hebrew store page capture was taken (no store `page shown` line after the switch). The six extra languages (German, Russian, Japanese, Korean, Chinese, Hindi) were cut by the orchestrator (see Deviations). **Pseudo (+40 %) capture** `b6-store-pseudo.png`: the tab labels (⟦Library~~~⟧, ⟦Store~~⟧), the search hint, the Jump button, the Pre-Release label and the status bar text all show their closing end marks, so no container of the store page cut a padded text; the card titles and descriptions and the category names are store data or icons and are not padded.
- **B5:** `b5-backup-and-swap.sh` 22:59:53Z to 23:00:44Z: backup `target/csharp-store-backups/20261207T225953Z` (1057 entries, listing equal to before.txt), the Rust `Store.json` was 1350 s old (C# StoreDuration 3600 s), 1811 paths copied. After the C# store page: "FMT-05 times: PASSED (all 1811 copied paths present with the same time; 7 extra paths appeared)": the extras are `Temporary/` and six hashed preview files the C# app wrote. Restore: `restored=equal`, `entries=1057`, then `confirmed=Geri yükleme tamam` in `restore.txt`. The backup folder is kept; the maintainer may delete it when they no longer want it, and no command of this plan deletes it.
- **Switch:** Rust apps stopped, `General.TelemetryData=true` in the scratch `Sucrose.json` only, T2 23:03:05Z.
- **B2:** `store install started key=eSSFRjdhtseLqwrJ1KGT3vzVq` 23:03:46.71Z, `download post sent status=200` 23:03:46.92Z, `store install done folder=eSSFRjdhtseLqwrJ1KGT3vzVq` 23:03:47.24Z, `theme used kind=Some(YouTube) transition=Restart renderers=1` 23:03:47.25Z. Read-only after the run: the folder holds `SucroseStore.json` (Category Workshop, Key "Fenerbahce Bayragi-1", Source `src/Workshop`, Version 1.0.0.1, InstalledAt 23:03:47Z); no `.tmp` folder in the library; no staging folder named by a key under `Cache/Store/Temporary` (only preview files). No `wallpaper placed` line names the folder: the Per display Use path logs `theme used` (05-26 note), so the proof is `theme used` plus the maintainer's "plays". The ring and toast were not seen.
- **Unplanned second install:** 23:04:55.89Z `store install started key=uEWApsJjZw7YFByMuQcxwrvUY`, 23:04:56.09Z `download post sent status=200` (a second real Download post), 23:05:18.84Z `store install done`, `theme used kind=Some(Web)`; marker Category Dynamic, Key "Farm Weather Cycles-1". Most likely a left click on a card while the maintainer looked for Report Theme (a click on an idle card installs, as in the legacy app). It went to the scratch library only. The orchestrator told the maintainer.
- **B3:** `search post sent status=200 page="Store" length=3` 23:03:30.88Z and `length=5` 23:03:32.95Z: two posts for one typed word (two settled pauses). Whether the legacy app posts the same way was not compared.
- **B4:** `report check status=200` 23:06:59.76Z, `report sent status=200` 23:06:59.92Z (a test report; the address and notes are not logged and not written here).
- **Unrelated, not a defect:** 22:42:04Z a Video theme of the scratch library was used and failed ("the video could not be played: unrecognized file format"), four renderer restarts, then the service waited ("the renderer stopped after 3 crashes in 60 s"); 22:42:12Z a Gif theme played. The scratch library holds synthetic Video fixtures whose `Video.mp4` is 16 placeholder bytes (`synth-library` media fixtures; the real clip is `tone-video`), so the failure and the degrade are the expected result; the log does not name the folder, and no real theme type was shown broken.

## Log findings (logs in target/round-b-logs: Service 2026-12-07, Portal 2026-12-07, Renderer-0; each check first confirmed the log exists and is not empty)

- **G1:** panicked 0. ERROR lines: the Portal log holds 207, all `could not find asset at path "icons/flag.svg"` (the Report Theme menu item's icon is not in the Portal's embedded assets; `IconName::Flag`, `store/card.rs:119`); the Service log holds none; the Renderer-0 log holds 12, all from the Video fixture failure above (the orchestrator's `g-checks.sh` read the Service and Portal logs only and reported 207 plus the four failures it saw there).
- **G2:** `store index stage=Full` 10 before T2 and 4 after; `store card ... ready=true` 1531 lines. Passed.
- **G3:** no download, search or report line before T2; after T2: `download post sent status=200` 2, `search post sent status=200` 2, `report check status=200` 1, `report sent status=200` 1; `status=422` 0. Passed; one of the two Download posts is the unplanned one.
- **G4:** `store install done` 2, `store install failed` 0, the installed folder present; `wallpaper placed` naming it 0 (see B2). Read as passed on `theme used` and the maintainer's word; recorded as a replacement of the plan's line.
- **G5:** `language applied` for ar 1, he 1 (the last language applied was tr). Passed.

## Measurements (release, HEAD 410a4d4d, target/measure/round-b-*.json)

| Step | Result |
|---|---|
| M1 | one complete page round in the page log (22:42:54 to 22:43:08Z, a four-page category), not three rounds under All; `--rounds 3` refused, `--rounds 1`: working set first page 220.6, round end 185, round peak 212, peak 235.2, final 166.2 MB; private 186.6, 150, 179, 201.2, 131.3 MB; attribution within the cap. The final-value part holds (166.2 and 131.3 are below the first-page values); "round 3 end <= round 1 end x 1.05" cannot be computed: **not fully checked** |
| M2 | service 22.1 MB working set, 7.1 MB commit, 0.00 % CPU with a store Web theme playing (633 MB total with the renderer and CEF); no `store worker started` during it (12 lines before and after): OK |
| M3 | Portal in Turkish on the library: working set median 117 MB (peak 117), private 95 MB (peak 95) |
| M4 | service 21.7 MB before, 32.5 MB after `store worker stopped` (22:45:29Z): +10.8 MB against the 10 MB bound: **FAIL by 0.8 MB** (recorded verbatim, not tuned) |

## Requirement parts per proof, with each cell's outcome

| Requirement: part | Outcomes |
|---|---|
| STOR-01: index, Pattern, cards, previews | U1 passed, U2 passed, B1 "Sorun var" (the browse worked; the two defects), G2 passed |
| STOR-01: listing and downloads of a theme | U2 passed, B2 passed, G4 passed (replacement line) |
| STOR-01: writes (report, Download, Search) | U1 passed, B2 and B3 and B4 posts answered 200, G3 passed; an unplanned second Download post |
| STOR-02: Store.json, Pattern.json TTL, per-card cache | U1 passed, U2 passed (the second refresh keeps the mtimes); B1 not clean; G2 passed |
| STOR-02: Broken and Unknown states | U1 passed |
| STOR-03: categories and the adult filter | U1 passed; B1 defect D1 (category order) |
| STOR-03: search and paging | U1 passed; B1 browse (no defect named) |
| STOR-03: preview | U1 passed, U2 passed, B1 (preview `ready=true` lines; no defect named) |
| STOR-03: memory without growth | U1 passed; M1 not fully checked; M4 FAIL |
| STOR-04: temp download, copy, marker | U1 passed, U2 passed, B2 passed, G4 passed |
| STOR-04: auto start | U1 passed, U2 passed (`live_store_install_auto_starts_where_use_would`), B2 passed (the maintainer saw it play), G4 passed |
| STOR-05: report | U1 passed, B4 passed (`report sent status=200`), G3 passed |
| FMT-05: store protocol | U1 passed, U2 passed |
| FMT-05: the C# cache read by the Rust app | U1 passed, U2 passed |
| FMT-05: the Rust cache read by the C# app | B5 passed (all 1811 copied paths kept their time through the C# store page; restore equal and confirmed) |
| UI-06: 25 languages with the store strings | U1 passed (`localize --check`, `i18n`) |
| UI-06: RTL glyph order and isolates (A2) | 05-21 captures cited; U3 **FAILED**; B6 period on the right (agrees); the maintainer could not confirm the letter shapes or order |
| UI-06: store surfaces mirror | U1 passed (`store_rtl_puts_the_sidebar_at_the_start_edge`, `report_rtl_mirrors_and_keeps_the_footer`); B6 store captures in ar and he not taken |
| UI-06: long translations and scripts | pseudo capture looked at (no cut text); the six language captures not taken |
| UI-06: live switch, tray, caret, zh-TW and zh-HK | cited from 05-18-SUMMARY.md, not re-run |
| SVC-06 (partial) | U1, U4 equal, B2, B3, G3: recorded, never marked |
| UI-04 (partial) | U1: recorded, never marked |

## Outcome by the Complete rule

- **Complete (case 1):** STOR-04 (U1, U2, B2, G4), STOR-05 (U1, B4, G3), FMT-05 (U1, U2, B5, G4). These are the three in `requirements-completed`.
- **Case 2, left out:** STOR-01 and STOR-02 (B1 was answered "Sorun var"; STOR-01 also records an unplanned second real Download post; /gsd-verify-work can mark STOR-02 once the maintainer judges B1's defects separate from the cache and index behavior), STOR-03 (B1 defects D1 and D2, M1 with one round, M4 FAIL by 0.8 MB), UI-06 (A2 FAILED, the glyph order not confirmed by the maintainer's eye, six captures and the Arabic and Hebrew store captures not taken).
- SVC-06 and UI-04 are never listed in Round B.

## Findings for /gsd-debug

1. **D1, category order:** the Rust sidebar sorts the lower-cased localized names byte by byte (`rows.sort_by_cached_key(|row| row.plain.to_lowercase())`, `store/sidebar.rs`), so ç and ş follow z in Turkish; the legacy menu used `OrderBy(Menu => Menu.Content)` (the culture's comparer). Needs a culture-aware collation (no new crate without the legitimacy gate).
2. **D2, English theme texts:** the store card shows the theme's English title and description; the legacy card converts them with `LocalizationConverter` (the theme's `Localization` data for the UI culture); the Rust library card reads `Localization`, the store card does not. Whether any store theme carries Turkish texts was not checked.
3. **Final period at the wrong end in Arabic and Hebrew (A2, limit 2):** the isolates are not honoured; the contingency written in docs/GPUI.md is the embeddings U+202B/U+202A ... U+202C in `bidi_wrap`.
4. **`icons/flag.svg` missing:** the Report Theme menu icon is not registered in the Portal's assets (207 ERROR lines).
5. **M4 margin:** +10.8 MB after `store worker stopped` against 10 MB.
6. **Unplanned second install:** a click on an idle card installs, as legacy; the run prompt did not warn about it.
7. **Ring and toast not observed:** the 75 KB install finished in under a second; no defect, noted for the next checkpoint design.

## Findings for /gsd-verify-work

- STOR-01, STOR-02, STOR-03, UI-06 per the Complete rule above.
- The Search post cadence (two posts for one typed word) was not compared with the legacy app.
- The plan's `wallpaper placed` check for a Per display Use is wrong for that path; the plan text names a line the path does not write.

## Task Commits

1. **Documents:** `9069ec1b` (docs: MEASUREMENTS, FEATURES, GPUI).

**Plan metadata:** the SUMMARY, STATE, ROADMAP and REQUIREMENTS commit follows (docs: complete plan). Tasks 1 and 2 and the machine steps of Task 3 changed nothing under version control.

## Files Created/Modified

- `docs/MEASUREMENTS.md` - four Round B rows and "Round B store, reading the numbers."
- `docs/FEATURES.md` - the store, install, report, RTL, telemetry and store-protocol rows
- `docs/GPUI.md` - limit 1 (the maintainer's answer) and limit 2 (A2 measured, open)

## Decisions Made

None beyond the marks above; no D-id was reserved or used.

## Deviations from Plan

1. **[Rule 3 - blocking] Whole-second modification times:** `cp -a` over the Windows drive keeps whole-second times and truncates fractions (measured on a scratch copy and on a toy run of the B5 scripts). The B5 listings and comparisons therefore use whole seconds, and the maintainer's real files lose the fractions of their times after the restore (harmless for the C# TTL of hours). Task 1's `cp -a` check was done at this resolution.
2. **A2 sentences without numbers:** no General page sentence holds a number or version, so four General page sentences per language (final period, a Latin word inside the right-to-left text) were used and the digit order was not tested.
3. **Cut (orchestrator, to keep the run short):** the six extra languages of B6 (German, Russian, Japanese, Korean, Chinese, Hindi) and the Arabic and Hebrew store page captures; their requirement cells are not checked (UI-06 case 2).
4. **M1 not started by `m1-start.sh`** but by the orchestrator, and the browse differed from the plan (one round, a category, not three rounds under All).
5. **B3 was not a separate step:** the Search posts came from the maintainer's own searches; the consent at the gate covered them.
6. **G4's `wallpaper placed` replaced** by `theme used` and the maintainer's confirmation (the path does not write that line).
7. **An unplanned real Download post** (the second install, to the scratch library): outside the plan's B2 approval, recorded above.
8. **No Turkish text change:** the maintainer named no wrong Portal string, `sucrose.tr.yml` and `translation-review.yml` are unchanged, and `--review-clear tr` was not run.

**Total deviations:** 8 (1 blocking-type, 7 run-shape). **Impact:** the marks follow the cells; nothing was hidden by the substitutions.

## Issues Encountered

The defects and findings above. The maintainer did not follow the first B4 ask; it was re-asked with the steps inside the question.

## Known Stubs

None added by this plan.

## Threat Flags

None.

## User Setup Required

None. The backup `target/csharp-store-backups/20261207T225953Z` stays; the maintainer may delete it when they no longer want it.

## Next Phase Readiness

Round C may start; the open items are the defects above and the four requirements left to /gsd-verify-work. What I ran: `cargo xtask ci`, the unit and live tests, the Linux container, the identity check, the A2 captures and the release builds at HEAD 410a4d4d (Task 1), and `cargo fmt --all --check` after the docs commit (only docs changed). What I only read: the orchestrator's run record (replies, times, logs and measurement files, which I re-read from target/ where they exist), the legacy comparisons for D1 and D2 (`FullStorePage.xaml.cs`, `StoreCard.xaml.cs`), and the pseudo capture; I did not re-run any app, measurement or B5 script in this pass.

## Self-Check: PASSED

Files found: the three docs, this SUMMARY, the five measurement files, the pseudo capture, the backup's `restore.txt`, the copied Service log. Commit found on HEAD: 9069ec1b. The docs and this SUMMARY are LF.

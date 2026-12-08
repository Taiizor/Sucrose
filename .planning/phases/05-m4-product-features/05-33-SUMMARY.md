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
  - "Three requirements marked Complete by the Complete rule: STOR-04, STOR-05, FMT-05 (the two-way proof with the C# cache, the install with its marker and auto start, the report) (history; STOR-01, STOR-02 and STOR-03 are Complete after the addendum of 2026-12-08 below)"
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
  - "STOR-04, STOR-05 and FMT-05 are Complete; STOR-01, STOR-02, STOR-03 and UI-06 are left out (case 2): B1 was answered with a problem, M1 has one round and M4 failed by 0.8 MB, the A2 isolate capture failed (history; STOR-01, STOR-02 and STOR-03 are Complete after the addendum of 2026-12-08 below)"
  - "G4 is read as passed through `theme used` and the maintainer's confirmation that the installed theme played, because the Per display Use path does not write `wallpaper placed`"
  - "Addendum (2026-12-08, STOR-01, STOR-02, STOR-03): the Round B UAT (05-UAT.md tests 1-2, release build of d9d0d6af) re-ran B1, M1 and M4 and all passed (M1 four rounds, final 155.3 MB against a first page of 154.7; M4 +6.15 MB against the 10 MB bound); the other cells of the three are cited as passed from this plan's run, so STOR-01, STOR-02 and STOR-03 are Complete by the rule (case 1); the second Download post stays a recorded deviation; UI-06 stays out until 05-37"
requirements-completed: [STOR-04, STOR-05, FMT-05, STOR-01, STOR-02, STOR-03]
duration: about 35 min of agent time over about 65 min of wall time (the maintainer's run T0 22:35:53Z to about 23:10Z is part of it)
completed: 2026-12-07
status: complete
---

# Phase 05 Plan 33: Round B checkpoint Summary

**Round B is proven on one release build of HEAD 410a4d4d: 3366 workspace tests, the live store reads, the Linux container and the identity cross-check passed; the maintainer's run completed the install, report and two-way C# cache proof (backup restored equal and confirmed) and marks STOR-04, STOR-05 and FMT-05, but it measured a failed A2 isolate capture (the final period of an Arabic or Hebrew sentence is drawn at the wrong end), two store defects the maintainer named (category order, English theme texts), a service memory step 0.8 MB over its bound and an incomplete browsing series, so STOR-01, STOR-02, STOR-03 and UI-06 stay open.** (history; STOR-01, STOR-02 and STOR-03 are Complete after the addendum of 2026-12-08 below)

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
- **Case 2, left out:** STOR-01 and STOR-02 (B1 was answered "Sorun var"; STOR-01 also records an unplanned second real Download post; /gsd-verify-work can mark STOR-02 once the maintainer judges B1's defects separate from the cache and index behavior), STOR-03 (B1 defects D1 and D2, M1 with one round, M4 FAIL by 0.8 MB), UI-06 (A2 FAILED, the glyph order not confirmed by the maintainer's eye, six captures and the Arabic and Hebrew store captures not taken). (history; STOR-01, STOR-02 and STOR-03 are Complete after the addendum of 2026-12-08 below)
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

- STOR-01, STOR-02, STOR-03, UI-06 per the Complete rule above. (history; STOR-01, STOR-02 and STOR-03 are Complete after the addendum of 2026-12-08 below)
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

Round C may start; the open items are the defects above and the four requirements left to /gsd-verify-work. What I ran: `cargo xtask ci`, the unit and live tests, the Linux container, the identity check, the A2 captures and the release builds at HEAD 410a4d4d (Task 1), and `cargo fmt --all --check` after the docs commit (only docs changed). What I only read: the orchestrator's run record (replies, times, logs and measurement files, which I re-read from target/ where they exist), the legacy comparisons for D1 and D2 (`FullStorePage.xaml.cs`, `StoreCard.xaml.cs`), and the pseudo capture; I did not re-run any app, measurement or B5 script in this pass. (history; STOR-01, STOR-02 and STOR-03 are Complete after the addendum of 2026-12-08 below)

## Addendum 2026-12-08 — STOR-01, STOR-02 and STOR-03 after the Round B UAT

/gsd-verify-work 5 on 2026-12-08 (05-UAT.md, scope: the 05-33 case-2 requirements, the maintainer's choice "Kısa UAT (Önerilen)" = "Short UAT (Recommended)") re-ran the three cells that kept STOR-01, STOR-02 and STOR-03 open: B1 (UAT test 1, with the paging rounds of test 2, which 05-33's B1 also contains), M1 and M4 (UAT test 2). The run was on the release build of HEAD d9d0d6af (code at 06d482e6), scratch data target/uat-05 (Culture TR, `TelemetryData` false, StorePagination 30, StoreAdult true), with the C# app closed at the gate ("Başla" = "Start"). No post was sent and no card was installed. No code changed in this addendum. Times are UTC (local is UTC+3).

### The fixes before the re-run

- **D1, category order:** 47a7c566 (D-057, debug session store-category-order-bytewise); the maintainer: "Sıra doğru" = "The order is correct".
- **D2, English theme texts:** 4547b7eb (debug session store-card-english-theme-text); the maintainer: "Türkçe görünüyor" = "It shows in Turkish".
- **M4 margin:** 782edd6c (D-058, the Windows segment heap, debug session store-service-memory-margin); the maintainer kept it: "Kalsın" = "Keep it".
- **Report Theme icon** (the G1 finding of 05-33, not a STOR cell): quick 261208-jwh.
- The right-to-left fixes efe584f9 and 06d482e6 belong to UI-06 and are not used here.

### The re-run

**B1.** Test 1 asked (05-UAT.md expected): the first page with covers, Turkish title and description, the Turkish category order, a hover preview, a one-word search, the page buttons, the card menu with Report Theme and its flag icon, and no error toast. The maintainer's reply was "Geçti" = "Passed"; 05-UAT.md records `result: pass`. The log facts, re-read from target/uat-05/Log: `store worker started` at 13:23:17.607793Z, `2026-12-08T13:23:18.231354Z  INFO sucrose::store_ops: store index stage=Full source=Pattern fetched=true`, and no error-level, panic, post-sent or install-started line in the Service or Portal log of the whole session (0 lines). What rests on what: paging is proven by test 2's 16 `page shown` lines (four rounds, each showing pages 2, 3, 2 and 1 under All), not by test 1; the search and the card menu rest on the maintainer's answer; the adult filter was at its set value (StoreAdult true) and was not toggled, as 05-33's B1 also asks for the filter as set, and U1's Portal store tests hold both settings.

**M1.** The second attempt's file target/measure/uat-05-m1b-store-series.json: 720 samples every 500 ms from 13:33:20Z, four rounds 13:33:53Z to 13:34:58Z, 35 `store preview playing` lines. The summary (`cargo xtask measure --portal-summary target/measure/uat-05-m1b-store-series.json --portal-log target/measure/uat-05-m1b-portal-pages3.log --rounds 4`, re-run by this task, exit 0) printed:

- `working set: first page 154.7, round end 185 / 168 / 190 / 192, round peak 194 / 197 / 190 / 208, peak 207.5, final 155.3`
- `private    : first page 126.8, round end 158 / 140 / 163 / 164, round peak 166 / 169 / 162 / 180, peak 179.8, final 127.2`
- `attribution: within the cap (private +37.1 MB; gpu +0.0, held heap +0.0, retention -18.0, thumbnails +0.0 MB; start 16:33:53.4, end 16:34:58.4)`

The rule of 05-33 with its arithmetic, for both metrics: final 155.3 <= 154.7 + 48 and 127.2 <= 126.8 + 48; round 3 end 190 <= 185 x 1.05 = 194.25 and 163 <= 158 x 1.05 = 165.9. Round ends are printed as whole MB, and the rule still holds with half a megabyte of rounding against it: 190.5 <= 184.5 x 1.05 = 193.7 and 163.5 <= 157.5 x 1.05 = 165.4. The fourth round (192 and 164) is inside the same bound.

**The pages=108 rewrite.** `split_rounds` in xtask/src/measure.rs closes a round at the first page-1 line after a line whose page reached that line's `pages` field (the last page); under All the store has 108 pages, so rounds over pages 1 to 3 never close. The summary therefore used a copy of the Portal log trimmed to the series, target/measure/uat-05-m1b-portal.log, and a rewritten copy, target/measure/uat-05-m1b-portal-pages3.log, in which the 16 `pages=108` fields are written as `pages=3`. Three checks, re-run by this task: `sed s/pages=108/pages=3/g` of the trimmed copy equals the rewritten log byte for byte (16 fields, no other difference); every line of the trimmed copy is in the scratch Portal log; the 16 `page shown` lines of the series window 13:33:20Z to 13:39:21Z are all kept. The first attempt (target/measure/uat-05-m1-store-series.json, 420 s from 13:24:59Z, two rounds, the second ran 3, 2, 1) has fewer rounds than the rule needs and is not used.

**M4.** target/measure/uat-05-m4-service-before.json (started 13:21:59Z, 20 s) and uat-05-m4-service-after.json (started 13:32:00Z, 20 s) each hold one process with the role service: 22.46 MB working set and 7.56 MB commit before, 28.61 MB and 9.01 MB after, so +6.15 MB against the bound of 10 MB. The Service log shows that the first `store worker started` (13:23:17.607793Z) comes after the before sample, and that the last worker line before the end of the after sample is the stop at 13:26:42.268258Z (the next start is 13:33:52.190098Z), so no worker ran during the after sample. The store work between the samples was test 1's browse and the first M1 attempt (two worker lifetimes, 13:23:17Z to 13:25:00Z and 13:25:14Z to 13:26:42Z).

### Cells for STOR-01, STOR-02 and STOR-03

| Requirement | Cell | Part | Latest outcome | Source and build |
|---|---|---|---|---|
| STOR-01 | U1 | index, Pattern, cards and previews; listing and downloads; writes | passed (cited, 05-33) | 05-33 Task 1 U1 on 410a4d4d (the store, HTTP, store_ops and Portal unit tests, no FAILED line); the same unit tests ran again in CI run 48068594733 at d9d0d6af (success) |
| STOR-01 | U2 | index, Pattern, cards and previews; listing and downloads | passed (cited, 05-33) | 05-33 Task 1 U2 on 410a4d4d (the six live tests passed; ignored in CI, not re-run); the UAT run on d9d0d6af read the live index and cards through the same service code |
| STOR-01 | B1 | index, Pattern, cards and previews | passed (re-run, 05-UAT.md) | 05-UAT.md test 1 and test 2 on d9d0d6af (05-33's B1 was "Sorun var" with D1 and D2, fixed in 47a7c566 and 4547b7eb) |
| STOR-01 | B2 | listing and downloads; writes | passed (cited, 05-33) | 05-33 on 410a4d4d (`store install started`, `download post sent status=200`, `store install done`, the marker, the maintainer saw it play) |
| STOR-01 | B3 | writes | passed (cited, 05-33) | 05-33 on 410a4d4d (two `search post sent status=200` lines from the maintainer's own searches while finding the B2 theme, Deviation 5, consent given at the gate) |
| STOR-01 | B4 | writes | passed (cited, 05-33) | 05-33 on 410a4d4d (`report check status=200`, `report sent status=200`) |
| STOR-01 | G2 | index, Pattern, cards and previews | passed (cited, 05-33) | 05-33 on 410a4d4d (`store index stage=Full` 10 before T2 and 4 after, 1531 `ready=true` card lines); the UAT Service log shows the store index line again (13:23:18Z, d9d0d6af) |
| STOR-01 | G3 | writes | passed (cited, 05-33) | 05-33 on 410a4d4d (no post before T2, every post after T2 answered 200, `status=422` 0); one of the two Download posts is the second Download post, read as a recorded deviation in the section below |
| STOR-01 | G4 | listing and downloads | passed (cited, 05-33) | 05-33 on 410a4d4d through `theme used` plus the maintainer's word in place of `wallpaper placed` (`store install done` 2, `store install failed` 0), the replacement 05-33 recorded (Deviation 6) and counted for STOR-04 and FMT-05 |
| STOR-02 | U1 | Store.json and Pattern.json TTL and the per-card cache; Broken and Unknown | passed (cited, 05-33) | 05-33 Task 1 U1 on 410a4d4d (the store, HTTP, store_ops and Portal unit tests, no FAILED line); the same unit tests ran again in CI run 48068594733 at d9d0d6af (success) |
| STOR-02 | U2 | Store.json and Pattern.json TTL and the per-card cache | passed (cited, 05-33) | 05-33 Task 1 U2 on 410a4d4d (the six live tests passed; ignored in CI, not re-run) (the second refresh keeps the mtimes) |
| STOR-02 | B1 | step map only | passed (re-run, 05-UAT.md) | 05-UAT.md test 1 and test 2 on d9d0d6af (05-33's B1 was "Sorun var" with D1 and D2, fixed in 47a7c566 and 4547b7eb) |
| STOR-02 | G2 | step map only | passed (cited, 05-33) | 05-33 on 410a4d4d (`store index stage=Full` 10 before T2 and 4 after, 1531 `ready=true` card lines); the UAT Service log shows the store index line again (13:23:18Z, d9d0d6af) |
| STOR-03 | U1 | categories and the adult filter; search and paging; preview; memory without growth | passed (cited, 05-33) | 05-33 Task 1 U1 on 410a4d4d (the store, HTTP, store_ops and Portal unit tests, no FAILED line); the same unit tests ran again in CI run 48068594733 at d9d0d6af (success) |
| STOR-03 | U2 | preview | passed (cited, 05-33) | 05-33 Task 1 U2 on 410a4d4d (the six live tests passed; ignored in CI, not re-run) |
| STOR-03 | B1 | categories and the adult filter; search and paging; preview | passed (re-run, 05-UAT.md) | 05-UAT.md test 1 and test 2 on d9d0d6af (05-33's B1 was "Sorun var" with D1 and D2, fixed in 47a7c566 and 4547b7eb) |
| STOR-03 | M1 | memory without growth | passed (re-run, 05-UAT.md) | 05-UAT.md test 2 on d9d0d6af, second attempt (05-33: one round, not fully checked) |
| STOR-03 | M4 | memory without growth | passed (re-run, 05-UAT.md) | 05-UAT.md test 2 on d9d0d6af (05-33: +10.8 MB, FAIL by 0.8 MB on the NT heap) |

The Part column names the 05-33 part rows a cell serves; "step map only" marks STOR-02 B1 and STOR-02 G2, which the step map of 05-33-PLAN.md lists but no STOR-02 part row names. 05-33's not-passed cells for these requirements were exactly B1, M1 and M4; the other 13 are cited from the 05-33 run.

### Builds of the cited cells

The cited cells ran on 410a4d4d (05-33) and the re-run on d9d0d6af. The code between them: `git diff --name-only 410a4d4d d9d0d6af -- crates/sucrose-store crates/sucrose-http apps/sucrose/src` lists nothing, so the store worker, the store client and the posts did not change. Over crates, apps, xtask, Cargo.toml and Cargo.lock the diff lists 23 files: 13 in the Portal (the store page and sidebar, the card texts, the library card, i18n, theme, assets, dialogs, settings rows and status bar), 5 in sucrose-core (collation, library texts, their tests and the manifest of the crate), 3 for the sucrose.exe manifest and its test (the segment heap), and Cargo.toml and Cargo.lock (icu_collator for D-057; serde_json 1.0.157 and pin-project-lite 0.2.19 from 42444b6a). Nothing under crates, apps, xtask, Cargo.toml or Cargo.lock changed after d9d0d6af (only planning files). CI run 48068594733 (workflow Rust) at d9d0d6af5e389563a9cee85f485b948850d1d66e succeeded: the jobs fmt, deny and the six check jobs (windows-latest x86_64 and i686, windows-11-arm, ubuntu-latest, ubuntu-24.04-arm, macos-latest) all succeeded; each check job runs `cargo clippy --workspace --all-targets` and `cargo test --workspace`, which does not run the ignored live tests of U2 (each `live_store_` test in apps/sucrose/tests/store.rs carries an ignore attribute). The UAT run on d9d0d6af read the live index and cards through the same service code.

### The second Download post of 05-33 (STOR-01)

G3's check held for both Download posts: sent after T2, each answered 200, `status=422` 0 (05-33 Log findings G3). The second post came from a click on an idle card, which installs, as in the legacy app, so it went outside the one install the maintainer approved for B2 (05-33 Deviation 7), into the scratch library only, and the orchestrator told the maintainer at the time. It is read as a consent deviation of that run, recorded, not as a failed proof, and it stays in 05-33's history. The UAT sent no post.

**Complete rule re-applied (case 1):** the rule of 05-33-PLAN.md says "(1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`". Every one of the 18 cells passed (5 re-run, 13 cited), so STOR-01, STOR-02 and STOR-03 are listed in `requirements-completed` (now STOR-04, STOR-05, FMT-05, STOR-01, STOR-02, STOR-03). 05-33's note that /gsd-verify-work could mark STOR-02 once the maintainer judged B1's defects separate from the cache and index behavior is settled by the clean re-run. UI-06 stays out (the UAT's tests 3-4 gave G-05-3a and G-05-3b, and 05-37 marks it), and SVC-06 and UI-04 are never listed in Round B. The six lines that stay as the history of the first run each carry a pointer to this addendum: the `provides` bullet "Three requirements marked Complete", the key decision "STOR-04, STOR-05 and FMT-05 are Complete;", the bold summary line "Round B is proven", the "Case 2, left out" bullet of "Outcome by the Complete rule", the first bullet of "Findings for /gsd-verify-work" and the "Next Phase Readiness" paragraph that begins "Round C may start".

**Line endings:** the five files of this change are LF (D-051), and docs/FEATURES.md keeps its missing final newline.

## Self-Check: PASSED

Files found: the three docs, this SUMMARY, the five measurement files, the pseudo capture, the backup's `restore.txt`, the copied Service log. Commit found on HEAD: 9069ec1b. The docs and this SUMMARY are LF.

Addendum (2026-12-08, STOR-01, STOR-02, STOR-03) checked: the M1 summary re-run printed the numbers above; each M4 file holds one service process (22.46 and 28.61 MB); no store worker ran in the M4 after sample; the rewritten Portal log differs from its trimmed copy only in 16 pages fields and the copy holds every page shown line of the series; the target/uat-05 Service and Portal logs hold no error-level, panic, post or install line; no store, HTTP or service source changed between 410a4d4d and d9d0d6af; CI run 48068594733 succeeded at d9d0d6af; the cells table matches the 05-33 step map (18 cells, all passed); quick 261208-prc, docs only.

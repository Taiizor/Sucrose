---
phase: 05-m4-product-features
plan: 98
subsystem: round-e-checkpoint
tags: [maintainer-checkpoint, round-e, updater, telemetry, svc-06, ui-04, signpath, update-keys, stay-awake, packaging]
requires:
  - phase: 05-m4-product-features
    provides: "Round E plans 05-76..05-97 (updater, signature format, installer, uninstaller, SignPath workflow, 24 translations)"
provides:
  - "U0..U4 on HEAD 388f7890 plus the U0 commit: the awaited-translation filter is gone, 4192 workspace tests pass, 225 of 227 exact names found (the other 2 under their real spelling), Linux and deny checked, the local x64 package verifies"
  - "The maintainer's run (PP deferred, K1, SP1, SA, UP, UI, SIG), one real Update post (status 200), the Stay Awake override written and removed again"
  - "The three signed installers, .7z files and .sig files of the SignPath test-signing run 49568338603 under target/round-e-release/release-<arch>/, verified (verify-package, Authenticode, tampered copy, update-verify verified Active x3)"
  - "SVC-06 and UI-04 marked Complete by the Complete rule (case 1); SVC-03, SVC-04 and TRAY-02 are not listed"
affects: [05-99, gsd-verify-work, release-signing]
plan_head_before: 388f7890d11d18111ea63340c8b855e3d1b0f656
plan_head_after: 8126d0bdaa09b80493f2172987cdfefc19966d4c
actuals:
  tokens: 39400
  tasks: 3
  commits: 5
tech-stack:
  added: []
  patterns:
    - "A runbook check is written from the log lines the code really writes (the tracing field is quoted: kind=\"manual\"), not from the plan's wording"
    - "CI1 reads the signed artifacts (release-<arch>, installers-signed, binaries-signed), never the stage artifacts installer-<arch>, which are unsigned"
key-files:
  created: []
  modified:
    - xtask/src/localize.rs
    - crates/sucrose-update/src/keys.rs
    - apps/sucrose/src/update.rs
    - crates/sucrose-update/src/signature.rs
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - docs/RELEASE.md
key-decisions:
  - "SVC-06 and UI-04 are Complete (case 1): every cell of their rows passed (U1 names, UP, G1 with the corrected pattern, UI)"
  - "SVC-03, SVC-04 and TRAY-02 are never listed here; their last parts run in 05-99"
  - "PP deferred (sonra): both privacy placeholders stay; this run's packages carry them; they must be written before release-signing"
  - "The packages of this run were built from e15d907c, before the K1 keys: the installed products carry an empty RELEASE_KEYS; the .sig files verify against the keys of HEAD"
  - "The Stay awake row is done although no Windows prompt was seen: the maintainer's UAC is off, the record and the overrides were written and removed as the reads show"
  - "docs/DECISIONS.md D-063 still says the key set stays empty until 05-98: the file is append-only, so the sentence is left and this SUMMARY and FEATURES say what happened; a later decision entry can supersede it"
requirements-completed: [SVC-06, UI-04]
duration: about 4 h 50 min wall clock (agent start 12:50Z, Task 1 done 13:19Z; the maintainer's run 14:48Z to 17:31Z and the CI build 16:17Z to 16:42Z were driven by the orchestrator; Task 3 finished about 17:55Z)
completed: 2026-12-15
status: complete
coverage:
  - id: D1
    description: "The one real Update post of a manual check with Share Usage Statistics on"
    requirement: "SVC-06"
    verification:
      - kind: e2e
        ref: "target/round-e-logs/Service.2026-12-15.log: update check started kind=\"manual\", update post status=200, update check result=up-to-date 26.11.22.1"
        status: pass
      - kind: unit
        ref: "update::tests::a_manual_check_posts_visible_then_reports_up_to_date"
        status: pass
    human_judgment: false
  - id: D2
    description: "The Update group on the Other page and About's Last Checked line and Check for Updates button"
    requirement: "UI-04"
    verification:
      - kind: unit
        ref: "other_update_group_draws_its_rows_in_the_legacy_order; about_shows_last_checked_and_check_for_updates_sends_the_request"
        status: pass
    human_judgment: true
    rationale: "The look of the rows is the maintainer's: they answered tamam after looking at the release Portal"
  - id: D3
    description: "The Stay Awake override is written and removed again"
    verification:
      - kind: e2e
        ref: "target/round-e-proofs/SA-after-off.txt and SA-after-on.txt; Service log power override done x2"
        status: pass
    human_judgment: false
  - id: D4
    description: "Three signed installers, archives and update signatures"
    verification:
      - kind: e2e
        ref: "target/round-e-proofs/CI1-signed-run.txt and SV.log"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 98: Round E first checkpoint Summary

**One real Update post proven, the Update rows seen, the Stay Awake override written and removed, and three SignPath test-signed installers with Ed25519 update signatures that verify against the embedded keys (SVC-06 and UI-04 Complete)**

## Performance

- **Duration:** about 4 h 50 min wall clock; most of it the maintainer's run and the CI build.
- **Started:** 2026-12-15T12:50Z (agent); the maintainer said start at 14:48:30Z; the run ended 17:31:07Z.
- **Tasks:** 3 (Task 1 unattended, Task 2 ready gate, Task 3 the maintainer's run, CI1, SV, G1..G4, docs).
- **Files modified:** 7 (list above); commits below.

## Accomplishments

- U0 removed the test-only awaited-translation filter; the plain locale test is back and passes.
- U1..U4 passed on the release build of HEAD (details in the U table).
- The maintainer's run: PP deferred, K1 done in their own terminal, SP1 (the secrets, the variable, the two artifact configurations through the browser MCP, the SignPath GitHub App), SA, UP, UI and SIG all answered tamam or with the exact label.
- CI1 and SV on the signed files passed; G1..G4 passed (G1 with the corrected pattern).

## Task Commits

1. **Task 1 (U0): the plain locale test** - e15d907c (test)
2. **K1 (orchestrator, after the maintainer's own command): the two release public keys** - 65e091c0 (feat); **the follow-up of the update tests that compared the key set by address** - df31ef1b (test)
3. **Task 3 docs: FEATURES (Telemetry, Settings pages, Stay awake), MEASUREMENTS row, keys.rs comment** - 53bac225 (docs)
4. **Task 3 docs: the SignPath GitHub App in docs/RELEASE.md** - 8126d0bd (docs)
5. **Plan metadata:** the commit after this file (docs: complete plan)

## What I ran and what I only read

Ran: every command of the U table, the runbook scripts through the orchestrator, my CI1 script on the signed files, the G checks, the Task 3 verify with the corrected patterns, and "cargo xtask ci" at the end (exit 0, 4192 passed, 0 failed, 141 ignored). Only read: the maintainer's answers and the SignPath, GitHub and browser steps (the orchestrator's record, target/round-e-proofs/run-record-98.json), the Rust CI run 49577999392 and the Release run 49568338603 (gh run view). Not run: the elevated helper with a real prompt (the maintainer's UAC is off), the packages themselves (no installer was started; Sandbox trials are 05-99), anything on ARM64 (no machine). The payload programs inside the installers were not extracted: their signatures are read from the binaries-signed artifact that the installer stage packs, not from inside the installer.

## U table (Task 1)

| Step | Result | Quoted evidence |
|---|---|---|
| U0 | PASS | e15d907c; the filter symbols are gone from the code lines of xtask/src/localize.rs; target/vlog/98-0.log: "localize::tests::the_committed_locale_files_have_no_problem ... ok"; clippy -p xtask clean; i/lf w/lf |
| U1 | PASS (2 retries, 2 names by spelling) | 14 logs under target/round-e-proofs/U1-N.log, all exit 0, a passed line each, no FAILED. xtask ci 4192 passed, 0 failed, 141 ignored; localize --check exit 0, 75 lines all "... is current (N keys)"; update 41, http 77, ipc 131, core 178, platform 373, sucrose 1265, portal 910, setup 79, elevate 2, xtask 236, the two live tests 2, the two update-trial tests 2. U1-2..U1-7 first failed at once with "WSL ... UtilAcceptVsock accept4 failed 110" (a WSL interop error while Docker built); the logs are kept as WSLERR-U1-N.log and the six commands were rerun, all exit 0. Names: 227 listed, 225 "ok", 2 "MISSING main::tests::the_helper_has_no_log_window_or_settings_call" and "MISSING main::tests::the_helper_takes_only_a_closed_verb": both tests ran and passed as "tests::<name> ... ok" (U1-1.log, U1-11.log); sucrose-elevate is a binary crate, so libtest prints no "main::" prefix. The SVC-04 rows that cite them are not marked here |
| U2 | PARTIAL: Linux container FAIL (harness and 5 tests), deny PASS | target/linux-check/round-e.log: "rustc 1.100.1", clippy ok, 3981 passed, 9 failed. 4 setup consent tests failed with "Read-only file system" (the container mounts the repository read-only and consent.rs Scratch writes below ../../target); target/linux-check/round-e-rerun.log with a writable /src/target volume: setup 37 passed, 0 failed. 5 sucrose-portal tests fail in the container in both runs: dialogs::create::tests::create_gif_tile_comes_first_and_its_drop_zone_opens_the_picker, create_application_has_arguments_with_its_counter_and_others_do_not, create_guard_refused_disables_create_and_a_new_pick_rescans, create_video_tile_follows_gif_and_url_and_reads_its_note, create_web_guard_panel_shows_scanning_then_ready (all "one CreateTheme: []"). The Rust CI run 49577999392 on df31ef1b is green on every leg including ubuntu-latest x86_64, ubuntu-24.04-arm, macos-latest aarch64, the Windows legs, deny and fmt, so these five fail only in my container. cargo deny check: "advisories ok, bans ok, licenses ok, sources ok" (exit 0). Lock diff against 6cb15ec8: added names are exactly sucrose-elevate, sucrose-setup, sucrose-update |
| U3 | PASS | check-imports exit 0 (last line ok); package --arch x86_64 exit 0; verify-package last line "package ok Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.1.exe"; installer 369,833,640 bytes, .7z 348,110,241, payload 342,543,971 bytes, 607 files, 374 PE files all x64 |
| U4 | PASS | scratch target/round-e (Turkish, AppVisible, consent answered, TelemetryData and ExceptionData false, Discord off, Update.Auto false, LimitValue 1 Kilobyte, StayAwake on, library pinned in the scratch folder); U4-before.txt: neither HKLM\Software\Sucrose\PowerOverride nor the PowerRequestOverride\Process key existed; 2 privacy placeholders; RELEASE_KEYS empty; warm-up Portal 30128 and service 53892 stopped by id and confirmed, Log folder removed |

## The maintainer's run (replies verbatim, with a translation)

Times are UTC from steps-98-times.txt and the run record.

| Step | Reply (verbatim) | Translation | Label recorded |
|---|---|---|---|
| Gate 14:48:30Z | Başla | start | start |
| PP 14:51:36Z | sonra | later | PP deferred: sonra |
| K1 14:52:50Z | tamam | okay | K1 tamam |
| SP1 15:00:05Z (question) | biraz daha detay verebilirsin. browser mcp ile signpath'ı açtım, token de oluşturdum. ama bu secrets ve variables kısımlarını tam anlamadım.. | you can give a bit more detail; I opened SignPath with the browser mcp and created the token, but I did not fully understand the secrets and variables parts | (free question) |
| SP1 15:35:10Z | repository secretsleri ekledim, browser mcp ile şu xmleklemelerini yapsana sen | I added the repository secrets; please do these XML additions yourself with the browser mcp | (free reply; the orchestrator added both artifact configurations, both VALID) |
| SP1 15:38:11Z | push onaylandı | push approved | SP1 push onaylandı |
| SA 15:41:01Z | kapattım ama izin falan sormadı. izin dediğin UAC ise bende kapalı. | I turned it off but it did not ask for permission; if you mean UAC, it is turned off on my machine | (free reply to the off toggle) |
| SA 15:42:28Z | tamam | okay | SA tamam |
| UP 15:44:24Z | sorun var | there is a problem | then the free question below |
| UP 15:45:07Z | portal içerisinde uygulama güncel mesaj çıktı ve kendiliğinden sucrose kapandı | the up-to-date message appeared inside the Portal and Sucrose closed by itself | this is the planned stop (up-wait.sh ends the Portal and then the service as soon as the result line is written) |
| UP 15:45:43Z | tamam | okay | UP tamam |
| UI 15:47:36Z | tamam | okay | UI tamam |
| SignPath 16:13:49Z | browser mcp ile baksana istek yok çünkü sayfada | look with the browser mcp, there is no request on the page | (the first run had no signing request) |
| SignPath 16:16:51Z | kurdum | I installed it | the SignPath GitHub App on the repository |
| SignPath 16:19:50Z | onayladım | I approved | (the rerun of the failed job) |
| SignPath 16:31:14Z | nasıl onaylayacağım anlamadım ki | I did not understand how I would approve | both requests had Completed without a manual approval |
| SIG 17:30:36Z | tamam | okay | SIG tamam |

Final record: target/round-e-proofs/steps-98.txt is "PP deferred: sonra | K1 tamam | SP1 push onaylandı | SA tamam | UP tamam | UI tamam | SIG tamam".

- **PP:** deferred. Both placeholders stay in .github/PRIVACY_POLICY.md (retention period and deletion procedure); this run's packages show them; they must be written before release-signing (D-45; no requirement depends on it).
- **K1:** the maintainer's own command wrote the two key pairs outside the repository; I read only the keys.rs diff (16 added lines, Active then Backup). The orchestrator committed 65e091c0 (keys, plus the test an_empty_trusted_key_set_refuses_every_signature, which now accepts NoTrustedKey or UnknownKey) and df31ef1b (two update tests of apps/sucrose compared the key set with std::ptr::eq on a const slice; now by value). The pre-push workspace gate was 4192 passed, 0 failed; cargo xtask ci at the end of this plan is the same.
- **SP1:** the maintainer pushed develop-rust themselves (up to e15d907c at 14:52Z, and the K1 commits before 15:35Z), so the orchestrator's push printed "Everything up-to-date". Release run 49568338603 first ran without secrets (the SignPath step was skipped). After the secrets and variable and the two artifact configurations, the run was re-run: the first submit failed with "400 Bad Request: Failed to retrieve GitHub App token. Ensure that the GitHub App 'https://github.com/apps/signpath' is installed and not suspended"; after the app was installed the failed job was re-run and both requests Completed without a manual approval (the test-signing policy has none); the run ended "completed success" (all 11 jobs success). It built commit e15d907c, so the packages do not contain the K1 keys.
- **SA:** both checks PASS (below). The maintainer's UAC is off, so no Windows prompt appeared: that part of the plan's wording ("asks the prompt once") was not observed.
- **UP:** see G1..G4.
- **UI:** tamam.

## SA reads (target/round-e-proofs/SA-after-off.txt, SA-after-on.txt)

- After the off toggle: record HKLM\Software\Sucrose\PowerOverride holds sucrose.exe and msedgewebview2.exe with REG_SZ "DISPLAY SYSTEM"; PowerRequestOverride\Process holds both with REG_DWORD 0x3; log "power override requested verb=power-override-add" then "power override done verb=power-override-add". Baseline (U4-before.txt): neither key existed.
- After the on toggle: neither the record nor the two overrides exist; both keys list the same names as the baseline (none); log "power override done verb=power-override-remove"; requested=2, done=2, failed_or_refused=0. PASS PASS.

## CI1 and SV (the signed files)

The first CI1 pass of the orchestrator's script read the unsigned stage artifacts (installer-<arch>, "NotSigned", also for its tampered copy). I redid CI1 on the signed files (target/round-e-proofs/CI1-signed-run.txt, CI1-signed-signers.txt, CI1-signed-<arch>.log):

- verify-package on release-<arch>/ installers: "package ok Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.1.exe", "..._x86_...", "..._ARM64_..." (exit 0 each). Machine types: 374 PE files all x64, 373 all x86, 361 all ARM64; the four programs carry ProductName Sucrose and ProductVersion 26.11.22.1; "ok upstream: no upstream file is signed by SignPath Foundation" for all three. The release-<arch> installer is byte-identical (SHA-256 prefix equal) to the installers-signed one.
- Get-AuthenticodeSignature of the three installers and the twelve signed programs (binaries-signed/<arch>/): every one reads "UnknownError" with signer "CN=Test certificate for 'Sucrose Wallpaper Engine [OSS]'" (the SignPath test certificate, not trusted by Windows, as expected). The same programs in binaries-unsigned and the installer-<arch> stage artifacts are unsigned.
- Tampered copy of the signed x64 installer (one byte at offset 277410978 of 369881304 changed): untouched installer "UnknownError"; tampered copy "HashMismatch" (the WinVerifyTrust TRUST_E_BAD_DIGEST that Platform::authenticode_publisher returns as TrustError::BadSignature). The overlay is covered by the signature. PASS.
- SV: cargo xtask update-verify without --test-keys on the three .sig files (Sucrose_Bundle_x64_26.11.22.1.sig 678 bytes, x86 678, ARM64 684): "verified Active" x3 (SV.log). PASS. The embedded keys are those of HEAD.

## Log checks G1..G4 (target/round-e-logs, G-checks.txt)

- **G1:** one "update post status=200" and one "update check started kind=" line; the plan's pattern "kind=Manual" never matches the real line, because tracing quotes the field and the value is lower case: the line is update check started kind="manual". With the corrected pattern G1 PASSES (one Update post, one manual check, then "update check result=up-to-date 26.11.22.1"). The original pattern is a plan defect (recorded as a deviation).
- **G2:** no download, search, exception, publish or report write with status 200; one "online post status=200" and one "analytic post status=200" (sent when the statistics were turned on, accepted in 05-CONTEXT D-01 item 7). PASS.
- **G3:** "power override done" x2, no "power override failed" or "refused". PASS.
- **G4:** no "panicked" and no ERROR line. PASS.
- Observed, not a failure: a second manual request 8 ms after the first logged "update check already running manual=true" and was ignored.
- The maintainer deletes the server records of the scratch installation ID 0ab39303-… (one Update record, one Online, one Analytic): their own task; not confirmed in the run record.

## Requirement parts × proof, outcomes

| Row | Outcome |
|---|---|
| SVC-03 rows (signature format and keys, check, download, windows, modes, trial build) | U1 names all ok; K1 done; SIG and SV PASS (verified Active x3); UP PASS (the check read the real release list and answered up-to-date); CI1 tampered copy PASS. Not marked: completes in 05-99 S7 |
| SVC-04 rows (helper, installer OS calls, package, migration, window, runtime, uninstaller, versions and packages, Sandbox generator) | U1 names ok except the two spelling cases; U3 and CI1 PASS (three packages verify). SP1 PASS (one push, one test-signing run). Not marked: completes in 05-99 |
| SVC-06: the Update post | U1 names ok (update_post_reaches_the_fake_server_with_the_installation_id, update_fields_outside_the_controller_rules_are_not_sent, the_fake_server_refuses_an_update_post_like_the_controller, a_manual_check_posts_visible_then_reports_up_to_date, an_automatic_check_posts_the_stored_auto_type, no_post_is_sent_before_the_answer_or_with_statistics_off); UP PASS; G1 PASS. Complete |
| TRAY-02 | U1 tray_menu names ok; UP used the tray's Check for Updates. Not marked: Update Progress is seen in 05-99 S7 |
| UI-04: the Update group and CURRENT_ROUND | U1 names ok (settings_host update tests, other_update_* , rtl_other_update_group_mirrors, setting_rows_*, the_update_setting_changes_round_trip); UI PASS (tamam). Complete |
| UI-04: About's Last Checked and Check for Updates | U1 names ok; UI PASS. Complete |
| UI-04: tests that exist at 6cb15ec8 | U1 names ok |
| Stay Awake override (D-065) | U1 names ok; SA PASS; G3 PASS; the FEATURES Stay awake row is done |
| D-45 | PP deferred (no requirement) |
| D-22 translations | U0 and U1 PASS (plain locale test ok, localize --check exit 0) |

## Marks by the Complete rule

- **SVC-06:** case 1, every proof of its last part passed: listed in requirements-completed.
- **UI-04:** case 1: listed.
- SVC-03, SVC-04 and TRAY-02 are not listed (their last parts run in 05-99).
- The two backstop truths (Arabic and Hebrew mirroring rest on the rtl_ tests; the aarch64 package is built and verified, never started) are unchanged.

## Deviations from Plan

**1. [Rule 3 - Blocking] The Task 1 verify fails on the stamp itself.** The command "find target/round-e-proofs ... ! -newer target/round-e-proofs/run-start.stamp" also lists run-start.stamp, which sits in the folder it is compared against. With "! -name run-start.stamp" the whole verify exits 0 (target/vlog/98-verify-fixed.sh).

**2. [Rule 3 - Blocking] WSL interop errors.** U1-2..U1-7 failed at once with "UtilAcceptVsock accept4 failed 110" while Docker was building; the logs are kept (WSLERR-U1-N) and the six commands were rerun.

**3. [Rule 1 - Plan defect] Two exact names.** main::tests::the_helper_* are tests::the_helper_* in the binary crate; both passed.

**4. [Rule 1 - Plan defect] The G1 and verify pattern "kind=Manual"** never matches the log line (kind="manual"); the corrected count is "update check started kind=" (exactly 1).

**5. [Rule 3 - Blocking] The Linux container mounts the repository read-only**, which fails four setup consent tests that write below target/; they pass with a writable target volume (sucrose-linux-repotarget, left in Docker).

**6. [Process] CI1 first read the unsigned stage artifacts** and was redone on the signed files (above).

**7. [Process] K1 follow-ups and the push were done by the orchestrator and the maintainer** (65e091c0, df31ef1b; the maintainer pushed); the packages therefore predate the keys.

**8. [Rule 2 - Docs true] keys.rs comment and RELEASE.md.** The RELEASE_KEYS doc comment said the set is empty until 05-98; it now says the keys are embedded since K1. docs/RELEASE.md names the SignPath GitHub App and the missing manual approval of test-signing. The D-063 sentence "The set stays empty until plan 05-98" in docs/DECISIONS.md is left (append-only file).

**9. [Process] The plan's "the Windows prompt" of SA** was not seen (UAC off); the reads are the proof.

**Total deviations:** 9 (3 blocking fixes, 3 plan defects, 2 process, 1 docs). **Impact:** none on the marks.

## Issues Encountered

- The first release run had no signing request until the secrets, the variable, the artifact configurations and the SignPath GitHub App were in place; the whole SP1 step took about 2.5 hours of the maintainer's time.
- Rust CI run 49568338388 (the push at 14:52Z) is no longer readable (gh run view answers 404); the orchestrator recorded it as failed on two timing tests (see the findings). The later run 49577999392 on df31ef1b is green on all 8 jobs.

## Names later plans rely on

- **Signed packages for 05-99:** target/round-e-release/release-x86_64, release-i686 and release-aarch64, each with Sucrose_Bundle_.NET_Framework_4.8_<x64|x86|ARM64>_26.11.22.1.exe and .7z; the .sig files are release-x86_64/Sucrose_Bundle_x64_26.11.22.1.sig, release-i686/Sucrose_Bundle_x86_26.11.22.1.sig and release-aarch64/Sucrose_Bundle_ARM64_26.11.22.1.sig. They were built from e15d907c: the products inside carry an EMPTY RELEASE_KEYS (a product update check from them cannot verify a release signature), while the .sig files verify against the keys of HEAD.
- **Release workflow:** Actions run 49568338603 (artifacts binaries-signed, installers-signed, release-<arch>).
- **Public key set:** crates/sucrose-update/src/keys.rs RELEASE_KEYS (Active, Backup).
- **Log line patterns:** update check started kind="manual", update post status=200, update check result=up-to-date 26.11.22.1, power override requested verb=power-override-add|power-override-remove.
- **Runbook (not committed):** target/round-e-proofs/runbook/*.sh, run-record-98.json, CI1-signed-run.txt, G-checks.txt.
- No code symbol was renamed or added by this plan.

## Open findings for /gsd-verify-work

The maintainer decides; none was fixed here.

- 05-76: a bad --elevated command line to sucrose.exe now takes the usage-error path and starts the log (it used to end quietly); new CI step check-imports and the helper build on Linux/macOS only read until the maintainer pushes.
- 05-78: release::choose answers UpToDate for an empty channel or an unreadable tag (Choice has no variant for it); task 1 had no separate RED commit (tests and code committed together).
- 05-79: UpdateDeps::product takes the User-Agent; every HttpError of the release read is reported as NoConnection; choose UpToDate for an empty channel/unreadable newest tag kept; live Kernel/Release read twice (reads only).
- 05-80: vcruntime140.dll signer on this machine is "Microsoft Windows Software Compatibility Publisher" (test asserts prefix "Microsoft"); a 206 for another start deletes the part and retries without Range; failed downloads delete the folder; module ends at Verifying with files kept (05-82 hands over); request total of a resumable download is 24 h; sucrose dev-depends on sucrose-update with test-keys+signing (trusted_keys() is RELEASE_KEYS in every build).
- 05-81: compact Update window still draws Minimize/Maximize (shared TitleBar); UpdateWindow takes the Portal registration (a normal Portal launch gets AlreadyOpen while it is open; UI-SPEC "remember a second launch" not done); Portal stamps Update.Time itself on Checking.
- 05-82: TestService::start_migrated (ignored desktop tests) inherits the maintainer's own Update.Auto: such a run can start an automatic check (and an Update post if the migrated consent and TelemetryData allow it); exit after installer start waits during a library move; an open Portal dialog shows an automatic failure.
- 05-83: per-second key uses %{unit}; the service also accepts the already-stored unit (migrated Terabyte); real Portal layout of the group not looked at (the maintainer looked at it in UI of this plan and answered tamam).
- 05-84: WindowsOverrides is pub(crate); only the helper verb power-override-remove runs remove_recorded on the real store (05-90 uses that verb or adds a wrapper); D-065 placed after D-063, D-064 left for 05-92.
- 05-85: an empty container key HKCU\Software\SucroseTest remains (test scratch subkeys are removed on drop; the GPU tests used the same pattern before); Win32_Storage_FileSystem feature added to sucrose-platform windows dep.
- 05-86: RealOs (real stop/terminate/start) has no test; swap retry loop untested; recover_leftovers may delete App.old-* if a rollback could not move the bad App away; until 05-88 a non-silent start (incl. --update alone) is a usage error (exit 64); RealOs::stop waits 10 s while the service runs.
- 05-87: shortcut and Uninstall-entry write failures do not roll back (logged as InstallReport.warnings; next setup rewrites them); a rollback after a failed startup conversion keeps the Rust entry it wrote; elevate tests shared a scratch folder (fixed cab82ba0).
- 05-88: consent page shows PRIVACY_POLICY.md placeholders until 05-98 (they stay: PP deferred); RTL whole-sentence isolation not done in the setup (values only); monitor-under-pointer match may miss at non-100% scale; GPUI-drawn tests of Task 1 were written with the implementation (no RED run); setup capture taken in the default (Turkish) OS language showing English (no setup.tr.yml yet).
- 05-89: runtime notice asked through Host::runtime_missing; InstallOs::runtime() default None; download folder App.new-runtime-<id>; payload-less window not re-run; CLAUDE.md non-negotiable 3 still says VC++ is user-installed (05-92 Task 3 rewords it).
- 05-90: UserinitBackup kept when the token could not be removed; Delete Settings data-folder guard; machine_entries read failure asks the prompt; quiet exit codes 0 removed/not-installed/entry-left, 1 failed; question and end pages drawn only in GPUI tests.
- 05-92: Task 1 no RED commit; one SignPath request per stage covers all three architectures (two approvals per release; the test-signing policy needed none); rust-cache not used in release.yml; SignPath artifact configurations never run against SignPath before this plan (now run once, both VALID, run 49568338603 success); a push that changes release.yml starts a real test-signing run (stops before the first request while SIGNPATH_API_TOKEN/SIGNPATH_ORGANIZATION_ID are missing).
- 05-93: C# package size in the plan was the .7z size (generator uses the list size of the .exe, 357,392,312); Task 2 no RED commit; 05-99 risks: step 7 installs trial N (26.11.22.1) over the real 26.11.22.1 of step 5 (same-version install), tools\xtask.exe needs the VC++ runtime (N setup downloads it), tar on .7z / C# /s / schtasks /Create lines never run.
- 05-95: executor stalled ~20 min on an unanswered permission prompt for "cd <root> && bash -c <verify>"; stopped and resumed by the orchestrator; both tasks in one commit.
- **New, 05-98:** (a) five sucrose-portal dialogs::create tests fail in my Linux container in two runs ("one CreateTheme: []") while the Linux CI legs of run 49577999392 pass; the cause is not found (environment of the container or a Linux-only test dependency); (b) apps/sucrose-setup consent.rs tests write their scratch folder below the workspace target (new tests must use a per-process scratch folder outside the repository, orchestrator note 14), which fails on a read-only checkout; (c) Rust CI run 49568338388 (the 14:52Z push) was reported failing on a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once (x64, known load-sensitive) and system_clear_cache_empties_the_cache_and_keeps_web_data_and_properties (i686, second clear answered Busy: a 05-68 test race); the green run 49577999392 passed both, so both stay load-sensitive; (d) the products in the 05-98 packages carry an empty RELEASE_KEYS because the push ran before K1 landed in the build; the real release must be built after the keys (it will be); (e) a second manual check request 8 ms after the first is answered "update check already running" (harmless, not understood: the tray and the window may both ask); (f) the SA step did not show the UAC prompt (UAC off on the maintainer's machine), so the prompt text and the refusal path of the helper were not seen on the real machine; (g) D-063's sentence about the empty key set is stale in docs/DECISIONS.md (append-only); (h) the privacy placeholders (retention period, deletion procedure) are still to be written before release-signing; (i) the maintainer still deletes the server records of the scratch installation ID.

## Known Stubs

None added by this plan. The two privacy placeholders are an open item of the maintainer (D-45), not a stub of the code.

## Threat Flags

None. The only new outbound traffic of this plan was the one Update post, the Online and Analytic posts the maintainer accepted, the push and the SignPath run of the maintainer's own approval. No private key, token or key folder was read, printed or opened by an agent (T-05-206, T-05-207, T-05-269 held); the two Stay Awake writes were removed again (T-05-208); the Portal and then the service were stopped by their recorded ids as soon as the result line was written (T-05-268).

## Self-Check: PASSED

Files found: crates/sucrose-update/src/keys.rs, docs/FEATURES.md, docs/MEASUREMENTS.md, docs/RELEASE.md, xtask/src/localize.rs, target/round-e-release/release-x86_64/Sucrose_Bundle_x64_26.11.22.1.sig, target/round-e-proofs/CI1-signed-signers.txt, G-checks.txt, SV.log. Commits found in HEAD: e15d907c, 65e091c0, df31ef1b, 53bac225, 8126d0bd. The Task 3 verify (corrected patterns) exits 0; cargo xtask ci exits 0.

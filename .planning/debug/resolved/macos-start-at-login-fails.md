---
status: resolved
trigger: "macOS start at login fails on the hosted Intel images: the two defects in 06-25-SUMMARY.md \"Not proven\", evidence in target/macos-ci/51390517975/"
created: 2026-12-23T18:41:32.000Z
updated: 2026-12-23T21:54:23.000Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: "Bohrbug (defect 2); defect 1: not deterministic, it varies between copies of the app on one runner"
hypothesis: "defect 2: confirmed, fixed and proven on a Mac. Defect 1: OPEN and watched, seen again, cause not known (the maintainer's decision); it goes on in deferred-items.md of phase 06 and in RM-35, not in this session"
test: "done: CI run 51434798707, step 'macOS login item that starts nothing (Round B)', on the three macOS legs"
expecting: "met on all three: way=UnknownArgument, case=fell-back-to-file, entry=file marked=true, NotRegistered at all three looks, repair=Nothing, no SMAppServiceErrorDomain line"
next_action: "none: the session is closed. When a CI run or a real Intel Mac shows the dead item again, start from the evidence of 2026-12-23T21:54:23.000Z below (two registrations of one copy dead, the next copy started)"

## Symptoms
<!-- Written during gathering, then IMMUTABLE. Confirmed by the maintainer on 2026-12-23. -->

expected: |
  Normal startup on macOS starts Sucrose once at login. The login item inside Sucrose.app (SMAppService agent) is used;
  when macOS does not start it, Sucrose falls back to its LaunchAgent file in ~/Library/LaunchAgents and that file stays
  (D-50 of 06-CONTEXT, D-079 of docs/DECISIONS.md with its addendum, parts (e) and (f)).
actual: |
  Defect 1: on both hosted Intel images (macos-15-intel = macOS 15.8.3, macos-26-intel = macOS 26.7.3) launchd never starts
  the login item inside the app, ad hoc and self-signed alike, although SMAppService answers Enabled.
  Defect 2: the fallback then unregisters the item and writes the file, and the file starts Sucrose once; the service of that
  start removes the file about 1.4 s later (login_mac::plan_repair answers RemoveFile because SMAppService still answers
  Enabled). Start at login is lost from the next login on.
errors: |
  launchctl print: "last exit code = 78: EX_CONFIG", "job state = spawn failed"
  launchd: "Could not find and/or execute program specified by service: 128: The specified path is not a bundle: Contents/MacOS/sucrose"
  backgroundtaskmanagementd: "effectiveDisposition: FATAL ERROR - fullPath is nil, container=(null)"
  service log: "start at login: the file beside the login item inside the app was removed"
  test: "FAILED normal_startup_leaves_one_entry_and_no_second_sucrose: the next service removed the LaunchAgent file"
  macos-26-intel, ad hoc, also: "the answer to startup off: Some(StartupInfo { mode: Normal, entry_present: true, ... })"
  turning startup off afterwards: "login item failed: SMAppServiceErrorDomain 144"
reproduction: |
  Only on GitHub's hosted Intel Macs: apps/sucrose/tests/macos_app.rs, normal_startup_leaves_one_entry_and_no_second_sucrose
  (rust.yml steps "macOS app tests (Round B)" and "macOS login item, self-signed (Round B)"). Not reproducible on this
  machine (Windows and WSL). macOS code runs only after a push.
started: |
  macos-26-intel: failed in both runs that reached the test (51370611473 and 51390517975).
  macos-15-intel: worked in run 51370611473 (commit a2b264a7) with both signatures, failed in run 51390517975 (commit 7a369230).
  macos-latest (macOS 26.7.3, Apple Silicon): works in both runs.

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: "Defect 1 comes from a second copy of the app that LaunchServices, Spotlight or the background task records know"
  evidence: "All three name /Applications/Sucrose.app only, on both failing legs (log-macos-15-intel.txt, log-macos-26-intel.txt, 'explaining the login item')."
  timestamp: 2026-12-23T18:48:34.294Z
- hypothesis: "Defect 1 comes from mv instead of cp -R into /Applications"
  evidence: "Not necessary: macos-26-intel failed in run 51370611473 with cp -R. Not sufficient: macos-latest started the item in run 51390517975 with mv."
  timestamp: 2026-12-23T18:48:34.294Z
  correction: "2026-12-23T19:09:08.000Z: too strong. The evidence shows only that mv is neither necessary nor sufficient in general. For macos-15-intel it is NOT eliminated: started with cp -R (run 51370611473), never started with mv (run 51390517975), with both signatures. It stays a candidate beside a difference between the two runners; see Evidence of the same time."
- hypothesis: "Defect 1 comes from the bundle layout or the agent plist"
  evidence: "The same layout and plist started on macos-latest (both runs) and on macos-15-intel (run 51370611473, both signatures); other vendors' notarized apps fail with the same lines."
  timestamp: 2026-12-23T18:48:34.294Z
- hypothesis: "Defect 2: the fallback's unregister did not take because the item is dead"
  evidence: "Generation 5, not 3, at the next registration on both legs, and launchctl print found no job after it."
  timestamp: 2026-12-23T18:48:34.294Z
- hypothesis: "Defect 1 comes from the label the login item shared with Sucrose's LaunchAgent file"
  evidence: "Run 51434798707, macos-15-intel, ad hoc: the item was dead with its own label dev.sucrose.Sucrose.login, before any file existed (log-macos-15-intel.txt:6463, :6562)."
  timestamp: 2026-12-23T21:54:23.000Z
- hypothesis: "On macos-15-intel the move to /Applications (mv) decides defect 1 (the candidate the correction above left open)"
  evidence: "With mv launchd started both items there in run 51416069991, and in run 51434798707 the items of the self-signed app and of the forced test's copy, while the ad hoc app's was dead. mv is neither needed (macos-26-intel failed with cp -R) nor enough. Whether it makes a dead item more likely cannot be told from these counts."
  timestamp: 2026-12-23T21:54:23.000Z
- hypothesis: "Defect 1 is decided per runner or per kind of signature"
  evidence: "One runner (macos-15-intel, run 51434798707) had a dead ad hoc item, 2 min 43 s later a started self-signed one, and then an ad hoc copy whose item launchd ran (exit code 64, as the forced test wants)."
  timestamp: 2026-12-23T21:54:23.000Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-12-23T18:41:32.000Z
  checked: "orchestrator, before the session: target/macos-ci/51390517975/log-macos-15-intel.txt lines 6414-6690 (the ad hoc run of the test)"
  found: "launchctl print of the job: 'path = (submitted by smd.84)', 'program identifier = Contents/MacOS/sucrose (mode: 2)', 'parent bundle identifier = dev.sucrose.Sucrose', runs = 1, last exit code 78. The background task records list the app record (UUID F170DD2F..., identifier 2.dev.sucrose.Sucrose, URL file:///Applications/Sucrose.app/, disposition disabled) and the agent record (UUID 818729B7..., relative URL Contents/Library/LaunchAgents/dev.sucrose.Sucrose.plist, Executable Path Contents/MacOS/sucrose, Parent Identifier 2.dev.sucrose.Sucrose)."
  implication: "The agent record is complete and names its parent, but its container was null when the job was submitted."
- timestamp: 2026-12-23T18:41:32.000Z
  checked: "orchestrator: all four failing runs of the test in run 51390517975 (log-macos-15-intel.txt:6643 and :7259, log-macos-26-intel.txt:6720 and :7336)"
  found: "launchd logs 'Could not find and/or execute program specified by service: 128: The specified path is not a bundle: Contents/MacOS/sucrose' at each spawn. The line is not quoted in 06-25-SUMMARY.md. Before the registration backgroundtaskmanagementd logs 'record not found'; right at and after it 'effectiveDisposition: FATAL ERROR - fullPath is nil, container=(null)'."
  implication: "launchd got the relative program path without the app's place to resolve it against. Pointer, not a root cause: why the container is null on these images is open."
- timestamp: 2026-12-23T18:41:32.000Z
  checked: "orchestrator: the logs of run 51370611473 for lines of the same kind"
  found: "The system log part ('macos app: the system log:') was added to the test after that run, so the absence of the launchd and backgroundtaskmanagementd lines there says nothing. launchctl print there: exit code 0 on macos-15-intel and macos-latest, 78 on macos-26-intel."
  implication: "Compare only what both runs print."
- timestamp: 2026-12-23T18:41:32.000Z
  checked: "orchestrator: crates/sucrose-platform/src/login_mac.rs plan_repair and os_macos/login_item.rs repair_autostart, replace_item_with_file at HEAD aca6c0e5"
  found: "plan_repair answers RemoveFile for every registered status before it looks at may_go_back (from --from-login or the stand-in mark). The unit test a_file_beside_a_working_item_is_removed_at_the_next_start pins that for may_go_back = true only."
  implication: "Defect 2 is visible in the code and can be shown by a host unit test. disable_autostart, autostart_state (entry_of) and enable_autostart also trust the same status while the stand-in file is there: check them too (error 144 and the wrong answer to startup off)."
- timestamp: 2026-12-23T18:44:34.186Z
  checked: "target/macos-ci/51208480858 round-b.jsonl, all four images: the probe's status around unregister()"
  found: "register -> status 1, unregister() -> status 0 on macos-15, macos-15-intel, macos-26-intel and macos-latest, ad hoc and self-signed. The probe never loaded another job with the label of its agent. Its bundle identifier and its agent label were the same word too (dev.sucrose.probe), its plist has the same keys as Sucrose's but ProcessType, it was copied (cp -R) and signed in place, never registered with lsregister -f and never opened before the registration (the program was run by path)."
  implication: "unregister() by itself does change the answer of SMAppService. Something Sucrose's test does and the probe did not makes it answer Enabled again. Same words for bundle and label are not the cause of defect 1."
- timestamp: 2026-12-23T18:44:34.187Z
  checked: "macos_app.rs: how the fallback file is started; service logs of the four failing runs; log-macos-26-intel.txt:7272 and :7295"
  found: "The test runs 'launchctl bootstrap gui/501 <the file>': launchd then holds a job with the label dev.sucrose.Sucrose that came from the file. The service that job starts gets Enabled from SMAppService (it removes the file), and its unregister fails with SMAppServiceErrorDomain 144 in three of four runs. At the start of the self-signed test on macos-26-intel, with no such job loaded, the background record of the agent says disposition=[disabled, allowed, notified] and the service counted the registration as new, so SMAppService had answered not registered then."
  implication: "Candidate for defect 2: SMAppService answers by the label, so the job of Sucrose's own file (same label) reads as the item. The alternative (the unregister of the dead item did not take) is not yet excluded for the moment right after the fallback: nothing logged the status there."
- timestamp: 2026-12-23T18:48:33.746Z
  checked: "log-macos-15-intel.txt and log-macos-26-intel.txt: 'Generation' of the agent record 8.dev.sucrose.Sucrose at the first (ad hoc) and the second (self-signed) registration, with the order of the test's steps"
  found: "Generation 1 after the first registration, 5 after the second, on both legs, same UUID. In between the test's log has two unregister calls (the fallback at its 30 s and startup off) and the file with the same label. Between the two dumps the record went to [disabled, allowed, notified]. The identifier of the record is the item type and the label (8 + dev.sucrose.Sucrose)."
  implication: "enabled (1), unregistered by the fallback (2), enabled again by something (3), unregistered by startup off (4), registered (5). If the fallback's unregister had not taken, the count would be 3. The only thing between (2) and (4) is Sucrose's own LaunchAgent file, which has the label of the item, so macOS keeps one record for both. That one change is one step of the generation is read from another public dump (unregister 21 to 22, theevilbit), not documented by Apple."
- timestamp: 2026-12-23T18:48:33.746Z
  checked: "SMAppServiceErrorDomain 144 in three of four runs"
  found: "144 is launchd's 'Requestor lacks required entitlement' in public reports. It came where startup off ran while the job of the FILE (loaded by launchctl bootstrap) was loaded under the same label. In the fourth run (macos-26-intel, ad hoc) the test had booted that job out before the service's unregister ran, and there was no 144. After each 144 the service saw the entry gone, although launchd still held the file's job."
  implication: "SMAppService answers from the background task record, not from launchd's job list; its unregister also tries to remove launchd's job with the label, which here was not its own. Same root: one label for two entries."
- timestamp: 2026-12-23T18:48:33.746Z
  checked: "public reports of the lines of defect 1 (read 2026-12-23): github.com/AprilNEA/OpenLogi/issues/2309, github.com/corelli18512/kraki/pull/709, github.com/JustCodePL/ssh-tunnel-manager/pull/31; developer.apple.com/forums/thread/813148 could not be opened (verification page), only quoted by others"
  found: "OpenLogi: macOS 15.8.1 and 15.8.2 on x86_64, Developer ID signed: the same three lines ('not a bundle' 128, EX_CONFIG 78, 'fullPath is nil, container=(null)'), the same after resetbtm and a reboot, while a small probe app with the same layout started on the same Mac; it worked again after the item was allowed anew in System Settings. Kraki: macOS 26.6.2 VM, notarized Developer ID, same lines, re-registering keeps the same record and keeps failing, a restart cleared it. Both name a plain LaunchAgent with an absolute path or a restart as the way out. That Apple's support calls it a likely macOS bug is second-hand."
  implication: "Defect 1 happens to other, properly signed apps on Intel macOS 15 and on macOS 26. The bundle layout, ad hoc signing and the CI images are not needed for it."
- timestamp: 2026-12-23T18:48:33.746Z
  checked: "both Intel dumps: records of Sucrose, LaunchServices paths, Spotlight"
  found: "One app record and one agent record, one path /Applications/Sucrose.app in LaunchServices and in Spotlight; the app record has generation 0 and is the parent the agent names."
  implication: "No stale copy and no second record at the time of the failure."
- timestamp: 2026-12-23T18:50:29.915Z
  checked: "service.rs Event::StartupLegacy, startup.rs on_read, macos_app.rs set_startup; macos-26-intel ad hoc: 'the answer to startup off: mode Normal, entry_present true'"
  found: "The read at the service's start sends a Startup event to a connected Portal. The test took the first Startup event after its hello for the answer to its request. On macos-26-intel that read (repair 17:42:17.746, then two status calls of about 0.45 s each) ended as the test's client connected (answer at 17:42:18.78); 'startup entries removed' came at 17:42:20.597."
  implication: "A race of the test, not a second product defect. entry_present was true after the file had gone, so SMAppService answered Enabled then: once more the shared record."
- timestamp: 2026-12-23T18:50:29.915Z
  checked: "every caller of the item's status, for a stand-in file beside a status Enabled"
  found: "repair: removes the file. autostart_state: answers for the item, so a file the person turned off would read as on. enable_autostart (Normal chosen again): before = Enabled, so the registration does not count as new, the file goes and no check runs: start at login lost without a word. disable_autostart: unregister asks launchd to remove the job of the file, error 144; the entry is gone all the same."
  implication: "The label has to differ (cause) and the mark in the file has to count more than the status (D-079 (f) by itself)."
- timestamp: 2026-12-23T18:50:29.915Z
  checked: ".planning/debug/knowledge-base.md"
  found: "No entry about macOS login items, SMAppService or launchd."
  implication: "No known pattern."
- timestamp: 2026-12-23T19:03:51.591Z
  checked: "startup.rs LoginCheck, for startup turned off and on again in a service that a login start made"
  found: "registered() answered false for such a service, so a newly registered dead item was not checked there. The repair at the start registers nothing in such a service, so the guard only ever stopped the check of what the person asked for."
  implication: "A second way to lose start at login after a fallback, on the path 'turning it on again'. Fixed in 37423c13; the unit test that pinned the guard went with it (D-079 (j))."
- timestamp: 2026-12-23T19:03:51.591Z
  checked: "the fix without a Mac: unit tests on Windows and Linux; clippy of sucrose-platform and of apps/sucrose/tests/macos_app.rs for both Apple targets (the test through a throwaway crate in the container, because the sucrose package needs the Apple SDK for ring)"
  found: "All pass. The calls of SMAppService are unchanged and agree with the headers in objc2-service-management 0.3.2 (locked)."
  implication: "Types and lints only. Nothing of it ran on macOS."
- timestamp: 2026-12-23T19:09:08.000Z
  checked: "git diff a2b264a7..7a369230 (rust.yml, login_item.rs, macos_app.rs) and the image headers of runs 51370611473 and 51390517975 on macos-15-intel"
  found: "Same image (macos-15 20261215.0925.1), same provisioner. The way the app gets to /Applications changed from cp -R (the source stayed in RUNNER_TEMP) to mv; nothing else about the bundle's way there changed. The program changed too; the only change before the registration is one more read of the item's status, which the probe's program does as well. macos-latest starts the item with the same new program and mv."
  implication: "Proven: the image is not the difference, and mv alone does not break the item everywhere. Not proven either way: whether mv broke it on macos-15-intel or the two runners differed. One run per variant cannot tell."
- timestamp: 2026-12-23T19:09:08.000Z
  checked: "how the probe of macos-probe.yml and the new step of rust.yml bring their app to /Applications"
  found: "macos-probe.yml: cp -R, then signed in place; it started on all four images. The new step (9a6cf7fd) builds in place. Neither moves a finished bundle."
  implication: "The next run could not have told mv from the runner. The step gets two more ways: built and signed in RUNNER_TEMP, then moved (as Sucrose.app is) or copied."
- timestamp: 2026-12-23T19:09:08.000Z
  checked: "the log filter of the new step against launchd's line in log-macos-15-intel.txt:6643"
  found: "launchd's label stands in the bracket before the message; the message is 'Could not find and/or execute program specified by service: 128: The specified path is not a bundle: Contents/MacOS/sucrose'. The step asked for messages with the label, so the same line about the probe would not have been printed."
  implication: "The filter also has to ask for the program's path."
- timestamp: 2026-12-23T19:09:08.000Z
  checked: "time of swiftc for RoundBApp.swift in run 51208480858 (one sample per image)"
  found: "macos-15-intel 103 s, macos-26-intel 82 s, macos-latest 11 s, macos-15 5 s."
  implication: "Four builds take about 7 minutes on an Intel leg; the step's limit of 8 minutes would have cut off the last ways."
- timestamp: 2026-12-23T19:10:33.000Z
  checked: "the extended step without a Mac: YAML parsed, bash -n over its run block and over all 31 bash blocks of rust.yml, the sed on RoundBApp.swift, the assertion of 06-25-PLAN.md line 160, and the block run on Linux with stubs in place of swiftc, PlistBuddy, codesign, lsregister, open, launchctl, sfltool, log and stat"
  found: "All pass. The sed gives dev.sucrose.probe.path|open|moved|copied.plist; the dry run prints one line per way, moves with the same inode, copies with a new one, removes the source of the copy and leaves nothing in /Applications."
  implication: "The control flow is right. Nothing of it ran on macOS."
- timestamp: 2026-12-23T20:31:29.000Z
  checked: "CI run 51416069991 (develop-rust, commit 930feb00, push 1 of 2 of this session), read by the orchestrator from target/macos-ci/51416069991/log-<leg>.txt"
  found: "Every job green. On all three macOS legs and with both signatures 'login item case=started-by-launchd', last exit code 0, 'entry=bundled disabled_by_os=false status=Enabled', and the startup test passed. No line 'the next service looked at the file' exists. Probe: started=yes with status 1 for path, open, moved and copied on all three legs, the moved inodes match. Same image versions as in runs 51370611473 and 51390517975."
  implication: "Defect 1 was not seen: before this run 6 of 8 Intel attempts were dead (macos-26-intel 4 of 4, macos-15-intel 2 of 4), now 0 of 4. The label of the item is the one relevant change of the product, but this is one run and no proof that the label was the cause. Moving, copying and opening separate nothing here, and there was no dead item of Sucrose to compare with. Defect 2 is NOT proven on a Mac: no leg fell back, so the macOS half of its fix never ran."
- timestamp: 2026-12-23T20:31:29.000Z
  checked: "the background task records of the item: dumps of the dead items (run 51390517975) beside the first dumps of run 51416069991"
  found: "The dead items had generation 1 and 'notified' about 10 s after the registration, the started ones generation 0 and 'not notified'."
  implication: "A pointer, not a finding: the notification alone may explain the difference."
- timestamp: 2026-12-23T20:31:29.000Z
  checked: "the maintainer, after that run (2026-12-23)"
  found: "Defect 2: a test forces the fallback on every macOS leg, then one more push, the last of this session. Defect 1: stays OPEN and watched, 'no longer seen, cause not proven'; every CI run prints the case, and a real Intel Mac is tried (RM-35)."
  implication: "Nothing may call defect 1 fixed or resolved."
- timestamp: 2026-12-23T20:31:29.000Z
  checked: "main.rs, the arguments the program does not know"
  found: "It logs 'the command line is not understood, nothing was started' into the Service log and ends with code 64."
  implication: "An agent that passes such a word is an item launchd starts and that starts no Sucrose: the fallback can be forced with the real program and one changed word in the bundle, without anything in the product."
- timestamp: 2026-12-23T20:45:44.000Z
  checked: "Generation and disposition of the agent record, runs 51390517975 (dead items, both Intel legs) and 51416069991 (started items, three legs)"
  found: "Started items: generation 0 'not notified' at the first registration, 3 'notified' at the second, with one unregistration and one registration between them. Dead items: 1 'notified' at the first, 5 'notified' at the second."
  implication: "A control for the count behind defect 2: the notice counts as one change too, and the dead items have two changes more than an off and an on give, which fits the file turning the record on and startup off turning it off again. Corrects the entry of 18:48:33 where it took each step for a change of the registration; its conclusion stands. 'notified' does not mark a dead item: the started items of the second registration have it too."
- timestamp: 2026-12-23T20:45:44.000Z
  checked: "a_login_item_that_starts_nothing_gives_way_to_the_file, linted for both Apple targets through a throwaway crate, and its real source run on Linux against a model of launchd, SMAppService and the service (throwaway, not committed), 14 scenarios"
  found: "clippy found an error (enum_variant_names) that would have failed all three macOS legs before any test; fixed. The test passes with the fixed product, also when macOS refuses, cannot sign or cannot open the changed app (second way) and when macOS calls the item enabled beside the file. It fails when the next service removes the file (one label with the old repair), when the item starts after all, when both ways are refused, when no file takes the item's place, when the file has no mark, when startup off leaves the file, and when a second Sucrose runs. The app in /Applications has the same files and modes after every scenario; outside CI nothing is touched."
  implication: "The control flow and the assertions are right for the model. Nothing of it ran on macOS. Assumed: launchd runs the item of the re-signed copy like any other (the step from the ad hoc to the self-signed app replaces the bundle the same way and worked on all legs), and cp -RpX, rm, mv and codesign behave as in the steps before."
- timestamp: 2026-12-23T20:45:44.000Z
  checked: "rust.yml: YAML, bash -n over its 32 bash blocks, the order of the steps, the test name in --skip and --exact against the source, the probe step with stubs, and its condition against the artifacts of both runs"
  found: "All pass. The condition says dead for both Intel legs of run 51390517975 and for none of the other four legs; the log of the forced test does not trigger it."
  implication: "The probe costs nothing on a runner whose item started."
- timestamp: 2026-12-23T21:54:23.000Z
  checked: "CI run 51434798707 (develop-rust, commit 3591f3b6, push 2 of 2): the jobs, read with gh, and target/macos-ci/51434798707/log-<leg>.txt"
  found: "Conclusion failure. Every job succeeded but check (macos-15-intel, x86_64), whose only failed step is Test, with one failed test: upload_refuses_what_the_server_refuses (sucrose-http, posts.rs:1662, connection reset instead of 422; not investigated, an open item in deferred-items.md). The steps after it ran."
  implication: "The failure says nothing about start at login. The three macOS legs answered both questions of this session."
- timestamp: 2026-12-23T21:54:23.000Z
  checked: "the forced test on the three legs: log-macos-latest.txt:7275-7638, log-macos-15-intel.txt:7543-7906, log-macos-26-intel.txt:7205-7530"
  found: "Passed on all three. forced fallback way=UnknownArgument case=fell-back-to-file; entry=file marked=true after the fallback and after startup off and on again; the service of the file's start: status=Some(NotRegistered) named=This stands_in=true from_login=true repair=Nothing; the one a person opened: the same with from_login=false; status of the item beside the file NotRegistered three times; SMAppServiceErrorDomain lines=0; the app put back, signature valid. The item's last exit code there is 64, so launchd ran it. Its record stays disabled with the same generation (8 on macos-15-intel, 6 on the others) while the file has a record of its own, 8.dev.sucrose.Sucrose, type legacy agent."
  implication: "Defect 2 is proven fixed on a Mac: with a label of its own the item no longer reads as enabled because of the file (88604c53), and the item turned on again in the service of the file's start was checked and replaced (37423c13). NOT proven by it: the rule that a marked file stays whatever macOS says (2d26f3eb). macOS never said enabled beside the file, so that case did not occur; host tests cover it. The file's start was launchctl bootstrap, not a real login."
- timestamp: 2026-12-23T21:54:23.000Z
  checked: "the ordinary startup test on macos-15-intel, ad hoc: log-macos-15-intel.txt:6413-6875"
  found: "Dead item with the new label: last exit code 78 EX_CONFIG, launchd 128 'The specified path is not a bundle: Contents/MacOS/sucrose' (:6562), backgroundtaskmanagementd 'fullPath is nil, container=(null)' (:6555, :6566, :6569). case=fell-back-to-file; the service of the file's start and an ordinary one left the file (NotRegistered, repair=Nothing). Startup on again in between fell back again (:6858); launchd's line of that second registration was not printed. The test passed."
  implication: "Defect 1 is seen again and the label is not its cure. The fallback also carries start at login beside a really dead item."
- timestamp: 2026-12-23T21:54:23.000Z
  checked: "every other registration of that runner, and the ordinary startup test on the other legs"
  found: "macos-15-intel: self-signed app registered at 21:11:58.985, 2 min 43 s after the dead one, started by launchd (:7080); the forced test's ad hoc copy registered at 21:12:22, run by launchd (:7701). macos-26-intel and macos-latest: started-by-launchd with both signatures. First registrations of the startup test on the Intel images, counted from launchctl's exit code and the case line: 51370611473 2 of 4 dead, 51390517975 4 of 4, 51416069991 0 of 4, 51434798707 1 of 4, together 7 of 16; macos-latest 0 of 8. No earlier run reached that test on an Intel image."
  implication: "It does not vary from one registration to the next: both registrations of one copy of the app fell back, and the copies put in its place were started. That fits something kept for that copy of the bundle, which is a pointer and not a finding (two registrations of one copy, one runner)."
- timestamp: 2026-12-23T21:54:23.000Z
  checked: "the probe's app on that runner: log-macos-15-intel.txt:7992, :8034, :8077, :8121, with the times"
  found: "started=yes for path, open, moved and copied, first registered at 21:14:01.9, 4 min 46 s after the dead registration and after launchd had started the items of two other copies of Sucrose."
  implication: "It separates nothing beside a dead item, and it cannot at that place: by then Sucrose's items start too. The step is removed from rust.yml (0fbc8fd2); macos-probe.yml keeps its own use of RoundBApp.swift."

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: |
  Defect 2: the login item inside the app and Sucrose's LaunchAgent file had one label. macOS keeps one background task record per label, so the file turned
  the record of the unregistered item on again and SMAppService answered Enabled; login_mac::plan_repair removed the file on that answer before it looked at the
  stand-in mark. In a service that a login start made, an item turned on again was in addition never checked (startup::LoginCheck).
  Confirmed on a Mac in run 51434798707: with labels of their own SMAppService says not registered beside the file.
  Defect 1 (OPEN and watched, NOT resolved by this session: narrowed, seen again in run 51434798707, cause not known): backgroundtaskmanagementd has no container
  for the item's record, launchd gets a relative program path and refuses it. Why is not known. By itself neither the label, the move to /Applications (mv), the
  signature, the runner, Sucrose's layout or property list, nor a second copy decides it; reported by other vendors for notarized apps. The fallback of D-079 (e)
  carries start at login beside it. Tracked in .planning/phases/06-m5-macos/deferred-items.md and RM-35.
fix: |
  2d26f3eb the marked file is the entry whatever macOS says about the item (repair, state, turning on again)
  37423c13 a login item turned on again is checked also in a service that a login start made
  88604c53 the item has a label of its own, dev.sucrose.Sucrose.login (D-079 addenda (h) to (k))
  ca32b380 the app test proves that the file outlives its own start, startup off and on again, and an ordinary start; prints records and log on every leg
  9a6cf7fd the probe's app is registered beside Sucrose.app on the macOS legs (prints only)
  1c11f3e0 the same app also moved and copied to /Applications, a log filter that finds launchd's line, 20 minutes for the step (prints only)
  da7ca237 a_login_item_that_starts_nothing_gives_way_to_the_file forces the fallback on a Mac from outside the product
  8c5cde30 that test in a step of its own on the macOS legs, the probe's app only beside a dead item
  0fbc8fd2 the probe's app is out of rust.yml again: it answered beside a dead item and separates nothing there
verification:
  target_test: { result: pass, note: "a_stand_in_file_stays_whatever_macos_says_about_the_item and the_item_inside_the_app_and_the_file_have_labels_of_their_own failed before the fix (RemoveFile; equal names)" }
  mutation_check: { result: pass, note: "by hand, no mutation tool: the mark ignored in entry_of, in starts_at_registration and in plan_repair, each killed by its own test" }
  no_op_deletion: { result: flagged, deletion_justified_by_rca: true, note: "the guard started_by_login and its test a_service_a_login_start_made_checks_nothing were removed: the guard stopped the one check that is needed" }
  adjacent_tests: { result: pass, suites_run: ["sucrose", "sucrose-platform", "xtask (Windows, all targets)", "login_mac and autostart on Linux", "clippy: workspace on Windows and Linux, sucrose-platform and macos_app.rs for both Apple targets"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "host tests only" }
  guardrail_verdict: accepted
  on_macos: "run 51434798707: defect 2 proven on macos-latest, macos-15-intel and macos-26-intel by the forced test, and beside a really dead item on macos-15-intel. The mark rule of 2d26f3eb by itself: host tests only. A real login: not run (RM-35, RM-36). Run 51416069991: no leg fell back"
  not_covered: "defect 1 (open); a Mac that calls the item enabled beside the file; the second way of the forced test (NoPermission), which never ran because the first one worked"
oracle_type: "specified (D-079 (f), D-50)"
files_changed:
  - crates/sucrose-platform/src/login_mac.rs
  - crates/sucrose-platform/src/os_macos/login_item.rs
  - crates/sucrose-platform/src/autostart.rs
  - apps/sucrose/src/startup.rs
  - apps/sucrose/src/service.rs
  - xtask/src/app_bundle.rs
  - xtask/data/macos-probe/RoundBApp.swift
  - apps/sucrose/tests/macos_app.rs
  - apps/sucrose/tests/common/macos.rs
  - .github/workflows/rust.yml
  - docs/DECISIONS.md
  - docs/ARCHITECTURE.md
  - docs/FEATURES.md
  - .planning/phases/06-m5-macos/06-REAL-MAC.md
  - .planning/phases/06-m5-macos/deferred-items.md
prevention: "Why not caught: the unit test of plan_repair fed it a state its author expected (an enabled item means a working item) and pinned RemoveFile for it; the state the fallback itself makes, a marked file beside an item macOS still calls enabled, had no test, and nothing had run the fallback on a Mac before 06-25 (the app test did, on the first run that had the fallback). Guard: the_item_inside_the_app_and_the_file_have_labels_of_their_own (autostart.rs), a_stand_in_file_stays_whatever_macos_says_about_the_item (login_mac.rs), and on every CI run a_login_item_that_starts_nothing_gives_way_to_the_file on three macOS images. KB pattern: two launchd entries of one app never share a label."

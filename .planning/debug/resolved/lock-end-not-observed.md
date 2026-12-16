---
status: resolved
trigger: "lock-end-not-observed: In the 05-114 early Windows Sandbox run 2 (2026-12-16), the production lock screen DLL did not log the end of the lock session at the unlock for the GIF lock (E3) and the video-with-sound lock (E4), and Status.json kept end=null on all three live locks (E2 too, although E2 logged the images-went-away line). The maintainer chose \"Düzelt\" (fix before 05-115) at the 05-114 Task 4 decision."
created: 2026-12-16T21:34:07.124Z
updated: 2026-12-16T22:20:33.916Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: Bohrbug in the code, with a timing-dependent trigger (LogonUI's deterministic teardown; whether a tick sees it depends on the medium's frame interval)
known_pattern_candidate: none (knowledge-base.md has no lock-screen / LogonUI entry)
hypothesis: "confirmed H1 + H2 (see Resolution.root_cause); fix confirmed by the maintainer's Sandbox run 3"
test: "driver/session fake tests for the three observed orders, manual mutants, revert-and-reconfirm, 20x loop of the crate's test binaries, then cargo xtask ci"
expecting: "all green; every mutant at a fix site killed; the old behaviour fails the three order tests"
next_action: "none: resolved (run 3 clean on E2, E3, E4); Round F continues with 05-115"

reasoning_checkpoint:
  hypothesis: "The end of a live lock is not logged because the DLL can see the unlock only on a UI-thread tick that makes a XAML call (a frame write when a new frame was posted, or the once-a-second scan); LogonUI tears its XAML down and ends the process within a fraction of a second, so at 50 ms (GIF) and 66 ms (15 fps video) frame intervals no such tick fell in between (E3, E4), while at 33 ms one did (E2, also S1 at 30 ticks/s). Status.json keeps end=null even with an end line because Session::end_kind() is None in Phase::Lost (E2)."
  confirming_evidence:
    - "E2's last two lines (same ms): the scan found no XAML content (root() Ok(None), no error), then the frame write into Sucrose's own bitmap failed with 0x80004003; LogonUI's last sample is 0.2 s before that line and it is gone at the next 0.5 s sample"
    - "frame intervals measured from the media: h264.mp4 33 ms (E2 caught), anim.gif 50 ms and tone.avi 66.7 ms (E3, E4 missed); no 'no XAML content yet' line in E3/E4, so no scan ran in the gap either"
    - "code: frame_step makes no XAML call when no new frame is pending (show_cached is a no-op after the first frame); end_kind() is Some only for Ended/Stopped"
    - "revert-and-reconfirm on the fakes: with the old end_kind and without the probe, the E2, E3/E4 and window-destroyed order tests fail; with the fix they pass"
  falsification_test: "If LogonUI pumps no message at all between its XAML teardown and its exit AND neither destroys nor hides its window first, no in-process code without DllMain can see the unlock: the Sandbox re-check would then still show 'end not observed' (and, new, no 'the LogonUI window was hidden' line). If E3/E4 instead hid the window first and ended within 2 s, the re-check shows the hidden line before the end line."
  fix_rationale: "The fix removes the dependence on the frame interval and on timers: (1) a liveness probe (root present? if not, rewrite the shown frame and read the HRESULT, as E2's write did) runs at most every 5 ms on every tick and on every other message the UI thread takes, and the worker posts a tick every 10 ms while none is pending, so any pumping between the teardown and the exit sees it; (2) a WH_CALLWNDPROC hook on the same thread sees LogonUI send its window WM_DESTROY (quiet end 'window gone' at once, no XAML call) or the hide (probe at once), synchronously inside LogonUI's own calls; (3) the status records the quiet end as soon as the images-went-away line is written. No timer number, no guard rule and no pinned line changes; the probe can only report 'gone', never trip the fail-safe."
  blind_spots: "Not runnable here: the real LogonUI order (pumping or not after the XAML goes, DestroyWindow or not, hide or not) and whether the bitmap rewrite after the teardown always answers a gone HRESULT (E2 and S1 did: 0x80004003). An unlock before the decoder's first frame with no cached frame has nothing to rewrite and is still seen only through the window hook or a frame. Linux/macOS clippy not run locally (the changed code there is the platform-neutral driver/session)."
  candidate_causes:
    - "code: end observation tied to frame ticks and 2 s / 30 s / 5 s waits (confirmed)"
    - "code: Status.json end derived only from finished phases (confirmed)"
    - "environment: LogonUI's teardown order/timing on 26100 in the Sandbox (the trigger; not changeable, worked around)"
    - "data: the media's frame intervals (decide whether the old code got lucky; not a defect)"
  and_gate: "no for the missing end lines (H1 alone explains E3/E4; the medium's frame rate only decides the luck); the Status.json symptom is an independent second defect (H2), so root_cause holds both"

## Symptoms

expected: At every unlock of a live lock (Video or GIF) the DLL writes one end line to Logs\LockScreen.log, either `hook: the lock session ended (<reason>)` (quiet end) or `hook: the lock screen images went away (0x...)`, with no line of the error vocabulary (05-109 session::ERROR_VOCABULARY; `hook: error `, `hook: restored `, `hook: could not restore `, `hook: session stopped (`, `hook: panic`), and Status.json records the end (end kind) of the session. 05-CONTEXT D-01 Round F Planner confirmation 12 ("Daha sıkı kontrol"): a lock whose log has no end line FAILs the clean-unlock check, in 05-114 (C-a) and in the final 05-122 (K1).
actual: Run 2 of 05-114 in Windows Sandbox (Windows 10.0.26100.9974, 2026-12-16 21:13-21:16Z, release DLL sha256 5308b265e8535ef40ad66c98f4827b6ad3a9af6c9eccb46bd34c4765aaebfde3 built at e8170ff2/33511f6e): E2 (H.264 video, Cover, muted, hardware decoder, first frame after 937 ms) logged `21:14:06.890 hook: the lock screen images went away (0x80004003)` at the unlock, but its Status.json has end=null. E3 (GIF, Fit, decoder gif) logged `first tick on the UI thread; bitmap 960x518`, `swapped LockLogonImage`, `swapped SwapLockLogonImage`, `first frame shown` (21:14:26.884-.886) and nothing after it. E4 (tone video, sound on, hardware decoder, first frame after 2783 ms) logged `audio: started`, `decoder: hardware, first frame after 2783 ms`, `cached the first frame`, `first frame shown` (21:15:02.548-.554) and nothing after it. Status.json: elements=found, decoder as above, end=null on E2, E3 and E4. The maintainer saw the video, the GIF and the sound video play and every unlock work. No error-vocabulary line, no Application Error 1000/1001/1002 and no WER report (C-e PASS). LogonUI.exe per lock (sampler, pid / sampled span): E2 6284 00:13:39-00:14:06 (+03), E3 7396 00:14:26-00:14:42, E4 3648 00:14:59-00:15:22.
errors: none in the log; the orchestrator's check C-a FAILed E3 and E4 with "end not observed" (error grep exit 1, end grep exit 1).
timeline: first run of the production DLL (05-109..05-111 code). The Round A spike in S1 logged an E_POINTER error at the unlock instead (D-068).
reproduction: The early trial `target/sandbox/round-f-early` (generator `cargo xtask sandbox --trial round-f-early`, 05-113/05-114) in Windows Sandbox: 2-video.cmd, 3-gif.cmd, 4-sound.cmd each apply, lock after 5 s, the maintainer unlocks after about 10 s with the password. Records (read-only evidence, keep them): target/sandbox/round-f-early/out/<n>/ (LockScreen.log copy, Status.json, log-before.txt, locked-at.txt, logonui-start-seconds.txt), the per-lock slices target/round-f-proofs/lock-114-E2.log, lock-114-E3.log, lock-114-E4.log, out/sampler.csv; the check script target/round-f-proofs/check-114.sh and its tests test-check-114.sh; the SUMMARY .planning/phases/05-m4-product-features/05-114-SUMMARY.md.

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: "LogonUI crashed at the unlock, so nothing could be written"
  evidence: "C-e PASS: no Application Error 1000/1001/1002 and no WER folder naming LogonUI or sucrose_lockscreen; the maintainer saw every unlock work"
  timestamp: 2026-12-16T21:50:05.959Z
- hypothesis: "the end line was written but dropped by the log's 1 MiB stop or a failed trust check"
  evidence: "the whole log is 1233 bytes after E4; E2's end line and every earlier line of E3/E4 were written through the same FileRecords path"
  timestamp: 2026-12-16T21:50:05.959Z
- hypothesis: "E3/E4 saw the window hidden first (Phase::Suspended, silent SkipXaml) and LogonUI ended before the 2 s hidden timer ran out"
  evidence: "weakened, not proven false: in E2 the tick after the XAML teardown observed the window still visible (observe returned Continue, the scan ran and logged 'no XAML content yet'), so in LogonUI's (deterministic) unlock sequence the XAML goes before any hide; a hide-first order would also have kept E2 silent. Kept as a residual risk: the fix also probes at a hide (WH_CALLWNDPROC) and does not rely on it"
  timestamp: 2026-12-16T21:50:05.959Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-12-16T21:50:05.959Z
  checked: "target/sandbox/round-f-early/out/2..4 (LockScreen.log, Status.json, done.txt, logonui-end-seconds.txt) and out/sampler.csv (500 ms samples)"
  found: "E2: the last line is 21:14:06.890 'hook: no XAML content yet; looking again every second' then 'hook: the lock screen images went away (0x80004003)' in the same ms; LogonUI pid 6284's last sample is 00:14:06.69 (+03) and it is gone at the next one, so it ended within about 0.3 s of the XAML going. E3 pid 7396 last sample 00:14:42.37 (CPU jump 0.828->0.969 s, the teardown), E4 pid 3648 last sample 00:15:22.35. No 'worker finished', no 'the UI thread did not see the window go' and no 'window gone' line in any lock: the worker was killed with the process"
  implication: "LogonUI ends a fraction of a second after its XAML goes; any end that waits for a timer (2 s, 30 s, 5 s) or for the UI thread to see IsWindow false is never reached"
- timestamp: 2026-12-16T21:50:05.959Z
  checked: "E2's line order against driver.rs tick_inner/try_scan/frame_step and hook.rs XamlStage::root"
  found: "the tick at .890 saw the window visible (observe Continue), its scan found Window::Current() or its Content null (root() Ok(None) -> 'no XAML content yet', found 0, Continue), then frame_step wrote the new frame into Sucrose's own WriteableBitmap and that write failed with E_POINTER -> ImagesAway. root() reports the gone XAML as None, not as an error; only the frame write produced the gone HRESULT"
  implication: "after LogonUI's XAML teardown the window is still there and visible, and only a XAML call made by a tick reveals the teardown"
- timestamp: 2026-12-16T21:50:05.959Z
  checked: "driver.rs frame_step / show_cached / wants_scan and hook.rs post(): which ticks make a XAML call"
  found: "a tick makes a XAML call only when it scans (once a second, SCAN_INTERVAL_MS) or writes a frame (the frame thread posts Post::Frame only when a new frame is ready; housekeeping is once a second). A tick between frames with no scan due calls nothing on XAML (show_cached is a no-op after the first frame), so it cannot see the teardown"
  implication: "the chance of seeing the unlock is the chance that a new frame (or the 1 s scan) falls into LogonUI's short teardown window"
- timestamp: 2026-12-16T21:50:05.959Z
  checked: "frame intervals of the three media (target/lockscreen-media; AVI avih header and GIF graphic control extensions read with a scratch script)"
  found: "h264.mp4 (E2) 30 fps = 33 ms; anim.gif (E3) 24 frames of 5 cs = 50 ms; tone.avi (E4) 15 fps = 66.7 ms (480x270, 75 frames). The S1 spike posted 30 ticks a second and wrote a frame on each: it also caught the teardown (E_POINTER)"
  implication: "the two 30 Hz runs (S1, E2) caught the teardown, the 20 Hz and 15 Hz runs (E3, E4) did not: LogonUI pumps our posted messages for only some tens of ms between its XAML teardown and its exit. Supports H1"
- timestamp: 2026-12-16T21:50:05.959Z
  checked: "session.rs end_kind() and driver.rs flush()"
  found: "end_kind() returns Some only for Phase::Ended (Quiet) and Phase::Stopped (FailSafe); ImagesAway moves the session to Phase::Lost, which is not finished, so flush() writes end: null; the end of Lost needs the window gone or 30 s"
  implication: "H2 confirmed by reading: E2's Status.json end=null with an IMAGES_AWAY line in its log is the expected output of the current code"
- timestamp: 2026-12-16T21:50:05.959Z
  checked: "hook.rs worker loop, HwndProbe and the hook types; the Windhawk mod 1.1.0 source (public) and a public write-up of credential provider call order"
  found: "the worker polls IsWindow every 20 ms (Sleep(20) is about 31 ms at the default timer resolution) and only posts a tick when the window is gone; the only hook is WH_GETMESSAGE, which acts on Sucrose's own message and input messages only. The Windhawk mod does not detect the unlock either (it relies on Wh_ModUninit / process detach, which D-17 forbids here). Provider::UnAdvise is called when LogonUI drops a provider, also on timeouts (not only after a sign-in), so it is not a safe end signal"
  implication: "synchronous signals available without DllMain: WM_DESTROY / hide of the LogonUI window through a WH_CALLWNDPROC hook on the UI thread (sent inside LogonUI's own DestroyWindow/ShowWindow), and any message the UI thread retrieves (the WH_GETMESSAGE hook already sees them all)"

- timestamp: 2026-12-16T22:10:52.652Z
  checked: "new driver/session/hook tests (cargo test -p sucrose-lockscreen) and manual mutants at every fix site (Stryker does not cover Rust)"
  found: "74 lib tests pass (11 new). Revert-and-reconfirm (M0: old end_kind, no probe in ticks, probe and window_gone as no-ops): 9 tests fail, among them the three order tests (E2, E3/E4, the window destroyed); reapplied: all pass. Mutants killed: M1 old end_kind (6 tests), M2 no probe in tick (e3_e4), M3 no confirming rewrite (5), M4 window_gone no-op (1), M5 WM_DESTROY not read (hook test), M6 no probe at the hide (1), M7 hide after images away drops the status end (2), M8 no rate limit (1), M9 probe outside Showing (2), M10 probe feeds any error to the session (1)"
  implication: "each fix site is pinned by a test that fails without it; the old behaviour fails the observed orders"
- timestamp: 2026-12-16T22:10:52.652Z
  checked: "loop of the crate's three test binaries 20 times (lib, dll_load, decode); cargo xtask ci (CARGO_BUILD_JOBS=4)"
  found: "loop: 60 runs, 0 failures (target/vlog/lock-end-loop.log). xtask ci run 1 stopped at sucrose-platform's memory_detail_counts_live_heap_blocks (a known load-sensitive test of note 4; it passed alone right after); run 2 exit 0, 4387 passed, 0 failed over 100 test binaries (4376 before + 11 new)"
  implication: "no regression in the workspace"
- timestamp: 2026-12-16T22:10:52.652Z
  checked: "Sandbox re-check preparation: run 2's out moved to target/round-f-proofs/run2-out; cargo build --release -p sucrose-elevate -p sucrose-lockscreen -p xtask at e871d00b; rm -rf target/sandbox/round-f-early; cargo xtask sandbox --trial round-f-early --app target/release --media target/lockscreen-media; payload SHA256SUMS.txt checked with sha256sum -c; target/release/xtask.exe check-imports --no-vc-runtime on the three payload binaries; bash target/round-f-proofs/test-check-114.sh"
  found: "05-114 Task 1's automated check passes (wsb, payload, six steps, empty out); all six payload hashes OK; check-imports ok for sucrose-elevate.exe, sucrose_lockscreen.dll and xtask.exe; test-check-114.sh ALL OK. New sucrose_lockscreen.dll sha256 74987ba3cf3ce6f92d86a73cbd1f6ce24be795deb7facc1dd7658bbb0933517c; sucrose-elevate.exe 563150d2... and xtask.exe 8a511a3f... are the bytes of run 2 (unchanged). Build record target/round-f-proofs/U1-build-debug.txt"
  implication: "the trial is ready to open; nothing was opened or started"

- timestamp: 2026-12-16T22:20:33.916Z
  checked: "run 3 of the early trial in Windows Sandbox (the maintainer, 2026-12-16 22:12-22:18Z) with the DLL 74987ba3..., check-114.sh on target/sandbox/round-f-early/out, the E2..E4 log slices and Status.json, sampler-114.py"
  found: "E1..E6 all 'tamam'; E2, E3, E4 each 'played smoothly until the unlock and the unlock worked'. C-a PASS on all three live locks (error grep exit 1, end grep exit 0); C-b end=quiet on all three; C-c, C-d, C-e PASS. In every lock the unlock wrote, within 2 ms: 'hook: the lock screen images went away (0x80004003)', 'hook: the LogonUI window was hidden', 'hook: the lock session ended (window gone)' (E2 also 'hook: no XAML content yet; looking again every second' first: its tick was a scan tick; E3 and E4 have no such line, so the probe saw it). No error-vocabulary line. E4 also has 'hook: re-attached LockLogonImage (LogonUI had set another source)' at 1 s (05-109's Reattached, not an error, unrelated)"
  implication: "the fix works in the real environment. LogonUI's order is now known: XAML content goes, then the window is hidden, then destroyed, all within about 2 ms; the hide comes after the XAML (the hide-first hypothesis is false) and the window's WM_DESTROY is sent, so both new mechanisms (the probe and the WH_CALLWNDPROC hook) see every unlock"

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: "(1) The DLL observes the unlock only on an XAML UI-thread tick that makes a XAML call (a frame write when the frame thread posted a new frame, or the once-a-second scan) and through timers (2 s hidden, 30 s lost, the worker's 5 s window-gone wait); LogonUI takes its XAML down and ends its process within a fraction of a second of the unlock, so the end was seen only when a frame happened to fall in that gap (33 ms H.264: E2, S1) and missed at 50 ms (GIF, E3) and 66 ms (15 fps tone.avi, E4); nothing watched LogonUI's own teardown synchronously. (2) Status.json's end comes from Session::end_kind(), which was None while the images were gone (Phase::Lost), so E2 kept end=null although its log has the images-went-away line."
fix: "session.rs: end_kind() is Quiet in Phase::Lost (and while suspended from it), withdrawn when the images are found again. driver.rs: Driver::probe (at most every PROBE_INTERVAL_MS = 5 ms, from every tick and from every other message the UI thread takes; while Showing it checks the XAML root and, when it is gone, rewrites the frame on the images; a gone HRESULT is the images going away, any other answer is left to the scan), Driver::window_gone (quiet end 'window gone' at once, no XAML call), Driver::window_hidden (probe, WINDOW_HIDDEN_LINE 'hook: the LogonUI window was hidden', then suspended); the cached first frame stays in the buffer for the probe. hook.rs: the WH_GETMESSAGE hook probes on every other message, a WH_CALLWNDPROC hook on the same thread reads WM_DESTROY and WM_WINDOWPOSCHANGED+SWP_HIDEWINDOW of the LogonUI window, the worker posts a tick every TICK_INTERVAL (10 ms) while none is pending (Post::Frame renamed Post::Tick) and unhooks both hooks."
verification:
  target_test: { result: pass, tests: "driver::tests::{e2_a_frame_write_that_finds_the_xaml_gone_leaves_the_end_in_the_log_and_the_status, e3_e4_a_tick_without_a_new_frame_sees_the_xaml_go_and_leaves_the_end, a_message_logonui_takes_between_two_ticks_is_enough_to_see_the_xaml_go, the_window_destroyed_inside_logonui_ends_the_lock_quietly_with_no_tick_and_no_xaml_call, a_hide_after_the_xaml_went_leaves_the_end_and_a_hide_while_playing_only_notes_it, content_missing_for_a_moment_while_the_xaml_lives_costs_one_rewrite_and_ends_nothing, the_probe_runs_only_while_the_frames_show_at_most_every_interval_and_never_trips_the_fail_safe, before_the_decoders_first_frame_the_cached_frame_confirms_that_the_xaml_went, the_hidden_line_is_neither_an_end_line_nor_an_error_line}, session::tests::the_images_going_away_is_the_end_in_the_status_at_once_and_found_again_withdraws_it, hook::tests::the_window_hook_reads_only_the_destruction_and_the_hide_of_the_window" }
  mutation_check: { result: pass, reason_if_skipped: "Stryker does not cover Rust; replaced by 10 manual mutants at the fix sites", mutant_killed: "M1..M10 all killed" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a, note: "additions only; Post::Frame renamed Post::Tick; the worker's 20 ms sleep became the 10 ms TICK_INTERVAL" }
  adjacent_tests: { result: pass, suites_run: ["cargo test -p sucrose-lockscreen (20x loop of its three binaries)", "cargo xtask ci: fmt, clippy -D warnings, cargo test --workspace (4387 passed, 0 failed)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  real_environment: { result: pass, run: "05-114 early trial, run 3, Windows Sandbox 10.0.26100.9974, 2026-12-16 22:12-22:18Z, DLL sha256 74987ba3cf3ce6f92d86a73cbd1f6ce24be795deb7facc1dd7658bbb0933517c (HEAD e871d00b)", lines: ["C-a E2 PASS clean unlock (error grep exit 1, end grep exit 0, B=0, slice 653 bytes)", "C-a E3 PASS clean unlock (error grep exit 1, end grep exit 0, B=653, slice 445 bytes)", "C-a E4 PASS clean unlock (error grep exit 1, end grep exit 0, B=1098, slice 668 bytes)", "C-b E2 PASS elements=found decoder=hardware end=quiet build=26100.9974", "C-b E3 PASS elements=found decoder=gif end=quiet build=26100.9974", "C-b E4 PASS elements=found decoder=hardware end=quiet build=26100.9974", "C-c E2 PASS, C-c E4 PASS, C-d E5 PASS, C-e E6 PASS, S-1 E1 PASS"], replies: "E1..E6 tamam; E2..E4 played smoothly until the unlock" }
  guardrail_verdict: accepted
prevention:
  five_whys:
    - "code: why no end line? the end was decided on ticks that made a XAML call and on 2 s / 30 s / 5 s waits -> why? the design assumed LogonUI keeps pumping after the unlock (the S1 spike, 30 ticks a second, happened to catch it) -> why not questioned? the S1 record showed only one 30 Hz run, and the slower media of 05-114 were the first to differ"
    - "code: why end=null with an end line? Status.json derived the end only from finished phases, while the images-went-away state deliberately stays open for a re-found element"
    - "environment: LogonUI on 26100 takes its XAML down, hides and destroys its window within about 2 ms and then ends; no in-process timer can outlive that"
  why_not_caught: "no gate could run LogonUI before 05-114; the driver fakes modelled the unlock as 'every call fails from now on' with ticks every 33 ms and a window that later goes, so a frame always landed after the teardown, and no test asked for the status end at the moment of the images-went-away line"
  recurrence_guard: "driver::tests::{e2_a_frame_write_that_finds_the_xaml_gone_leaves_the_end_in_the_log_and_the_status, e3_e4_a_tick_without_a_new_frame_sees_the_xaml_go_and_leaves_the_end, a_message_logonui_takes_between_two_ticks_is_enough_to_see_the_xaml_go, the_window_destroyed_inside_logonui_ends_the_lock_quietly_with_no_tick_and_no_xaml_call} and session::tests::the_images_going_away_is_the_end_in_the_status_at_once_and_found_again_withdraws_it (the helper the_unlock_is_recorded asserts the end line, no error line and the status end with nothing running after the signal); the 05-122 K1 clean-unlock check; KB pattern below"
files_changed: [crates/sucrose-lockscreen/src/session.rs, crates/sucrose-lockscreen/src/driver.rs, crates/sucrose-lockscreen/src/hook.rs]
commits: [9e637951 "fix(debug): Status.json records the end when the lock screen images go away", e871d00b "fix(debug): the lock screen DLL sees the unlock before LogonUI ends"]
names_later_plans_rely_on: "new public: driver::PROBE_INTERVAL_MS (5), driver::WINDOW_HIDDEN_LINE ('hook: the LogonUI window was hidden'), Driver::{probe, window_gone, window_hidden}; Session::end_kind() is Some(Quiet) in Phase::Lost and while suspended from it. Private in hook.rs: TICK_INTERVAL (10 ms), WindowEvent, window_event, window_proc_hook, WINDOW_DESTROYED; Post::Frame renamed Post::Tick. New log lines: 'hook: the LogonUI window was hidden', 'hook: the window message hook was refused: <error>'. Unchanged: QUIET_END, IMAGES_AWAY, ERROR_VOCABULARY, EndReason, HIDDEN_END_MS, LOST_END_MS, the guard rules"

---
status: investigating
trigger: "lock-end-not-observed: In the 05-114 early Windows Sandbox run 2 (2026-12-16), the production lock screen DLL did not log the end of the lock session at the unlock for the GIF lock (E3) and the video-with-sound lock (E4), and Status.json kept end=null on all three live locks (E2 too, although E2 logged the images-went-away line). The maintainer chose \"Düzelt\" (fix before 05-115) at the 05-114 Task 4 decision."
created: 2026-12-16T21:34:07.124Z
updated: 2026-12-16T21:34:07.124Z
---

## Current Focus

hypothesis: not yet formed
test: none yet
expecting: n/a
next_action: "gather initial evidence"

## Symptoms

expected: At every unlock of a live lock (Video or GIF) the DLL writes one end line to Logs\LockScreen.log, either `hook: the lock session ended (<reason>)` (quiet end) or `hook: the lock screen images went away (0x...)`, with no line of the error vocabulary (05-109 session::ERROR_VOCABULARY; `hook: error `, `hook: restored `, `hook: could not restore `, `hook: session stopped (`, `hook: panic`), and Status.json records the end (end kind) of the session. 05-CONTEXT D-01 Round F Planner confirmation 12 ("Daha sıkı kontrol"): a lock whose log has no end line FAILs the clean-unlock check, in 05-114 (C-a) and in the final 05-122 (K1).
actual: Run 2 of 05-114 in Windows Sandbox (Windows 10.0.26100.9974, 2026-12-16 21:13-21:16Z, release DLL sha256 5308b265e8535ef40ad66c98f4827b6ad3a9af6c9eccb46bd34c4765aaebfde3 built at e8170ff2/33511f6e): E2 (H.264 video, Cover, muted, hardware decoder, first frame after 937 ms) logged `21:14:06.890 hook: the lock screen images went away (0x80004003)` at the unlock, but its Status.json has end=null. E3 (GIF, Fit, decoder gif) logged `first tick on the UI thread; bitmap 960x518`, `swapped LockLogonImage`, `swapped SwapLockLogonImage`, `first frame shown` (21:14:26.884-.886) and nothing after it. E4 (tone video, sound on, hardware decoder, first frame after 2783 ms) logged `audio: started`, `decoder: hardware, first frame after 2783 ms`, `cached the first frame`, `first frame shown` (21:15:02.548-.554) and nothing after it. Status.json: elements=found, decoder as above, end=null on E2, E3 and E4. The maintainer saw the video, the GIF and the sound video play and every unlock work. No error-vocabulary line, no Application Error 1000/1001/1002 and no WER report (C-e PASS). LogonUI.exe per lock (sampler, pid / sampled span): E2 6284 00:13:39-00:14:06 (+03), E3 7396 00:14:26-00:14:42, E4 3648 00:14:59-00:15:22.
errors: none in the log; the orchestrator's check C-a FAILed E3 and E4 with "end not observed" (error grep exit 1, end grep exit 1).
timeline: first run of the production DLL (05-109..05-111 code). The Round A spike in S1 logged an E_POINTER error at the unlock instead (D-068).
reproduction: The early trial `target/sandbox/round-f-early` (generator `cargo xtask sandbox --trial round-f-early`, 05-113/05-114) in Windows Sandbox: 2-video.cmd, 3-gif.cmd, 4-sound.cmd each apply, lock after 5 s, the maintainer unlocks after about 10 s with the password. Records (read-only evidence, keep them): target/sandbox/round-f-early/out/<n>/ (LockScreen.log copy, Status.json, log-before.txt, locked-at.txt, logonui-start-seconds.txt), the per-lock slices target/round-f-proofs/lock-114-E2.log, lock-114-E3.log, lock-114-E4.log, out/sampler.csv; the check script target/round-f-proofs/check-114.sh and its tests test-check-114.sh; the SUMMARY .planning/phases/05-m4-product-features/05-114-SUMMARY.md.

## Eliminated

## Evidence

## Resolution

root_cause:
fix:
verification:
files_changed: []

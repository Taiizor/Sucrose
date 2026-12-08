---
status: resolved
trigger: "M4 bellek payı: Mağaza işçisi durduktan sonra servis belleği 21,7'den 32,5 MB'a çıkıyor: +10,8 MB, sınır 10 MB (0,8 MB fazla). (Round B checkpoint 05-33, measurement M4)"
created: 2026-12-07T23:34:47.316Z
updated: 2026-12-08T04:07:48.000Z
goal: find_and_fix
---

## Current Focus

hypothesis: CONFIRMED and fixed with option A (maintainer's choice): the segment heap for sucrose.exe through the manifest (D-058), commit 782edd6c; the maintainer kept D-058 on the measured numbers (2026-12-08, "Kalsın" = "Keep it")
test: done: renderers (mpv tone-video, CEF Kintsugi) measured NT heap vs segment heap, 2 runs each: no notable change; store-only M4 probe with the segment heap at the heavy plan: +5.6..6.2 MB WS (bound 10 MB), 2 runs; human-verify answered
expecting: nothing more in this session; /gsd-verify-work re-checks STOR-01, STOR-02, STOR-03, UI-06 and the 05-33 M4 oracle (the maintainer-driven Portal run) under the Complete rule
next_action: none: session resolved and archived in .planning/debug/resolved/store-service-memory-margin.md, knowledge-base entry written
bug_class: Bohrbug (deterministic; measurement noise ~0.4 MB run to run, <0.05 MB idle)
reasoning_checkpoint:
  hypothesis: "The M4 margin is NT-heap retention plus OS one-time network/crypto state and DLL image pages, because the store worker's transient allocations are interleaved with long-lived OS allocations created during the same session and the NT heap cannot decommit pages holding a live block; nothing of ours stays alive."
  confirming_evidence:
    - "Counting global allocator: Rust live bytes 4.50 MB before and 4.50/4.50/4.49/4.49 MB after each stop; 5 session allocations (0.01 MB) alive 10 s after a stop"
    - "HeapWalk: process heap free blocks 0.12 MB before, 7.3-8.0 MB after (4.7-5.3k blocks of ~1.5 KB); non-Rust busy +1.3-1.45 MB created at the first TLS handshake"
    - "Segment heap (manifest only, no code change): commit +1.1..1.4 MB instead of +4.8..7.0, WS +5.7..6.2 MB instead of +9.0..10.6 on the same load"
    - "Store-only heavy runs on a directly started service reproduce the 05-33 fail: +10.1..10.6 MB WS at a 05-33-sized load"
  falsification_test: "If Rust live bytes stayed above the before value after a stop, or the segment heap did not change the retained commit, the cause would be ours (a cache, a thread, a buffer) and not allocator retention."
  fix_rationale: "No code-level object to drop exists; the retained memory is the allocator's and the OS's. Only an allocator change (A, B) or moving the network work out of the service process (C) removes it; that is a decision (D-xxx), so it is returned as a checkpoint."
  blind_spots: "Segment heap effect on renderers and CEF subprocesses (same exe) not measured; option B and C not measured; the exact owner of the OS one-time blocks (crypt32 store caches vs DNS/winsock) not attributed; the outside all-image fault-in attributed to the antivirus by pattern only (avp.exe running, first two network runs of each new binary), not by a trace."
  candidate_causes:
    - "code: a cache/thread/buffer of the store worker kept after stop (eliminated: Rust live bytes back to the byte)"
    - "environment: OS crypto/network one-time state and DLLs loaded by the first HTTPS use (confirmed, about 1.4 MB private + 4.8 MB image WS)"
    - "config: the default NT process heap retains fragmented free memory (confirmed, about 4-6 MB; segment heap removes it)"
    - "environment: antivirus reading every image page at a new binary's first network use (confirmed as a measurement artefact, absent in 05-33)"
    - "data/scenario: non-store work in 05-33 (eliminated as necessary: store-only runs reproduce the fail)"
  and_gate: "yes: the fail needs the image pages of the network DLLs (~5 MB) AND the heap retention (~4-6 MB) together; either alone stays under 10 MB, which is why only a 05-33-sized browse crosses the bound and a light one does not"
tdd_checkpoint: null

## Session Loop

goal: find_and_fix
tdd_mode: false
tdd_phase: none
resume_count: 0
awaiting: none
question: answered 2026-12-08: "D-058 bu haliyle kalsın mı?" -> "Kalsın" ("Keep it"), treated as confirmed fixed
last_next_action: return a human-verify CHECKPOINT that summarizes the numbers; on "confirmed fixed" archive the session

## Symptoms

expected: The service's working set after `store worker stopped` is at most 10 MB above its value before the Store tab was first opened (the M4 rule of plan 05-33; D-008 / low resource use: the store worker, its index and its HTTP client are dropped when it stops, so a service that has stopped the worker should return close to its idle size).
actual: 05-33 M4 (release, HEAD 410a4d4d): service working set 21.7 MB before (22:36:02Z, Portal on the library, Store tab not opened) and 32.5 MB after `store worker stopped` (22:45:29Z; the worker had also stopped once at 22:42:06Z): +10.8 MB, FAIL by 0.8 MB; commit 7.6 MB before, 14.4 MB after. Files: target/measure/round-b-m4-service-before.json and round-b-m4-service-after.json; docs/MEASUREMENTS.md row 'Round B store (05-33), M4'. The run could not tell allocator retention from something the worker leaves behind. One run only.
errors: None.
reproduction: Release `sucrose.exe` + `sucrose-portal.exe` on scratch data (target/round-b, telemetry off), `cargo xtask measure --side rust --warmup 0 --duration 20` before the Store tab is opened, then open the Store tab and browse pages, leave the store until the Service log prints `store worker stopped`, measure again. Find a machine-driven way to start and stop the store worker (IPC, a Portal argument, an ignored live test) before asking the maintainer to click; no real Download/Search/Report posts.
started: Store worker new in Phase 5 Round B (05-22..05-27); measured for the first time in 05-33 on 2026-12-07. Related: commit c1e59651 (WMI reads enter COM on their own thread).

## Eliminated

- hypothesis: H-conf — the 05-33 M4 delta came from the non-store service work between the samples (failed Video Use, renderer restarts, Gif Use)
  evidence: store work alone on a directly started service, at a 05-33-sized load, ends at +10.1..10.6 MB WS (heavy1, heavy2); the non-store work is not needed for the fail
  timestamp: 2026-12-08T02:29:43.045Z

- hypothesis: H-leak — something of the store worker stays alive and grows per session
  evidence: a counting global allocator shows Rust live bytes back to the byte (4.50/4.49 MB) after every stop; allocations made during a session and alive 10 s after its stop: 5 blocks, 0.01 MB; private settles after 2 heavy sessions (heavy1 14.00/13.77/13.99, heavy2 12.89/12.79/12.92)
  timestamp: 2026-12-08T02:29:43.045Z

- hypothesis: HeapCompact at the worker's end returns the retained heap memory
  evidence: private bytes unchanged after HeapCompact (13.08 -> 13.08 MB)
  timestamp: 2026-12-08T02:29:43.045Z

## Evidence

- timestamp: 2026-12-08T01:25:45.679Z
  checked: apps/sucrose/src/store_ops.rs (run, next_job, fetch_batch, SystemStore, start_install)
  found: the worker thread ends IDLE_END (30 s) after its queue empties and drops the parsed index and its SystemStore (one sucrose_http::Client and a CacheLayout) before logging 'store worker stopped'; card batches run on up to 4 scoped 'store-card' threads that are joined per batch; installs run on their own threads with their own client. Nothing in store_ops keeps a static, cache or pool beyond the State (queues emptied; one IndexKind byte outlives the worker).
  implication: what can remain after 'store worker stopped' is process-wide state outside store_ops (HTTP/TLS stack, OS crypto DLLs and caches), heap retention, or unrelated service work.

- timestamp: 2026-12-08T01:25:45.679Z
  checked: Cargo.toml, crates/sucrose-http/Cargo.toml
  found: ureq 3.5.2 with feature platform-verifier (rustls + rustls-platform-verifier: on Windows the chain is checked through the OS certificate store, crypt32 CertGetCertificateChain).
  implication: the first HTTPS request loads OS crypto DLLs and initializes the crypt32 chain engine and its caches for the life of the process (H-once candidate).

- timestamp: 2026-12-08T01:25:45.679Z
  checked: target/measure/round-b-m4-service-before.json / -after.json and .planning/phases/05-m4-product-features/05-33-SUMMARY.md
  found: the renderer pid changed between the two samples (23800 -> 24352); the SUMMARY records at 22:42:04Z a Video theme Use that failed ("unrecognized file format"), four renderer restarts, the crash degrade ("renderer stopped after 3 crashes in 60 s") and at 22:42:12Z a Gif theme Use, all between M4 before (22:36:02Z) and after (22:45:51Z); also a search (skipped, telemetry off). docs/MEASUREMENTS.md Round A: a service with 40 min of Portal work read 53 MB against 21 MB fresh, unattributed.
  implication: the 05-33 M4 delta is confounded by non-store service work; the store worker's own share is unknown (H-conf candidate). A controlled run that does only store work is needed.

- timestamp: 2026-12-08T01:34:19.172Z
  checked: probe run 1 (target/m4-probe/run-store-1.log): release service (fresh build of HEAD f9bb19a5) --no-portal on a fresh scratch folder, PortalHello, 3 store sessions (121, 80, 2 cards with a preview per page; session 1 and 2 fetched over the network), samples by target/m4-probe/probe.ps1
  found: before: WS 19.75 MB, private 7.06 MB, 49 modules, 8 threads. After session 1 stopped: WS 85.72, private 10.19; after session 2: WS 88.47, private 13.94; after session 3: WS 88.45, private 13.94 (s3 did 2 cards). WS by region type: image WS 14.4 -> 77.5 MB (= all committed image pages; image commit only 74.2 -> 77.5, ws_private image 1.16 -> 1.39), so +63 MB of WS are SHARED image pages of already-loaded modules faulted in at once during session 1; private_other commit 4.36 -> 7.27 -> 11.01 -> 11.01 MB. 12 modules added and kept: cryptnet, cryptsp, dnsapi, dsparse, fwpuclnt, gpapi, mswsock, nsi, profapi, rasadhlp, rsaenh, winnsi. Busy peaks: private 13.56 (s1), 16.41 (s2), 16.23 (s3).
  implication: two separate effects. (1) the private commit rise (+6.9 MB over two sessions with network work, flat on a third light session) matches the 05-33 commit rise (+6.8 MB); (2) the working-set rise here is dominated by shared image pages of all loaded modules being touched at once (+63 MB), which looks like an outside scanner reading the process (the binary had just been rebuilt; see KB kaspersky-cold-start-stall) rather than anything sucrose code does; it did not happen to that extent in 05-33 (+10.8 WS). Needs a repeat on the same binary and a control run.

- timestamp: 2026-12-08T01:47:48.536Z
  checked: probe run 2 (target/m4-probe/run-store-2.log): same build as run 1, 5 sessions of 144/144/144/144/116 cards (largest categories first, all fetched over the network)
  found: private 7.04 -> 12.50 (s1) -> 12.70 -> 12.78 -> 14.30 -> 14.28 MB; WS 19.77 -> 87.00 -> 87.62 -> 87.75 -> 88.71 -> 88.91; image WS again 14.4 -> 77.5 MB (= all committed image) in session 1 on a binary that had already run once.
  implication: the full image fault-in repeats per process (not a once-per-new-binary scan); private: a first-session step (+5.5 MB) then a slow creep (+1.8 MB over 4 more full sessions), not a fixed per-session leak.

- timestamp: 2026-12-08T01:47:48.536Z
  checked: probe run 3 with TEMPORARY instrumentation (apps/sucrose/src/m4dbg.rs: counting global allocator, tracking of allocations made while the worker lives, HeapWalk of every process heap, GetProcessMemoryInfo; logged at worker start, at worker stop, 2 s and 10 s after). Service log target/tmp/portal/m4-probe-store/Log/Service.2026-12-08.log, lines M4DBG.
  found: Rust live bytes before the first session 4.50 MB (152 allocations; 4.48 MB of it is 2 blocks >= 64 KB present from the service start) and after every stop 4.50, 4.50, 4.49, 4.49 MB; allocations made during a session and still live 10 s after its stop: 5 (0.01 MB). During a session Rust live rises by about 3.4-3.7 MB in about 16.5k allocations (the parsed index; peak 8.16 MB). Process heap (HeapWalk): before busy 4.70 MB (1320 entries), free 0.12 MB, regions committed 0.98 MB; after session 1: busy 6.00 MB (5135 entries), FREE 7.29 MB in 4734 blocks (about 1.5 KB each), regions committed 10.26 MB; after sessions 2-4: busy 6.10, 6.13, 6.15; free 7.78, 7.52, 7.98 MB; committed 10.79, 10.79, 11.37 MB. Private: 7.09 -> 13.02 -> 13.91 -> 14.02 -> 14.52 MB.
  implication: the store code keeps nothing alive after 'store worker stopped' (Rust live bytes back to the byte). The private growth is (a) about 7-8 MB of committed-but-free process-heap memory in small fragmented free blocks (NT heap retention: the heap cannot decommit pages that still hold a live block), and (b) about 1.3-1.45 MB of new long-lived NON-Rust heap blocks (+3800 entries, flat after session 1: OS crypto/network state of crypt32/winsock/dnsapi etc. that the first HTTPS use creates). These long-lived OS blocks are allocated in the same heap pages as the transient index/HTTP blocks of the session, which is why the freed pages stay committed.

- timestamp: 2026-12-08T02:29:43.044Z
  checked: HeapCompact(GetProcessHeap()) at worker stop (temporary instrumentation, M4DBG_COMPACT, run target/m4-probe/run-store-4-compact.log)
  found: HeapWalk's region-committed figure fell (10.22 -> 7.92 MB, largest free block 6 MB) but the process private bytes did not move (13.08 -> 13.08 MB; later stops 13.71 -> 13.71, 13.91 -> 13.90).
  implication: compacting the NT heap gives nothing measurable; it is not a remedy.

- timestamp: 2026-12-08T02:29:43.044Z
  checked: attribution run target/m4-probe/run-store-5-attr.log (plan r,r,c2,k2,k2,c2 on one service, instrumented)
  found: private after each stop: refresh only with the first HTTPS use 7.07 -> 9.38 (+2.3; OS heap busy +1.28 MB incl. one 0.82 MB block, created at the first TLS handshake); a second refresh +0.1; first card session (96 network cards) +1.9; cached cards +0.7 then -0.1; new network cards +0.7. Rust live bytes back to 4.49-4.50 MB after every stop.
  implication: the growth is spread over the OS one-time state of the first HTTPS use and heap retention of the first big card sessions, then a small creep; there is no per-session leak and no single object of ours to drop.

- timestamp: 2026-12-08T02:29:43.044Z
  checked: m4_netprobe (a test exe: loopback TCP, DNS lookup, TCP connect, HTTPS fetch_index) run twice on the same binary; avp.exe (Kaspersky) and Defender services are running on the machine
  found: run 1: image WS 9.3 -> 44.9 MB (= all committed image) right after the DNS lookup; run 2 (same binary): 9.3 -> 10.6 MB after DNS, 14.1 after HTTPS. The TestService-launched services (probe runs 1-5, measured run a) show the same all-image fault-in every time; services started directly (runs ext1, heavy1, heavy2) never do (image WS 14.4 -> 19.2-19.4 MB).
  implication: the +60 MB all-image working-set jump is an outside reader (most likely the antivirus scanning a process at its first network use, depending on how the process was launched), not sucrose code; it was absent in 05-33 and in the direct launches, so the M4 measurements below use services started directly.

- timestamp: 2026-12-08T02:29:43.044Z
  checked: clean release build (instrumentation reverted), service started directly with --no-portal on scratch folders target/m4-check*, driven by tests/m4_probe.rs m4_measure_external; 'cargo xtask measure --side rust --warmup 0 --duration 20' (JSON in target/measure/m4-check/); 05-33's own load counted from target/round-b/Log/Service.2026-12-07.log between 22:35 and 22:46: 4 worker lifetimes, 1297 card answers (594 fetched over the network), 87 previews, plus a failed Video Use, renderer restarts and a Gif Use
  found: WS avg before -> after each stop (MB): ext1 (3 sessions x 144 cards, 6 previews each): 19.76 -> 27.09 / 29.02 / 29.16 (+7.3 / +9.3 / +9.4); heavy1 (plan c6,c6,k6,c6, 288 cards and 48 previews per session; 576 network cards): 19.74 -> 29.00 / 29.99 / 30.30 / 30.33 (+9.3 / +10.3 / +10.6 / +10.6); heavy2 same plan: 19.76 -> 28.72 / 29.68 / 29.86 / 29.94 (+9.0 / +9.9 / +10.1 / +10.2). Idle pairs (before vs 30 s later): -0.02, -0.01, -0.02. Commit: 7.0 -> 12.3..14.0. Image WS +4.8..5.0 MB in all direct runs (12 new system DLLs: image commit +3.3 MB, plus touched pages).
  implication: store work alone reproduces the 05-33 result: a 05-33-sized browse ends at +10.1..10.6 MB WS against the 10 MB bound (run-to-run noise about 0.4 MB, idle noise below 0.05 MB); a lighter browse stays under it. H-conf is ELIMINATED as the explanation: the non-store work of 05-33 was not needed for the fail. The composition is about 5 MB of image pages of the network/crypto DLLs and their code + about 5.5 MB private (OS one-time state about 1.5-2 MB, NT heap free-but-committed about 4-6 MB); our code holds 0 bytes.

- timestamp: 2026-12-08T02:52:47.906Z
  checked: TEMPORARY experiment: the Windows segment heap for sucrose.exe (heapType SegmentHeap added to apps/sucrose/resources/windows/sucrose.manifest.xml, reverted afterwards), same heavy plan c6,c6,k6,c6 with 4 previews per page, directly started service, xtask measure (target/measure/m4-check/seg1-*, seg2-*, seg3-*)
  found: commit 7.05 -> 8.16..8.44 MB after the stops (+1.1..1.4 MB) in all three runs, against +4.8..7.0 MB on the default NT heap. seg1 and seg2 (the first two network runs of the new binary) had the outside all-image fault-in (WS 84 MB); seg3 had none: WS avg 19.75 -> 25.49 / 25.74 / 25.88 / 25.91 (+5.7 / +6.0 / +6.1 / +6.2 MB) against +9.0..10.6 MB on the default heap. Image WS +4.8..4.9 MB as before. Same pattern on the clean build: its first two network runs (warmup, a) had the fault-in, the next three did not.
  implication: about 4-5 MB of the M4 delta is NT-heap retention that the segment heap gives back; what stays with the segment heap is about 1.4 MB of OS one-time state (private) and about 4.8 MB of image pages of the network/crypto DLLs and the code that ran. Measurement hygiene: run a new build's network path twice before an M4 sample, or the antivirus' all-image read adds about 60 MB of shared image pages to the working set.

- timestamp: 2026-12-08T03:19:30.076Z
  checked: baseline renderer runs for option A (release build of HEAD f9bb19a5 with the manifest unchanged, rebuilt with cargo build --release; heap type read from each process's PEB ProcessHeap signature: nt for the service, the renderer and all four CEF processes). Scratch templates target/segheap/tpl-mpv (tone-video, mpv, WallpaperVolume 10) and tpl-cef (store theme Kintsugi copied from target/round-b, CEF), PerDisplay with one assignment on DISPLAY1 (DISPLAY9 attached but unassigned), TelemetryData false, StayAwake true (holds the display on over the unattended run; the AC display-off timeout is 1800 s), every performance rule Resume as written by synth-library; fresh Setting folder per run (target/segheap/run-*), fresh service start, cargo xtask measure --side rust --warmup 30 --duration 120; driver target/m4-probe/ab.sh, log target/segheap/nt.log, JSON target/measure/segheap/nt-*.json. Warm-up starts of mpv and CEF first. No screen saver configured (SCRNSAVE.EXE absent), AC power 100 %.
  found: mpv run 1/2: total WS 181.5/181.7 MB (renderer 160.6/160.9), private 230.1/228.6 MB, CPU 0.27/0.29 % (peak 0.69/0.98), GPU 7.5/8.3 %. CEF run 1/2: total WS 447.5/446.9 MB (peak 458.4/466.6), private 395.7/370.5 MB, CPU 2.85/2.77 % (peak 5.38/5.76), GPU 13.3/13.2 %; GPU process 140.7/141.5 MB WS, page process 113.9/112.5, renderer 111.6/111.7. Every run logged 'wallpaper placed' and 'engine started', no crash, restart, rule or ERROR line; all processes stopped after each run.
  implication: the baseline is stable run to run (WS within 1 MB, CPU within 0.1 point); the segment heap runs follow on the same scenario.

- timestamp: 2026-12-08T03:34:50.153Z
  checked: segment heap runs for option A: apps/sucrose/resources/windows/sucrose.manifest.xml gained <application><windowsSettings><heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>; release rebuilt (cargo build --release -p sucrose -p sucrose-portal), the embedded manifest holds the heapType element and still the supportedOS entry (the linker re-serialized it with namespace prefixes); same scenario, templates, driver and durations as the baseline; warm-up starts of mpv and CEF first; log target/segheap/seg.log, JSON target/measure/segheap/seg-*.json
  found: heap type read from the PEB: segment in the service, the renderer and all four CEF processes (gpu-process, 2 utility, renderer) in every run. mpv run 1/2: total WS 181.2/181.6 MB, private 227.0/230.4, CPU 0.26/0.27 % (peak 0.78/0.88), GPU 7.3/7.3 %. CEF run 1/2: total WS 447.4/442.1 MB (peak 465.4/463.2), private 374.3/367.2, CPU 2.93/2.81 % (peak 6.54/6.05), GPU 13.3/13.1 %; GPU process 143.2/140.2 MB WS, page process 112.5/110.6, renderer 110.8/110.4. Means of two runs, NT heap -> segment heap: mpv WS 181.6 -> 181.4, private 229.4 -> 228.7, CPU 0.28 -> 0.27 %; CEF WS 447.2 -> 444.8, private 383.1 -> 370.8, CPU 2.81 -> 2.87 %, CPU peak 5.6 -> 6.3 % (single-second peaks). Every run placed its wallpaper and started its engine; no crash, restart, rule or ERROR line.
  implication: the segment heap does not make the renderers or CEF notably worse: memory is equal or slightly lower, CPU averages are within the baseline's own run-to-run spread (CEF 2.77..2.85 vs 2.81..2.93). Chromium allocates mostly through its own allocator, so little of CEF's memory sits on the process heap; the tone-video renderer moves less than 1 MB. Option A can land; the store-only M4 re-check follows.

- timestamp: 2026-12-08T04:02:49.985Z
  checked: store-only M4 probe with the segment heap (release test build of HEAD f9bb19a5 + the heapType element, linked by cargo test --release -p sucrose; service started directly with --no-portal on fresh scratch folders target/m4-check-d58*; m4_measure_external from target/m4-probe; driver target/m4-probe/m4run.sh, log target/segheap/m4.log, JSON target/measure/m4-check/d58*): two refresh-only warm-ups (d58w1, d58w2), then the heavy plan c6,c6,k6,c6 with 4 previews per page twice (d58h1, d58h2); service heap type read from the PEB: segment
  found: warm-ups both had the outside all-image fault-in (WS 83.7 MB; commit +0.9..1.0 MB). d58h1: WS 19.75 -> 25.51 / 25.69 / 25.95 / 25.93 MB (+5.8..6.2), commit 7.06 -> 8.21..8.48; d58h2: 19.75 -> 25.37 / 25.65 / 25.80 / 25.84 (+5.6..6.1), commit 7.06 -> 8.05..8.37. NT heap reference runs heavy1/heavy2 (same HEAD, same plan): +9.0..10.6 MB WS, commit +4.8..7.0. Every session logged 'store worker started' and 'store worker stopped'; no ERROR.
  implication: with the segment heap the 05-33-sized store load passes the M4 bound (10 MB) in the store-only probe with about 3.8 MB to spare; what stays is the OS one-time state (~1.0-1.4 MB commit) and the image pages of the 12 network/crypto DLLs (~4.8 MB).

- timestamp: 2026-12-08T04:02:49.985Z
  checked: mutation check of the guard test (apps/sucrose/tests/manifest.rs the_sucrose_binary_selects_the_segment_heap): heapType block removed from the manifest, cargo test -p sucrose --test manifest (debug); block restored. A first attempt was invalid (the command moved to the background and the manifest was restored before the link) and was repeated with a long timeout.
  found: without the element: the_sucrose_binary_selects_the_segment_heap FAILED (panicked at manifest.rs:32), the compatibility test ok; with it (workspace gate): both ok.
  implication: the test kills the mutant at the fix site.

- timestamp: 2026-12-08T04:02:49.985Z
  checked: gates: cargo fmt --all (no change), cargo clippy --workspace --all-targets -- -D warnings (clean), cargo test --workspace --no-fail-fast > target/store-service-memory-margin-test.log (debug binaries now on the segment heap, desktop tests with real engines included)
  found: 84 result lines, 3380 passed, 0 failed, 136 ignored, exit 0, no FAILED or panicked line; no sucrose.exe left afterwards
  implication: no neighbour broke; committed as 782edd6c (manifest, build.rs doc, manifest test, D-058, ARCHITECTURE, two MEASUREMENTS rows and a reading paragraph). Temporary m4_probe.rs removed from apps/sucrose/tests (kept in target/m4-probe).

- timestamp: 2026-12-08T04:07:48.000Z
  checked: human-verify checkpoint answer (asked by the orchestrator with the measured numbers: renderers unchanged within noise, store-only M4 +5.6..6.2 MB; not measured: WebView2, libVLC, Media Foundation, GIF, 4K; the 05-33 Portal-driven M4 not repeated): "D-058 bu haliyle kalsın mı?"
  found: the maintainer answered "Kalsın" ("Keep it") on 2026-12-08; 782edd6c is on origin/develop-rust (pushed by the maintainer from Windows)
  implication: D-058 stays as implemented; the session is resolved. No requirement is marked here: STOR-01..03, UI-06 and the 05-33 M4 oracle are re-checked by /gsd-verify-work under the Complete rule.

## Resolution

root_cause: "allocator retention + OS one-time state, no leak: after 'store worker stopped' the service kept ~4-6 MB of free-but-committed NT process-heap memory (fragmented by long-lived OS allocations made during the session), ~1.4-2 MB of OS network/crypto one-time state from the first HTTPS use, and ~4.8-5 MB of working-set image pages of 12 network/crypto system DLLs; Rust live bytes return to the byte. A 05-33-sized browse landed at +10.1..10.6 MB WS (bound 10 MB); the AND-gate holds: the DLL image pages and the heap retention together cross the bound, either alone does not."
fix: "Option A (maintainer's choice, D-058): apps/sucrose/resources/windows/sucrose.manifest.xml selects the Windows segment heap (windowsSettings/heapType SegmentHeap, namespace http://schemas.microsoft.com/SMI/2020/WindowsSettings) for every sucrose.exe process (service, renderers, CEF subprocesses, elevated helper); no code or dependency change. Guard: apps/sucrose/tests/manifest.rs the_sucrose_binary_selects_the_segment_heap. Docs: D-058, ARCHITECTURE (manifest description), build.rs doc, MEASUREMENTS (renderer A/B row, store M4 re-check row, reading paragraph). Commit 782edd6c."
verification:
  target_test: { result: pass, detail: "store-only M4 probe at the heavy plan with the segment heap: +5.6..6.2 MB WS after every stop (bound 10 MB), 2 runs; the manifest guard test passes" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; manual mutant", mutant_killed: true, detail: "heapType block removed -> the_sucrose_binary_selects_the_segment_heap FAILED" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a, detail: "the fix adds one manifest element; nothing deleted" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast (3380 passed, 0 failed)", "cargo clippy --workspace --all-targets -D warnings", "cargo fmt --all"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "without the element (same HEAD, same harness): heavy1/heavy2 +9.0..10.6 MB (fail at the 05-33-sized load); with it: seg3, d58h1, d58h2 +5.6..6.2 MB" }
  renderer_condition: { result: pass, detail: "maintainer's condition: mpv tone-video and CEF Kintsugi, 2 runs per heap, no notable change (mpv WS 181.6 -> 181.4 MB, CPU 0.28 -> 0.27 %; CEF WS 447.2 -> 444.8 MB, private 383.1 -> 370.8 MB, CPU 2.81 -> 2.87 % within run spread)" }
  human_verify: { result: pass, detail: "the maintainer kept D-058 on the measured numbers (2026-12-08, 'Kalsın' = 'Keep it'); nothing was started for the answer" }
  guardrail_verdict: accepted
maintainer_acceptance: "2026-12-08: the maintainer kept D-058 (the segment heap for sucrose.exe) on the measured numbers: renderers unchanged within the run spread (mpv tone-video, CEF Kintsugi, 2 runs per heap), store-only M4 +5.6..6.2 MB WS after each stop at a 05-33-sized load (bound 10 MB); not measured: WebView2, libVLC, Media Foundation, the GIF renderer, a 4K video; the 05-33 Portal-driven M4 was not repeated. Answer to 'D-058 bu haliyle kalsın mı?': 'Kalsın' ('Keep it'). Recorded in docs/DECISIONS.md D-058, docs/MEASUREMENTS.md (D-058 reading paragraph) and docs/FEATURES.md (store categories row)."
requirements: "not marked by this session: STOR-01, STOR-02, STOR-03 and UI-06 and the 05-33 M4 oracle (the maintainer-driven Portal run) are re-checked by /gsd-verify-work under the Complete rule; .planning/REQUIREMENTS.md is untouched"
oracle_type: specified (M4 rule of plan 05-33: service WS after 'store worker stopped' at most 10 MB above the value before the Store tab was opened), checked in the store-only probe; the 05-33 Portal-run oracle itself is re-checked by /gsd-verify-work
files_changed: [apps/sucrose/resources/windows/sucrose.manifest.xml, apps/sucrose/build.rs, apps/sucrose/tests/manifest.rs, docs/DECISIONS.md, docs/ARCHITECTURE.md, docs/MEASUREMENTS.md]

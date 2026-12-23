---
status: resolved
trigger: "upload_refuses_what_the_server_refuses in crates/sucrose-http/tests/posts.rs:1662 failed once on macos-15-intel in CI run 51434798707: \"Connection reset by peer\" instead of status 422, see 06 deferred-items.md"
created: 2026-12-23T22:12:11.000Z
updated: 2026-12-23T23:08:43.000Z
---

## Current Focus

bug_class: Heisenbug/Mandelbug (seen once, timing dependent): forced from outside
hypothesis: CONFIRMED and fixed: the 5 s read limit of the fixture ended a stalled upload without an answer
test: done, see Evidence
expecting: the posts test passes on macos-15-intel with the next CI run
next_action: "none in this session. The macOS CI confirmation comes with the push of plan 06-29 and is followed in .planning/phases/06-m5-macos/deferred-items.md"

## Symptoms

expected: The post of a file of 100 MiB + 1 byte to the fixture upload server is answered with status 422 (posts.rs:1662, "more than 100 MiB"), on every run and every OS.
actual: The client returned Err(Unreachable("io: Connection reset by peer (os error 54)")): the connection ended before an answer was read.
errors: "thread 'upload_refuses_what_the_server_refuses' (42057) panicked at crates/sucrose-http/tests/posts.rs:1662:5: assertion `left == right` failed: more than 100 MiB / left: Err(Unreachable(\"io: Connection reset by peer (os error 54)\")) / right: Err(Status(422))"
reproduction: CI only, once. Run 51434798707 (commit 3591f3b6), check (macos-15-intel, x86_64), step "Test", the only failed test of the run. Not tried locally yet. No macOS machine is available here; Windows (cargo) and Linux (Docker) are.
started: Seen once on 2026-12-23 (20:59:03Z). The test file was last changed on 2026-12-15 (3f7ae1b7). The maintainer confirmed these symptoms.

## Eliminated

- hypothesis: the fixture's normal end (answer, shutdown(Both), drop) resets a client that still writes or has not read yet
  evidence: 4060 posts on Windows and Linux without one lost answer, and a client that reads 1.5 s after the close still gets it; the answer is written only after the whole body was read, so nothing is unread when the socket closes
  timestamp: 2026-12-23T22:24:33.825Z

- hypothesis: the client (ureq or post_file) ends the connection itself
  evidence: ureq sets a write timeout of the 30 min total and a read timeout of 30 s, both reported as Error::Timeout and not as ECONNRESET, and the failing test took 6.16 s; in the strace the server closes first
  timestamp: 2026-12-23T22:24:33.825Z

- hypothesis: a panic of the fixture's handler closed the connection
  evidence: test threads hand their output capture to the threads they start, so its message would stand beside the panic of the test in the CI log; there is only one panic
  timestamp: 2026-12-23T22:24:33.825Z

## Evidence

- timestamp: 2026-12-23T22:12:11.000Z
  checked: all 25 CI logs under target/macos-ci that contain the test (macOS legs, windows-i686, windows-arm64)
  found: 24 pass, 1 fails (51434798707/log-macos-15-intel.txt:3431-3449). The test binary (36 tests) took 0.96 to 4.64 s in the 24 passing logs and 6.21 s in the failing one; there the binary started at 20:58:57.24, the test ended at 20:59:03.40, and the slowest other test (analytic_validation_refuses_what_the_controller_refuses) ended at 20:59:00.69
  implication: the failing test ran about 6.2 s, long enough for one 5 s wait plus the usual work; consistent with the fixture's 5 s read timeout, not proof of it

- timestamp: 2026-12-23T22:12:11.000Z
  checked: crates/sucrose-http/tests/support/fake_server.rs serve() and Client::post_file in crates/sucrose-http/src/lib.rs
  found: serve() sets set_read_timeout(5 s) once, reads the head byte by byte, then `if length > 0 && stream.read_exact(&mut body).is_err() { return; }`; an early return drops the socket without an answer. After a full body it answers "Connection: close" and calls shutdown(Both). post_file never retries and maps ConnectionReset to HttpError::Unreachable
  implication: a silent early return exists in the fixture; the log cannot tell it from another cause because the fixture says nothing when it gives up

- timestamp: 2026-12-23T22:17:04.534Z
  checked: the time of this one test in all 25 CI logs (from "running 36 tests" to its result line)
  found: the 24 passes took 0.28 to 2.84 s (macos-15-intel: 0.56, 1.05, 1.40, 1.69, 1.99, 2.84 s); the failure took 6.16 s. 6.16 s minus one 5 s wait is 1.16 s, inside the usual range of that runner
  implication: one stall of about 5 s fits the failing run; circumstantial, not a proof

- timestamp: 2026-12-23T22:17:04.534Z
  checked: every way the fixture server can close a connection (fake_server.rs serve) against the failing log
  found: three ways: return in the head read, return after a failed read_exact of the body, normal end after the answer. A panic of the handler would close it too, but its message would be in the captured output and the log has only the one panic of the test
  implication: an end without an answer is only possible through one of the two silent returns, or through a reset the kernel makes on its own

- timestamp: 2026-12-23T22:17:04.534Z
  checked: xnu source (apple-oss-distributions/xnu main): bsd/kern/uipc_socket.c sosendcheck and soreceive, bsd/netinet/tcp_input.c TH_RST, bsd/netinet/tcp_timer.h, tcp_usrreq.c
  found: after a received RST a write returns EPIPE (SS_CANTSENDMORE is looked at before so_error; only a race inside tcp_usr_send gives ECONNRESET), a read returns the bytes that are still queued first and only then ECONNRESET. A connection the own kernel gives up on is ETIMEDOUT, not ECONNRESET. TCPTV_PERSMIN is 5*TCP_RETRANSHZ: the persist timer of a closed window probes after 5 s at the earliest
  implication: the ECONNRESET of the CI run most likely came from the read of the answer: the client had handed its whole body to the kernel, no answer was queued, and the server side had closed. That is what the fixture does when the rest of the body does not arrive for 5 s. Read from the source, not observed on a Mac

- timestamp: 2026-12-23T22:17:04.534Z
  checked: public reports about hosted macOS runners (gh api): rusty-photon/rusty-photon pull 1938, taecontrol/nook pull 88
  found: the first measured that hosted macOS runners with 7 GiB run short of mbufs and drop loopback packets for seconds at a time (waits for an ACK of 9 to 33 s); the second measured on macOS CI that a stalled upload over loopback accepts one more chunk 5.1 to 5.3 s after the stall begins (the persist timer)
  implication: a loopback stall of about 5 s on such a runner is plausible. Third-party reports, other runner sizes; nothing of this was measured in our failing run

- timestamp: 2026-12-23T22:24:33.507Z
  checked: Windows, unchanged fixture (copy old_fake_server.rs), real Client::post_file, stall in the progress callback: target/debug-http-reset probe "stall old SIZE MS WHERE"
  found: 100 MiB + 1: 0 ms and 3000 ms stall: Err(Status(422)), 1 request recorded. 5200, 5800 and 7000 ms stall (at the first bytes, in the middle, at the last chunk) and a 3000-byte file with 7000 ms: Err(Unreachable("io: ... (os error 10053)")), 0 requests recorded
  implication: forced reproduction: any silence over 5 s loses the answer, whatever the size of the file and wherever the stall is. The 100 MiB are only what makes a stall likelier

- timestamp: 2026-12-23T22:24:33.507Z
  checked: Linux container (rust:latest, own network namespace, repository read-only), the UNMODIFIED test binary, every loopback packet dropped for 6 s from outside: python3 stall_lo.py 30 6 posts-old upload_refuses_what_the_server_refuses --exact (tc netem loss 100%, in the middle of the body) and stall_tail.py QUOTA 6 ... (iptables quota, only the last bytes)
  found: middle of the body (50 and 84 MB): posts.rs:1662 "more than 100 MiB", left: Err(Io("io: Broken pipe (os error 32)")), 6.55 and 6.61 s. Last bytes (quota 104000000, 104500000, 104800000, 104850000): posts.rs:1662 left: Err(Unreachable("io: Connection reset by peer (os error 104)")), 6.54 to 6.60 s, 4 of 4. Control, the same drop for 3 s: test result: ok, 3.39 s
  implication: the CI failure reproduced on the unmodified test: same line, same error text (104 is ECONNRESET on Linux, 54 on macOS), about the same time (6.16 s in CI). The reset text needs the stall in the last bytes, when the client has handed everything to its kernel and waits for the answer, as the xnu source says for macOS

- timestamp: 2026-12-23T22:24:33.507Z
  checked: strace of that failing case (recvfrom, sendto, setsockopt, close)
  found: server thread: recvfrom(7, ..., 589926) = -1 EAGAIN <5.169933>, then close(7) with no sendto of an answer, then the thread exits. Client thread: last sendto of the closing boundary = 48, then recvfrom for the answer, which ends without one
  implication: the connection is ended by the early return of serve after its 5 s read timeout, observed on the system calls

- timestamp: 2026-12-23T22:24:33.507Z
  checked: the normal end of the fixture (answer, shutdown(Both), drop), probe "normal old" and "lateread": 100 MiB + 1 bytes 30 times and 1000 bytes 2000 times on Windows and on Linux; a raw client that reads the answer 1.5 s after the server closed, 5 times each
  found: 60 of 60 and 4000 of 4000 Err(Status(422)); the late reader gets the whole answer 10 of 10 times
  implication: the normal end loses no answer: the body was read whole, so the close is a FIN and not a reset. Eliminated as the cause

- timestamp: 2026-12-23T22:24:33.507Z
  checked: the product client against a server that answers 422 before the body arrived and then closes (probe "refuse MODE SIZE"), 90 MiB (UPLOAD_MAX_BYTES) and 3000 bytes, Windows and Linux
  found: closes at once, 90 MiB: Unreachable (10054 / ECONNRESET) 20 of 20; holds the connection 3 s and closes: Unreachable 6 of 6; reads on for 1 s and closes while the upload takes longer: Unreachable 6 of 6; reads the whole body: Status(422) 10 of 10. 3000 bytes: always Status(422). A hand-made client that reads while it writes sees the 422 on Linux 13 of 13 (closing or holding) and on Windows 10 of 13; one that reads only after the failed write sees it on Linux 13 of 13 and on Windows 0 of 13
  implication: a second, separate finding: ureq 3.5.2 (run.rs send_body) writes the whole body before it looks for an answer and returns the write error, so post_file loses the answer of a server that refuses a large upload early. It is not the cause of the CI failure (the fixture always reads the whole body before it answers). Product decision, not changed here

- timestamp: 2026-12-23T22:57:19.502Z
  checked: RED: the new test an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer on the unchanged fixture. Windows: cargo test -p sucrose-http --test posts -j 4 -- an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer --exact; Linux container: the same with --locked
  found: Windows: left: Err(Http(Unreachable("io: ... (os error 10053)"))) right: Ok(200), test result: FAILED. 0 passed; 1 failed; ... finished in 5.52s. Linux: left: Err(Http(Io("io: Broken pipe (os error 32)"))) right: Ok(200), FAILED, 5.51s
  implication: the test forces the failure from outside (the client sleeps 5.5 s in its progress callback) and fails on the old code

- timestamp: 2026-12-23T22:57:19.502Z
  checked: GREEN: the same commands after the read limit was removed from serve
  found: Windows: test result: ok. 1 passed; 0 failed; ... finished in 5.51s. Linux: ok. 1 passed, 5.50s
  implication: the test passes on the new code; it sleeps 5.5 s beside the other tests, the whole posts binary takes 5.5 s now

- timestamp: 2026-12-23T22:57:19.502Z
  checked: the packet-loss runs again with the unmodified test upload_refuses_what_the_server_refuses, new binary against old binary (stall_tail.py 104000000, 104500000, 104850000 three times each, stall_lo.py 30 and 80; 6 s each)
  found: new: test result: ok 11 of 11 (6.59 to 7.01 s). Old, run right after: FAILED, 6.61 s. Over all runs the old binary failed 8 of 8 with a 6 s stall: 4 times ECONNRESET, 3 times Broken pipe, once "Peer disconnected" (under strace); which one depends on the packet that arrives first
  implication: the fix removes the failure under the forced condition, and the condition alone brings it back on the old code

- timestamp: 2026-12-23T22:57:19.502Z
  checked: repeated runs under load with the new fixture
  found: Linux: the whole posts binary, 24 processes in parallel, 10 rounds: 240 x "test result: ok. 37 passed; 0 failed", slowest 5.64 s. Windows: the upload tests, 12 processes, 15 rounds: 180 x "ok. 4 passed; 0 failed", slowest 5.57 s; the whole binary, 4 processes, 5 rounds beside a workspace clippy: 20 x "ok. 37 passed; 0 failed", slowest 5.55 s
  implication: no other failure in 440 runs

- timestamp: 2026-12-23T22:57:19.502Z
  checked: a first Windows load run that went wrong: the whole binary in 12 processes, second round
  found: 12 of 12 passed in round 1; in round 2 six processes failed with os error 10048 and six hung and were ended by PID. One run of the binary leaves about 2000 local ports in TIME_WAIT (32 before, 2016 after) and Windows has 16384: the load run used up the ports. The hung processes held only their listening socket. Forced in the container, old and new binary: with only the wake-up connection of FakeServer::drop refused (iptables), connect = ECONNREFUSED and the test never ends (stopped after 8 s); with it allowed, 0.03 s
  implication: a second weakness of the fixture, older than this change and not its cause: drop ignores a failed wake-up connect and then joins the accept thread for ever. Seen only with no local port left. Reported, not changed

- timestamp: 2026-12-23T22:57:19.502Z
  checked: who else uses the fixture or its pattern (git grep fake_server, TcpListener, set_read_timeout)
  found: one file, included by crates/sucrose-http/tests/client.rs and posts.rs, crates/sucrose-store/tests/reads.rs and install.rs and apps/sucrose/src/update.rs (#[path]); there is no copy. Those three outside sucrose-http had the same 5 s limit, but send only GETs and small posts, so only a stall before a few hundred bytes could hit them. The other listeners of tests (posts.rs:300, client.rs:251, reads.rs:292, lib.rs:1299) read no body. xtask/src/serve_update.rs has a read limit of its own (IO_TIMEOUT) but reads only heads of GET and HEAD and answers 400 when that fails
  implication: the one change covers every user of the fixture. Their timing tests time the pause after the answer (Route::stalling), which the read limit never touched; durations are the same as in the CI runs before (Windows: client 6.07 s then, 6.14 s now; install 6.08 and 6.19 s; reads 2.04 and 2.09 s)

- timestamp: 2026-12-23T22:57:19.502Z
  checked: gates on the final code, Windows: cargo fmt --all --check; cargo clippy --workspace --all-targets -j 4 -- -D warnings; cargo test -p sucrose-http -j 4; cargo test -p sucrose-store -j 4; cargo test -p sucrose --bin sucrose -j 4 -- update::
  found: fmt exit 0; clippy exit 0; sucrose-http: 12, 24 (5 ignored), 5 and 37 passed, 0 failed; sucrose-store: 16, 9 and 19 passed, 0 failed; update: test result: ok. 36 passed; 0 failed. Linux container: cargo test -p sucrose-http -p sucrose-store --locked with the same counts, exit 0, and clippy of the two crates without a warning. The first clippy run refused the eprintln! of the fixture (print_stderr), so serve carries the allow with a reason that other tests use too
  implication: the change passes the local gates. The update tests of the sucrose app were not run on Linux

- timestamp: 2026-12-23T22:57:19.502Z
  checked: the way out of the separate product finding that ureq offers: 90 MiB upload with "Expect: 100-continue" straight through ureq 3.5.2 (scratch probe expect.rs, Windows, 3 runs each)
  found: a server that refuses at once: without the header the connection error, with it Ok(413) and no byte of the body sent; a server that answers 100: 0.03 s, no difference; a server that ignores the header: 1.03 s, one second longer
  implication: a small fix in post_file is possible; whether to make it is the maintainer's decision

- timestamp: 2026-12-23T23:00:40.000Z
  checked: the session manager ran RED, GREEN and the gates again on Windows, on the tree that was committed
  found: old fake_server.rs from HEAD with the new test: test result: FAILED. 0 passed; 1 failed; ... finished in 5.51s, left Unreachable (os error 10053), right Ok(200). New fixture, whole posts binary: test result: ok. 37 passed; 0 failed; ... finished in 5.51s. fmt 0, clippy --workspace 0, sucrose-http 12, 24 (5 ignored), 5 and 37 passed, sucrose-store 16, 9 and 19 passed, update:: 36 passed. The packet-loss runs on Linux and the 440 load runs were not repeated by the session manager (the 180 Windows upload logs are there and all say ok)
  implication: the fix is committed as 8f13541e, not pushed

- timestamp: 2026-12-23T23:08:43.000Z
  checked: the decision checkpoint about post_file, answered by the maintainer (2026-12-23T23:07Z)
  found: option A, "leave it and record it as a known limitation": no product code change; to be fixed later if it turns out that the real server (or Cloudflare) refuses uploads early
  implication: recorded as accepted in .planning/phases/06-m5-macos/deferred-items.md. The session is closed. The probe sources and logs named above (target/debug-http-reset) were removed when it was closed; the numbers stand here

## Resolution

root_cause: |
  Two conditions together (AND-gate).
  1. Proven: the test fixture (serve in crates/sucrose-http/tests/support/fake_server.rs) had a fixed read limit of 5 s. When no byte of a request arrived for 5 s, serve returned without an answer and closed the socket, and the client got a connection error instead of the 422. The limit came with the first version of the fixture (6e6c52aa), which served GETs only; bodies (054b50f9) and the 100 MiB upload (ae3eede4) came later. It was silent, so the CI log could not show it.
  2. Plausible, not observed: on the loaded macos-15-intel runner the loopback connection stalled for 5 s near the end of the upload. For it: 6.16 s against 0.28 to 2.84 s in 24 other runs; ECONNRESET is what xnu gives a client that waits for the answer; TCPTV_PERSMIN of xnu is 5 s, so a lost window update costs at least the limit of the fixture; others measured lost loopback packets and a 5.1 to 5.3 s stall on hosted macOS runners. What stalled this run (lost packets, the persist timer, disk, scheduling) is unknown: no macOS machine is available.
fix: |
  serve has no read limit any more: it waits for the bytes as long as the client keeps the connection, and the client's own limits (30 s per read, 30 min in total) end a request. When a body does not arrive whole it says so on stderr, which the test harness shows only for a failing test. No product code changed, no assertion changed, the 100 MiB case stays.
  New test: posts.rs an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer (the client sleeps 5.5 s before it sends the file).
verification: |
  RED on the old fixture (Windows and Linux), GREEN on the new one; the unmodified CI test under 6 s of lost loopback packets: old 0 of 8, new 11 of 11; 440 repeated runs under load without a failure; fmt, clippy --workspace and the tests of sucrose-http, sucrose-store and the update module pass. Details under Evidence.
  oracle_type: specified (the status the server controller answers).
open_items:
  - the macOS CI confirmation: comes with the push of plan 06-29. If the test fails there again, the output names the reason in a line "fake server: ..."; no such line means another cause than this one
  - accepted by the maintainer as a known limitation (2026-12-23T23:07Z, option A): Client::post_file loses the answer of a server that refuses a large upload before it read it (a connection error instead of Status(413) or Status(422)); measured on Windows and Linux over plain http, with 90 MiB 20 of 20 lost, with 3000 bytes none; by the code (upload_end in apps/sucrose/src/theme_ops.rs) the Portal then says "Publishing needs an internet connection." Way out if it is needed: "Expect: 100-continue"
  - reported, not changed: FakeServer::drop hangs for ever when its wake-up connection fails (no local port left)
  - trade-off of the fix: a client that stalls for ever in the middle of an upload now holds its test until the total limit of the client (30 min) and not 5 s
fix_commit: 8f13541e
files_changed: [crates/sucrose-http/tests/support/fake_server.rs, crates/sucrose-http/tests/posts.rs]
prevention: "Why not caught: the fixture's read limit was written for GETs and stayed when it learned request bodies and the 100 MiB upload; no test had a client slower than the limit, and the fixture gave up without a word. Guard: posts.rs an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer, and the line 'fake server: ...' in the output of a failing test. KB pattern: a test server has no time limit of its own that is shorter than the client's, and it says so when it gives up on a request."

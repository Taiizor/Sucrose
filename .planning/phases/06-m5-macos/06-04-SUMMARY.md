---
phase: 06-m5-macos
plan: 04
subsystem: ipc
tags: [ipc, unix-socket, macos, linux, interprocess, peer-credentials, single-instance, security]

requires:
  - phase: 06-03
    provides: "sucrose_platform::current_uid, sucrose_platform::user_temp_dir and the uid as the macOS user key"
provides:
  - "The Unix endpoint as a socket in a private per-user folder: 0700 folder, 0600 socket, path limit of 103 bytes"
  - "Single instance on Unix through a lock file, with replacement of the socket a crash left behind"
  - "Peer euid check after accept (dropped) and after connect (IpcError::PeerRefused)"
  - "D-072 and the transport bullet in docs/ARCHITECTURE.md"
affects: [06-05, 06-08, Round B, Phase 7]

actuals:
  tokens: 13343
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 4b667e67bf7defee1b2dcff671f2940bae198623
plan_head_after: 41b98737db7c571b33b1ac924f943864be266307

tech-stack:
  added: []
  patterns:
    - "The pure rules of an OS module are compiled with cfg(any(unix, test)), so their tests also run on the Windows host"
    - "A refused peer is logged and skipped inside accept, never returned as an error"

key-files:
  created:
    - crates/sucrose-ipc/src/unix.rs
  modified:
    - crates/sucrose-ipc/src/lib.rs
    - crates/sucrose-ipc/Cargo.toml
    - Cargo.lock
    - docs/ARCHITECTURE.md
    - docs/DECISIONS.md

key-decisions:
  - "The socket mode 0600 is set with chmod after the bind on every Unix; only Linux also passes it to interprocess, which refuses ListenerOptionsExt::mode on macOS"
  - "D-072 records the Unix endpoint: private per-user folder, lock file, peer uid check"

patterns-established:
  - "The listener's lock field is declared after the listener, so the lock is released only after the socket file is removed"

requirements-completed: []

coverage:
  - id: D1
    description: "On Unix the service and its clients meet on a socket in a 0700 folder of the user, socket 0600, with one listener per endpoint and replacement of a stale socket"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc/src/unix.rs tests::sockets (Linux container, as root and as uid 12345)"
        status: pass
      - kind: unit
        ref: "the same tests on the macOS runners (first run at 06-08's push)"
        status: unknown
    human_judgment: true
    rationale: "Run on Linux only; on macOS the code is linted for both Apple targets and has not run"
  - id: D2
    description: "A process of another user is refused: a folder of another owner, a peer after accept, a server after connect"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "a_socket_folder_of_another_owner_is_refused, a_peer_of_another_user_is_dropped_without_ending_accept, a_server_of_another_user_is_refused (Linux container)"
        status: pass
      - kind: other
        ref: "a second macOS user connecting (no second account on a hosted runner)"
        status: unknown
    human_judgment: true
    rationale: "The peer tests read real peer credentials and tell one side it belongs to another user; two real users were never connected to each other"
  - id: D3
    description: "The Windows named pipe, its DACL and its behavior are unchanged"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-ipc (Windows)"
        status: pass
      - kind: integration
        ref: "cargo test -p sucrose --test portal (Windows, 60 passed)"
        status: pass
    human_judgment: false

duration: 19min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 04: private Unix socket endpoint Summary

**On macOS and Linux the service now listens on a socket in a 0700 folder of its user, with a lock for the single instance and a peer uid check on both sides; run on Linux, only linted for macOS**

## Performance

- **Duration:** 19 min
- **Started:** 2026-12-22T15:15:30Z
- **Completed:** 2026-12-22T15:34:00Z
- **Tasks:** 2
- **Files modified:** 6

## Accomplishments

- The endpoint is `<user temp>/sucrose-<uid>/<hash>.sock` (`crates/sucrose-ipc/src/unix.rs`): the folder is created 0700, a folder of the user that others can enter is closed again, a link, a file or another user's folder is refused with PermissionDenied naming it, and nothing is created in it.
- `<hash>.lock` decides the single instance (`IpcError::AlreadyRunning`) and lets the next start replace the socket of a crashed service.
- A peer of another uid is dropped inside `accept` (warning, no error); `connect` returns `IpcError::PeerRefused` for a service of another uid.
- Paths over 103 bytes are refused. The Windows named pipe and its DACL are unchanged.
- The `service_endpoint_for` doc comment names the uid on macOS.

## Task Commits

1. **Task 1: the private socket (tracer)** - `f3a62f43` (feat)
2. **Task 2: only the same user** - `41b98737` (feat)

Tracer feedback gate (`end-of-phase`, automated verify only): the Task 1 verify command was run again on the committed tree, exit 0, then Task 2 started.

## What was run

- Both task verify commands of the plan, exit 0. Windows `cargo test -p sucrose-ipc`: 125 + 1 + 10 passed, 0 failed.
- Linux container (rustc 1.100.1), **as root** (`container uid 0`): 138 + 1 + 6 passed; clippy `-D warnings` for Linux, aarch64-apple-darwin and x86_64-apple-darwin.
- Linux container, **not as root** (uid 12345, `setpriv`): the same three test binaries, 138 + 1 + 6 passed. There `a_socket_folder_of_another_owner_is_refused` takes its non-root branch (the rule only); its root branch ran in the root run.
- The unit tests of `unix.rs`, 100 runs as root and 100 as uid 12345: 0 failed.
- One-off check, not committed, as uid 12345 with a root-owned 0777 `/tmp/sucrose-12345`: `Listener::bind` failed with "the socket folder /tmp/sucrose-12345 is not used: it belongs to another user (owner uid 0, mode 777)" and the folder stayed empty.
- Windows: `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check` clean, `cargo test -p sucrose --test portal` 60 passed, Cargo.lock at 976 packages.
- Not run: `cargo test --workspace` (the orchestrator's gate), any macOS code, and a connection between two real users.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The planned socket mode call would have stopped every macOS service**
- **Found during:** Task 1
- **Issue:** the plan sets 0600 with `ListenerOptionsExt::mode`. interprocess 2.4.9 supports it on Linux, Android and FreeBSD only; elsewhere listener creation returns `Unsupported` (`src/os/unix/c_wrappers.rs`, `set_socket_mode`). The Linux container would not have shown it.
- **Fix:** `mode(0o600)` is passed on Linux only, and every Unix sets 0600 with `set_permissions` right after the bind (inside the 0700 folder). The plan's "created with mode 0600" holds on Linux; on macOS the mode is set after creation.
- **Files modified:** crates/sucrose-ipc/src/unix.rs
- **Verification:** container tests (mode 0600) and clippy for both Apple targets; the macOS behavior was read in the locked crate source, not run.
- **Committed in:** `f3a62f43`

**2. [Rule 2 - Missing Critical] The decision was not in docs/DECISIONS.md**
- **Found during:** Task 2
- **Issue:** CLAUDE.md requires decisions to be written down in the same change; 06-CONTEXT D-48 item 1 was recorded in the planning files only, and docs/DECISIONS.md is not in the plan's file list.
- **Fix:** **D-072** appended (D-071 was the last entry).
- **Committed in:** `41b98737`

**Also added (no scope change):** `unix::accept_peer` holds the accept loop (the plan put it in `Listener::accept`), and four tests beyond the plan: a folder open to others is closed again, 8 concurrent starts give one listener, a refused peer does not end `accept`, and a server of another user is refused.

**Total deviations:** 2 auto-fixed (1 Rule 1, 1 Rule 2).
**Impact on plan:** no scope change.

## Issues Encountered

Out of scope, recorded for later rounds:

- **macOS may clean the per-user temp folder.** As far as I know macOS periodically removes files there that were not used for a few days; this was **not verified**. If it happens to a long-running service, the Portal can no longer reach it (socket gone) and a second service can start (lock file gone). Check on a Mac before Round B relies on a long-running service.
- **Linux:** the endpoint name still takes the user name from `USERNAME`/`USER` (the platform has no user identity on Linux), so a service and a Portal with different values do not meet, although the folder is the same (Phase 7).
- Lock files stay: one empty `<hash>.lock` per endpoint name. `cargo test` on a Unix machine leaves them in the user's real `sucrose-<uid>` folder, one per test endpoint.

## Known Stubs

None.

## Names later plans rely on

- Public: `IpcError::PeerRefused { euid: Option<u32> }`. `Listener::bind`, `Listener::accept` and `connect` keep their signatures.
- `crates/sucrose-ipc/src/unix.rs`: `bind_at`, `connect_at`, `accept_peer` (crate); private `socket_file_name`, `lock_file_name`, `check_path_len`, `FolderVerdict`, `folder_verdict`, `peer_allowed`, `peer_euid`, `user_folder`, `socket_path`, `private_dir`, `take_lock`.
- Unix `Listener` fields `_lock` and `uid`; log line "refused a connection from another user".
- Tests: `the_socket_file_name_is_the_endpoint_hash`, `a_folder_verdict_refuses_links_other_owners_and_open_modes`, `the_path_length_limit_is_103_bytes`, `only_the_same_user_is_allowed_as_peer`, and in `tests::sockets`: `a_listener_and_a_client_of_one_user_meet_on_the_private_socket`, `the_socket_folder_is_0700_and_the_socket_0600`, `a_second_private_dir_on_the_same_base_uses_the_existing_folder`, `a_socket_folder_open_to_others_is_closed_again`, `a_second_listener_on_the_same_endpoint_is_already_running`, `concurrent_starts_give_one_listener`, `a_stale_socket_file_is_replaced_by_the_next_listener`, `a_symlinked_socket_folder_is_refused`, `the_peer_of_one_user_is_accepted`, `a_peer_of_another_user_is_dropped_without_ending_accept`, `a_server_of_another_user_is_refused`, `a_socket_folder_of_another_owner_is_refused`, `a_socket_path_longer_than_103_bytes_is_refused`.
- Decision id taken: **D-072**.

## Next Phase Readiness

- **06-08:** the unix tests of sucrose-ipc run on the macOS runners for the first time there. Watch the socket mode (chmod on a socket file), `LOCAL_PEERCRED` on the client side of a connection, and the socket path length under the runner's temp folder (about 93 bytes computed for the tests, limit 103).
- MAC-01 stays partial (Round B completes it).

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

## Self-Check: PASSED

The created file exists and the task commits f3a62f43 and 41b98737 are ancestors of HEAD.

---
phase: 06-m5-macos
plan: 71
subsystem: platform
tags: [macos, rust, local-network, network-framework, tcc, protected-folders, permissions, portal-protocol, gpui]

requires:
  - phase: 06-m5-macos
    provides: "06-61's PortalEvent::Permissions and Platform::has_permissions, 06-62's note button and pane opener, 06-68's SettingsPane panes, 06-58's AWAITING_TRANSLATION, 06-54's d_panes"
provides:
  - "local_net.rs: lan_target, BlockWatch, Sign, Next; os_macos/local_network.rs: one nw_connection and macOS's answer"
  - "Platform::look_at_local_network, PortalEvent::LocalNetworkBlocked and its warning toast, Portal protocol 23"
  - "refused_by_macos and folder_refused; the Library's page of a refused folder; MoveRefusal::Denied and its line; MoveFailure::refused"
  - "SettingsPane::{LocalNetwork, FilesAndFolders}; four Portal texts, English until 06-73 and 06-74"
affects: [06-72, 06-73, 06-74, 06-75]

actuals:
  # chars/4 over the diff of this plan's commits; the files read and the output are not counted.
  tokens: 48000
  tasks: 2
  commits: 4

plan_head_before: 570e8466a485813f1f13f83b4214787b4f4fce67
plan_head_after: b67303d41b549455bbd3b30aa47b80ce245518b2
commits: 4

tech-stack:
  added: []
  patterns:
    - "A rule about an OS's error number is a function of the OS name and the number, handed in where it is used, so every machine tests it"
    - "A look at something the OS hides is keyed by the renderer's pid and dropped when that wallpaper no longer runs"

key-files:
  created:
    - crates/sucrose-platform/src/local_net.rs
    - crates/sucrose-platform/src/os_macos/local_network.rs
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/library_ops.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/toast.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/library/grid.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "The service looks only where the OS asks a person for permissions, so Windows and Linux call nothing and log nothing"
  - "Renderers that start the same address together share one look"
  - "A number a browser would read as an IPv4 address in another form (2130706433, 192.168.1) is not taken for a name without a dot"
  - "The toast has no title: 06-UI-SPEC gives one sentence"

requirements-completed: []

coverage:
  - id: D1
    description: "Only an address of the home network is looked at, once for a start, and a block is believed when it lasts 20 seconds"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/local_net.rs: only_addresses_of_the_home_network_are_looked_at, a_block_is_believed_when_it_lasts; apps/sucrose/src/service.rs#a_blocked_wallpaper_is_told_once_and_to_a_portal_that_comes_later (Linux)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The one connection of Network.framework, and the number of macOS's reason read from the SDK"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_macos/local_network.rs: the_reason_number_is_the_one_of_the_sdk, a_reachable_and_a_closed_port_are_no_block"
        status: unknown
    human_judgment: true
    rationale: "macOS only: compiled and linted here, run first at push 6 (06-72)"
  - id: D3
    description: "A block is one warning toast with Open System Settings (Local Network), also for a Portal that connects later"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs: the_blocked_network_toast_opens_its_pane, a_block_told_with_the_welcome_raises_its_toast_once_the_root_exists; crates/sucrose-ipc/src/portal.rs#the_portal_protocol_version_is_23_because_a_blocked_network_and_a_refused_folder_are_told (Linux)"
        status: pass
    human_judgment: false
  - id: D4
    description: "A library folder macOS keeps from Sucrose has its own page with three buttons"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/lib.rs#only_macos_refuses_a_folder_with_eperm; apps/sucrose-portal/src/library: a_scan_refused_by_macos_is_told_from_a_missing_folder, a_refused_library_folder_has_its_own_page_with_three_buttons; app.rs#the_refused_library_page_opens_files_and_folders (Linux, the rule handed in)"
        status: pass
    human_judgment: true
    rationale: "That macOS answers a refusal with EPERM is Apple's word; no runner refuses a folder"
  - id: D5
    description: "A move into a refused folder is refused with its own line and changes nothing; one that cannot be put back whole keeps the error of today"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/library_ops.rs: a_move_into_a_refused_folder_says_so_and_changes_nothing, a_refused_move_that_cannot_be_put_back_keeps_its_own_words; service.rs#a_move_that_macos_stopped_ends_as_a_refusal_of_the_folder; apps/sucrose-portal/src/settings/general.rs#the_refused_folder_has_its_line_under_the_row (Linux, fakes)"
        status: pass
    human_judgment: false
  - id: D6
    description: "FEATURES and ARCHITECTURE say what is told and what cannot be told"
    verification: []
    human_judgment: true
    rationale: "Text; no program checks it"
  - id: D7
    description: "macOS's own questions about the local network and the folders, a refusal by a person and the way back"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "A hosted image cannot be made to refuse: the rows of 06-72 in 06-REAL-MAC.md (backstop)"

duration: 35min
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 71: The local network and protected folders Summary

**Sucrose now says so when macOS 15 keeps a wallpaper from a device of the home network, or keeps Sucrose from the library folder. No Mac has run any of it.**

## Performance

- **Duration:** about 35 min
- **Started:** 2027-01-01T14:10Z (about)
- **Completed:** 2027-01-01
- **Tasks:** 2 of 2
- **Files:** 16 (2 new)

## Accomplishments

- After a wallpaper with a home network address has started (or failed to), the service opens one TCP connection to that address, sends nothing, and believes "local network denied" only when it still holds 20 s later. Asked on macOS 15 and newer only.
- The Portal shows one warning toast of 12 s with Open System Settings, also when it connects while that wallpaper still runs (protocol 23).
- The Library shows the reason for a refused folder with Reload Library, Open System Settings (Files and Folders) and Change Library Location.
- A move into a refused folder ends as `MoveRefusal::Denied` with its own line; a move stopped half way is put back first.
- FEATURES (three rows) and one paragraph of ARCHITECTURE.

## Task Commits

1. **Task 1** (tracer, TDD): `614c1c7f` (test), `a8d9f2ed` (feat)
2. **Task 2** (TDD): `d0fa2883` (test), `b67303d4` (feat)

**RED:** against stubs, 11 tests of Task 1 and 8 of Task 2 failed at their assertions. `a_refused_move_that_cannot_be_put_back_keeps_its_own_words` and `move_outcomes_and_refusals_keep_their_wire_index` passed at once: they guard what already held. The two macOS tests were not seen failing (no Mac). `a_move_that_macos_stopped_ends_as_a_refusal_of_the_folder` came with the GREEN commit. The GSD RED classifier reads no `cargo test` output and was not run.

Tracer: `human_verify_mode` is `end-of-phase` and the verify is automated only. Task 1's verify was run again on `a8d9f2ed` (exit 0) before Task 2.

## What was run

All on Linux (this container). Nothing ran on a Mac or on Windows.

- `cargo test --workspace --locked` on `b67303d4`: 4914 passed, 0 failed, 97 ignored.
- Lint of all systems (rustfmt, clippy for Linux, both Apple targets and Windows) on `b67303d4`: all `ok`.
- `single.sh`, every package by itself for macOS: no error.
- `Cargo.lock`: 988 packages, unchanged; no `Cargo.toml` changed. Network.framework is linked anew by `sucrose-platform`, so every program that links it does on macOS. Nothing was linked here, and no memory figure was measured.
- The hand-written declarations were compared with the headers and `libnetwork.tbd` of the macOS 11.3 SDK (a public mirror on GitHub, not the runners' SDK): every symbol is exported, and the numbers of the connection states, the path statuses and the reason (3) match. The header parser of the test was run once on that `path.h` and read all three numbers.

### The plan's verify commands

- **Task 1, first command as written:** exit 0.
- **Task 2, first command as written:** exit 0.
- **The two Docker checks:** their cargo commands run natively with stand-ins for the Apple C compilers: exit 0 both, 5 and 1 `Finished` lines, rustc 1.100.1.
- The three greps of each task's acceptance criteria: all at least 1.

## Tests on the hosted Macs that play a home network address

None. As read from the test sources and the workflow, the themes the service plays there name `example.com`, `paveldogreat.github.io`, YouTube or a server on `127.0.0.1`; `themes.rs` creates a `127.0.0.1` theme and does not play it. No test uses the machine's own address or a `.local` name. So no service on a runner opens this connection, and no question of macOS can come from it. The only real connections are those of the unit test, to `127.0.0.1`.

## What push 6 (06-72) has to show

- The code compiles **and links** on the three Macs.
- On each leg: `local_net::connection::tests::the_reason_number_is_the_one_of_the_sdk ... ok` and `local_net::connection::tests::a_reachable_and_a_closed_port_are_no_block ... ok`.
- The other new tests pass there too (`nothing_is_looked_at_outside_macos_and_the_answer_comes_at_once` does not exist on macOS).
- No `local network: blocked=` line in a service log of a runner.

## What to suspect first if it does not

1. **A link error** on a symbol of Network.framework, the two `_nw_parameters_configure_protocol_…` globals first.
2. **The reason-number test fails.** A newer `path.h` is written in a way the parser does not read; the message prints the lines it found.
3. **`a_reachable_and_a_closed_port_are_no_block`, the closed port:** `None` after 5 s would mean Network.framework keeps a refused loopback connection in "preparing"; `Some(Ready)` or `Some(Denied)` would be a wrong constant.
4. **The same test, the open port answers `None`:** the handler was not called (queue, handler or start).
5. **The test process dies in it:** ownership. The connection is released in the "cancelled" call of its own handler, as Apple's C samples do.

## For 06-72

- **Rows for 06-REAL-MAC.md (macOS 15 or newer):**
  - A Url theme of a home network panel, on CEF and on WKWebView: does the question come with the wallpaper, in Sucrose's name, once? Does the service's connection bring a second one?
  - Leave the question open for more than 20 s: does the toast come although nobody answered? (Not known; the wait is for this.)
  - Refuse: does the toast come after about 20 s, also on CEF? Open the Portal later: does it come again? Where does the button lead (`d_panes` saw Privacy & Security)? Allow then: does the panel load, without starting Sucrose again?
  - A device that is off, a wrong address, no network: no toast. A `.local` name and a name without a dot.
  - The library on Documents, Desktop, Downloads, an external disk and a network drive: does macOS ask, and once for the Portal and the service together?
  - Refuse: the Library shows the refused page and the log says `os error 1`. Should it name another number, `refused_by_macos` is the one place to change.
  - Move the library into a refused folder: the line under the row, and the themes stay.
  - Allow, then Reload Library: does it work without starting Sucrose again?
- The usage texts of the folders and the local network are 06-72's.

## Flagged for /gsd-verify-work

- **An engine that could not start is looked at too**, as the plan's "or failed to load" says. Such a wallpaper never opened the address, so on a Mac where nobody answered yet the service's connection could raise macOS's question although no page did.
- **CEF and a page that fails to load:** the look waits for the renderer's `Playing`, which CEF sends from `on_load_end`. CEF's delegate (its current source on GitHub, not the pinned build) calls only `OnLoadError` for a failed navigation; `on_load_end` then comes only if Chromium finishes loading its own error page. That is expected and no runner showed it. Without it a blocked panel on CEF would show no toast.
- A Portal that is open for the editor alone (tray, Customize Wallpaper) shows the toast in its hidden main window.

## Deviations from Plan

**1. [Rule 3] `toast.rs` changed, beside the plan's files.** `show_warning` needs a title and 06-UI-SPEC gives none for this toast; an empty title now leaves it out. `a8d9f2ed`.

**2. [Rule 2] The service looks only where `has_permissions` is true**, so Windows and Linux open and log nothing (D-008). Two renderers of one address share one look. `a8d9f2ed`.

**3. [Rule 2] `lan_target` refuses what the plan did not name:** other spellings of an IPv4 address, `*.localhost`; it takes an IPv4-mapped IPv6 address of a private range. `a8d9f2ed`.

**4. [Rule 3] Beside the plan's names:** `Sign`, `Next`, `SECOND_LOOK`, `LocalNetworkLooks`, `failed_move`, `precheck_with`, `check_with`'s listing parameter, the Library's `NoteButton` event and its test hook `set_refused_rule`.

**5. Tests beyond the list:** the header parser (on every OS), the answer outside macOS, the toast told with the Welcome, the refused page wired in the app, the end of a stopped move. The SDK test also reads the two path statuses. `docs/ARCHITECTURE.md` (CLAUDE.md).

**Total deviations:** 1 file beside the plan, 2 additions for correctness, names and tests. No product behavior beyond the plan.

## Issues Encountered

None that stayed.

## Known Stubs

None. The four texts are English until 06-73 and 06-74; `cargo xtask localize --check` lists them as awaited.

## User Setup Required

None.

## Names later plans rely on

- `sucrose-platform`: `local_net::{lan_target, BlockWatch, Sign, Next, SECOND_LOOK}`, `Platform::look_at_local_network`, `refused_by_macos`, `folder_refused`, `SettingsPane::{LocalNetwork, FilesAndFolders}`
- `sucrose-ipc`: `PortalEvent::LocalNetworkBlocked`, `MoveRefusal::Denied`, `PORTAL_PROTOCOL_VERSION` 23
- Keys: `Portal.Permission.LocalNetwork.Denied`, `Portal.Permission.Folders.{Denied, MoveDenied, Reload}`
- Log lines: `local network: blocked=<bool>`, `macOS didn't let Sucrose open the library folder`, `macOS didn't let Sucrose use the new folder`, `macOS didn't let Sucrose use the picked folder`

## Next

06-72 with push 6. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: `local_net.rs`, `os_macos/local_network.rs` and this summary are there.
- Commits: `614c1c7f`, `a8d9f2ed`, `d0fa2883`, `b67303d4` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` gives no errors (7 deliverables).
- `requirements-completed` stays empty; `STATE.md`, `ROADMAP.md` and `REQUIREMENTS.md` are unchanged; nothing was pushed.

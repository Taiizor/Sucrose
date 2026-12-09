---
phase: 05-m4-product-features
plan: 66
subsystem: service-discord-presence
tags: [discord, rich-presence, ipc-pipe, svc-02, ui-04, other-page, hook-rows]
requires:
  - phase: 05-m4-product-features
    provides: "05-65: Header::set_connected takes a window; the Round D Portal/service key and AWAITING_TRANSLATION conventions"
provides:
  - "discord::{Frame, Presence, presence, DiscordClient, DiscordModule, Timing, ConnectError, unix_now, MODULE, APPLICATION_ID(private), DISCORD_PIPE_BASE, OP_HANDSHAKE, OP_FRAME, OP_CLOSE}"
  - "SettingChange::{DiscordConnect, DiscordRefresh, DiscordDelay} and PortalSettings.{discord_connect, discord_refresh, discord_delay}"
  - "The Hook group on the Other page (Discord, Connection Refresh, Refresh Interval) and the hint key Portal.OtherSettingPage.DiscordHook.Hint"
  - "The service locale set imports the legacy Discord texts (SERVICE target root Locales/Discord, neutral Discord.xaml, prefix Discord.)"
  - "TestService::turn_discord_off and the Discord-off scratch settings of every harness service"
affects: [05-75]
plan_head_before: 3032a9bedb988ae9031f92a3603f118edff0333e
plan_head_after: 0982915e99d0af12c8e7df4a18224cbaf2a53d27
actuals:
  tokens: 35358
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A pipe with no read timeout is owned by a helper thread that does one request and one reply; the module waits for it with a bounded wait and a stop channel (select!), and a slot stays marked busy until its stuck helper returns"
    - "A cadence as data (Timing with a pure next_delay) so a test shrinks it instead of waiting 5 s"
    - "The pipe base comes from the code that builds the client (the module's real bases or a test's own), never from a setting, a flag or the environment"
key-files:
  created:
    - apps/sucrose/src/discord.rs
  modified:
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/Cargo.toml
    - Cargo.lock
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/locales/launcher.*.yml
    - crates/sucrose-ipc/src/portal.rs
    - xtask/src/localize.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "Every pipe is owned by a helper thread that does one request and one reply: on Windows a blocked ReadFile on a synchronous handle also blocks a WriteFile on the same file, so a permanent reader thread beside a writer would deadlock"
  - "A pipe is opened on the module thread (it fails at once when absent) and only an opened pipe gets a helper thread, so a Discord that is not running costs no thread per try"
  - "While connected with Connection Refresh off, the module asks Discord a PING every 30 s, because with no write the close of a Discord would never be noticed"
  - "The module takes no loop timer: its thread keeps its own clock (the plan's reserved timer id 12 stays unused)"
requirements-completed: []
coverage:
  - id: D1
    description: "With Hook.DiscordConnect on, the discord module finds a Discord pipe (Canary on index 3 with 0..2 empty), handshakes, and sends the legacy presence through SET_ACTIVITY; with it off no thread exists"
    requirement: SVC-02
    verification:
      - kind: unit
        ref: "discord::tests::{a_fake_canary_pipe_is_found_and_gets_the_handshake_and_the_activity, the_discord_module_exists_only_while_discord_connect_is_on, the_presence_says_wallpaper_engine_with_a_random_statement_and_never_a_theme_name}"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#the_test_harness_turns_discord_off"
        status: pass
    human_judgment: true
    rationale: "Proved only against a fake pipe server of the test's own; no real Discord was touched (notes 17 and 18), so the real client's reading of the presence (buttons, images) is for the 05-75 eye check with the maintainer"
  - id: D2
    description: "The cadence (first try after 5 s, then every 5 s, every 30 s after a minute), the refresh, a silent pipe that never blocks the stop or the cadence, a Discord that closes, the stop that clears the presence before the close frame"
    requirement: SVC-02
    verification:
      - kind: unit
        ref: "discord::tests::{no_pipe_means_not_running_and_the_next_try_comes_after_5_seconds_then_30, the_first_try_comes_after_the_first_5_second_period, the_refresh_resends_the_presence_every_delay_seconds, a_silent_pipe_never_blocks_the_stop_or_the_cadence, a_discord_that_closes_while_connected_is_tried_again, turning_discord_off_clears_the_presence_before_the_pipe_closes, turning_off_sends_the_close_frame_after_the_null_activity}"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Other page Hook rows (Discord, Connection Refresh, Refresh Interval 60..3600) save through SettingChange::{DiscordConnect, DiscordRefresh, DiscordDelay} under the legacy Hook keys"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "other_hook_rows_save_discord_refresh_and_the_interval; portal::tests::round_d_discord_messages_round_trip; settings_host::tests::discord_changes_clamp_the_interval_and_are_stored_under_the_legacy_hook_keys"
        status: pass
    human_judgment: true
    rationale: "Driven in GPUI test windows only; no Portal run showed the rows on screen (note 3); 05-75 covers them with the maintainer. UI-04 stays partial until Round E"
duration: 22 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 66: Discord Rich Presence and the Hook rows Summary

**Own Discord IPC client over std (helper thread per pipe, bounded waits) that shows the legacy "Wallpaper Engine" presence on any build that answers on discord-ipc-0..9 (Canary included), only while Hook.DiscordConnect is on, plus the Hook rows on the Other page.**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-09T22:07:00Z
- **Completed:** 2026-12-09T22:29:00Z
- **Tasks:** 2
- **Files modified:** 40 (including 25 generated launcher locale files)

## Accomplishments

- `discord.rs`: Discord's IPC frames (little-endian opcode and length, JSON, 64 KiB cap on reads), the legacy presence from the service strings (details, a random one of 49 statements, large image and one of 24 large texts, one of 37 small images and one of 24 small texts, the start time of the service, Browse and Download buttons, status display Details; nothing else, D-34), the connect cadence (5 s first period, 5 s retries, 30 s after a minute), the refresh every `DiscordRefreshDelay` seconds, and a stop that clears the presence and sends the close frame before the pipe goes.
- A silent pipe cannot block anything: each opened pipe is owned by a helper thread, the module waits for it with a bounded wait and a stop channel, and a slot whose helper is stuck stays marked busy so the next try skips it (at most ten such helpers exist).
- `service.rs` follows `Hook.DiscordConnect` and the refresh keys after every event (so a change, a restore and a reset all reach the module) and drops the module, clearing the presence, when the service closes. With the setting off no thread exists and the log says `module off name="discord"` once.
- The legacy Discord texts of the 25 languages are in the service locale set (`cargo xtask localize` with the new SERVICE root and neutral file), so the presence follows the app language as the legacy one did.
- The Other page has the Hook group after Data with Discord, Connection Refresh and Refresh Interval (Seconds) and the hint "Sucrose never shows your theme names on Discord."; three appended setting changes carry them; the service clamps the interval to 60..3600.
- Discord safety: every unit test serves a pipe of its own (interprocess named pipe on Windows, a Unix socket in a per-process scratch folder elsewhere); the harness writes `Hook.DiscordConnect=false` into every scratch settings file; `start_migrated` turns Discord off over IPC as soon as the endpoint answers (well before the 5 s first try). No tool call of this run opened a `discord-ipc-N` pipe.

## Task Commits

1. **Task 1: the Discord module, client, presence, harness pin** - `c8d0ed82` (feat)
2. **Task 2: the Hook rows, the IPC changes, FEATURES and ARCHITECTURE** - `0982915e` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE and ROADMAP.

## Files Created/Modified

- `apps/sucrose/src/discord.rs` - the module, the client, the presence, 11 unit tests with a fake pipe server
- `apps/sucrose/src/service.rs`, `main.rs` - the module follows the Hook section; `mod discord`
- `apps/sucrose/src/settings_host.rs` - validate (clamp), apply, view of the three Discord changes and one test
- `crates/sucrose-ipc/src/portal.rs` - three appended `SettingChange` variants and `PortalSettings` fields, one round-trip test
- `apps/sucrose-portal/src/settings/other.rs`, `i18n.rs`, `locales/sucrose.en.yml` - the Hook group, its keys and one test
- `apps/sucrose/tests/common/mod.rs`, `tests/portal.rs` - the Discord-off pin of the harness and two tests
- `xtask/src/localize.rs`, `apps/sucrose/locales/launcher.*.yml` - the Discord texts in the service locale set (generated)
- `docs/FEATURES.md`, `docs/ARCHITECTURE.md` - the Discord row, the Settings-pages row, the module

## Decisions Made

See key-decisions. No new entry in docs/DECISIONS.md: the plan's decisions (D-34, P5, P6, P7) are already recorded; the 30 s back-off and the PING liveness question are described in FEATURES.

## Deviations from Plan

**Total deviations:** 3 (none a Rule 1-4 fix).

1. **[Plan wording] The TDD red step was not committed separately.** The plan says "tests first"; the module and its eleven tests were written together and committed as one feat commit (no separate `test(05-66)` RED commit, no RED evidence file). The tests did prove their claims at the first full run, but this is not a red-green history.
2. **[Plan wording] Hook row keys.** The plan names the keys `Portal.OtherSettingPage.DiscordRefresh` and `.DiscordDelay`; the legacy keys the rows table already holds are `Portal.OtherSettingPage.DiscordHook.DiscordRefresh` and `.DiscordHook.DiscordDelay`, so those are used (legacy texts, nothing renamed). Also added to REQUIRED_KEYS: `Portal.Area.Hook` and `DiscordHook.Description` (legacy).
3. **[Orchestrator note 15] `AWAITING_TRANSLATION` in xtask/src/localize.rs** got the prefix `Portal.OtherSettingPage.DiscordHook.Hint` (the one new Rust-only key); the Discord service texts and the row titles are legacy keys and come translated.
4. **Additions beyond the plan text (small, in scope):** a PING question every 30 s while connected with the refresh off (otherwise a closed Discord is never noticed without a write); `TestService::turn_discord_off` and the test `the_harness_turns_discord_off_over_ipc` (it proves the IPC path on a harness service, because `start_migrated` itself plays a real wallpaper and was not run); `settings_host::tests::discord_changes_clamp_the_interval_and_are_stored_under_the_legacy_hook_keys`; a line in docs/ARCHITECTURE.md.

## Issues Encountered

None. One compile error in the new harness helper (a missing `mut`) and two clippy `field_reassign_with_default` reports in the new tests were fixed before the commits.

## What was run and what was only read

Run: `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` through `cargo xtask ci` (exit 0, after Task 2's code and before the harness helper of the last commit: 3829 passed, 0 failed, 138 ignored, 87 binaries); after that `clippy -p sucrose --all-targets` clean and `the_test_harness_turns_discord_off` and `the_harness_turns_discord_off_over_ipc` passed. The eleven `discord::tests` ran 20 more times in a loop of `cargo test -p sucrose -- discord::tests` with 0 failures (note 4). The unattended run of the plan's Task 2 verify: debug service on a scratch data folder with `Hook.DiscordConnect=false`, 8 s, log not empty, one `module off name="discord"` line, no `discord connected` line, no Sucrose process left. `cargo xtask localize --check` prints only the 24-language "is missing" reports of the awaiting keys (Round D, as expected).

Only read, not run: the Unix socket arm of `open` and the Unix pipe bases, and the Unix arm of the test fake (code under non-Windows `cfg`; CI builds it on Linux and macOS, not compiled here); `TestService::start_migrated` (ignored tests only; it plays a wallpaper); a real Discord (never touched by design); the Portal window with the Hook rows (no screen capture, note 3).

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model: T-05-137 (the presence holds only the fixed legacy fields; replies are read as data with a 64 KiB cap and never change what is sent), T-05-138 (a test asserts the activity's key set against the legacy set), T-05-139 (one thread, one try every 5 s or 30 s, nothing while the setting is off), T-05-SC (no crate and no new package: `Cargo.lock` gains only the `interprocess` dependency line of the `sucrose` package, a dev-dependency).

## Post-execution notes

- Requirements: this plan marks nothing (`requirements-completed: []`); SVC-02 and UI-04 (partial until Round E) are marked by 05-75.
- Real-Discord acceptance (the presence on a Discord of the maintainer, Canary included) belongs to the 05-75 eye check with the maintainer.
- A helper thread stuck on a pipe that never answers lives until that pipe's peer closes it; at most one per pipe slot (ten per base) can exist, and none is created while the setting is off.

## Names later plans rely on

New, unchanged names (none renamed or moved):

- `discord::DiscordModule` (`new(start)`, `follow(&Hook, quitting)`), `discord::DiscordClient` (`connect(&Receiver<()>)`, `set_activity`, `clear`, `close`, `is_connected`), `discord::Timing` (`Default` is 5 s, 5 s, 60 s, 30 s, 5 s; `next_delay`), `discord::{Presence, presence, Frame, ConnectError, unix_now, MODULE, DISCORD_PIPE_BASE, OP_HANDSHAKE, OP_FRAME, OP_CLOSE}`
- `SettingChange::{DiscordConnect(bool), DiscordRefresh(bool), DiscordDelay(u32)}`, `PortalSettings.{discord_connect, discord_refresh, discord_delay}` (defaults true, true, 60)
- `TestService::turn_discord_off` (apps/sucrose/tests/common/mod.rs)
- Log lines: `discord connected pipe=<n>`, `discord presence sent` (first after a connection at info, refreshes at debug), `discord presence cleared`, `discord disconnected`, `module off name="discord"`
- Portal element selectors: `discord-connect`, `discord-refresh`, `discord-delay`
- Tests: `discord::tests::{the_presence_says_wallpaper_engine_with_a_random_statement_and_never_a_theme_name, the_frames_are_the_discord_ipc_frames, a_fake_canary_pipe_is_found_and_gets_the_handshake_and_the_activity, no_pipe_means_not_running_and_the_next_try_comes_after_5_seconds_then_30, a_discord_that_closes_while_connected_is_tried_again, the_refresh_resends_the_presence_every_delay_seconds, the_discord_module_exists_only_while_discord_connect_is_on, turning_discord_off_clears_the_presence_before_the_pipe_closes, a_silent_pipe_never_blocks_the_stop_or_the_cadence, the_first_try_comes_after_the_first_5_second_period, turning_off_sends_the_close_frame_after_the_null_activity}` (run them 20 times in a loop for the pipe code), `the_test_harness_turns_discord_off`, `the_harness_turns_discord_off_over_ipc` (portal.rs), `other_hook_rows_save_discord_refresh_and_the_interval`, `portal::tests::round_d_discord_messages_round_trip`, `settings_host::tests::discord_changes_clamp_the_interval_and_are_stored_under_the_legacy_hook_keys`
- Locale: SERVICE target roots `Locales/Launcher` and `Locales/Discord`, neutral `Discord.xaml`, prefixes `Launcher.` and `Discord.` (164 keys per language file)

## Self-Check: PASSED

Created and changed files exist; commits `c8d0ed82` and `0982915e` are in HEAD; `grep -c SET_ACTIVITY apps/sucrose/src/discord.rs` is 6; `Cargo.lock` gains one dependency line and no package; the FEATURES sentence, `DiscordConnect` in the harness and `Portal.OtherSettingPage.DiscordHook` in other.rs are present; touched text files are `i/lf w/lf`.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*

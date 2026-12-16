---
phase: quick-261216-mot
plan: 01
subsystem: update
tags: [update, ipc, portal, service]
status: complete
requirements-completed: []
commits: 4
plan_head_before: f981bd27509ed01acfd51cfaf092ea083dbde268
plan_head_after: 49ec86bcf9c4299ba09ce7e4876150ec4139655d
key-files:
  modified:
    - apps/sucrose/src/update.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose-portal/src/dialogs/update.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/main.rs
    - docs/FEATURES.md
actuals:
  tokens: 35000
  tasks: 3
  commits: 4
---

# Quick 261216-mot: one manual update check action sends one request

One tray Check for Updates now makes one request and one check, with or without a Portal open: the service tells the window it raised that it shows the service's check (a Focus on the Update page after the latest state, or Close for an automatic check that already failed), and the open Portal asks only when it knows no running check.

## Maintainer confirmation

The maintainer answered the plan's "Please confirm" list on 2026-12-16: item 1 (an automatic check in Visible mode that fails before the compact window registered: the service sends that window Close instead of the window starting a second manual check) = "Kabul (Onerilen)" (accepted). Item 2 was information only.

## Commits

| Task | Commit | Subject |
|---|---|---|
| 1 | eb4c3569 | fix: the Update window the service starts for its check shows it and asks for no second check |
| 2 | 8b5c9d1a | fix: the open Portal shows the service's own update check without asking for a second one |
| 1 (follow-up) | de9d4be0 | fix: after_welcome builds on follow_up so the helper stays used outside tests |
| 3 | 49ec86bc | docs: one manual update check action sends one request |

## What changed

- `LatestState::after_welcome(started_for_check)` (apps/sucrose/src/update.rs): empty without a state; the state alone for another Portal; state then Focus{Update} for the window the service started; Close alone for that window when the state is an automatic failure. Built on `follow_up`.
- service.rs, `PortalAdmission::Register` arm: sends `after_welcome(update_window_pid == Some(pid))` before `portals.deliver_held` (closes path 4: a held Focus before any state).
- Compact window (dialogs/update.rs): keeps the latest finished state while it waits (`kept`); a Focus with page Update (`shown_for_service_check`) stops waiting and shows it; a Focus without a page changes nothing; a window started by hand still asks once after RUNNING_STATE_WAIT.
- Open Portal (app.rs): the Focus on the Update page sends CheckForUpdates only when `update::service_check_runs(cx)` is false; the Welcome calls `update::forget_state(cx)`.
- FEATURES.md Updates row: states the rule in three places; status stays done.
- Unchanged: UpdateModule::start guard, crates/sucrose-ipc, all manifests and Cargo.lock (checked with git diff against the base).

## RED and GREEN

- RED, window: target/vlog/261216-mot-red-window.log, test update_window_started_for_a_check_shows_its_end_and_asks_for_none FAILED on HEAD (stage stayed Checking). GREEN: target/vlog/261216-mot-green-window.log, 15 passed.
- RED, Portal: target/vlog/261216-mot-red-portal.log, update_focus_for_the_services_own_check_asks_for_none FAILED with 1 request instead of 0; the other three passed on HEAD. GREEN: target/vlog/261216-mot-green-portal.log, 4 passed.
- Service: target/vlog/261216-mot-green-update.log, 35 passed (the new the_update_window_the_service_started_is_told_it_shows_the_check and the switched a_portal_that_connects_during_a_check_gets_the_running_state included).

## Gates (run)

- cargo fmt --all -- --check: clean.
- cargo clippy --workspace --all-targets -- -D warnings: clean (target/vlog/261216-mot-clippy.log). The first run failed with dead_code on `follow_up` (it was used only by tests after the registration change); `after_welcome` now builds on it (commit de9d4be0).
- cargo test -p sucrose -j 4 --no-fail-fast: all passed except a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once (the known load-sensitive 1.5 s exit-bound test: [1539] browser exit); re-run alone it passed (target/vlog/261216-mot-rerun-webview2.log).
- cargo test -p sucrose-portal -j 4 --no-fail-fast: 924 passed, 0 failed.
- Not run: ignored desktop tests (including the_update_window_ends_with_sucrose_when_the_setup_asks_it_to_close, whose premise, a hand-started window asks, holds and is covered by the Portal tests); no app, Portal, Update window or tray was started; no screen capture, no input, nothing under %APPDATA%, the registry or the network. The loop of 20 test-binary runs is not applicable: no COM/shell/registry/process FFI was added.
- The new behaviour is proven by unit tests at both places that sent twice; it was not observed in a real run (the next Sandbox update run's logs should show one "update check started" per click).

## Deviations from Plan

- [Rule 3 - Blocking] clippy dead_code on `LatestState::follow_up` after the registration stopped using it; fixed in a separate commit de9d4be0 by building `after_welcome` on `follow_up` as the plan's text intended. The plan counted two fix commits and one docs commit; there are three fix commits and one docs commit.

## Names later plans rely on

- `LatestState::after_welcome(&self, started_for_check: bool) -> Vec<PortalEvent>` (sucrose, update.rs).
- `dialogs::update::service_check_runs(cx: &App) -> bool` and `dialogs::update::forget_state(cx: &mut App)` (sucrose-portal).
- Private: `UpdateDialog::shown_for_service_check`, field `kept`.
- No rename; no new IPC event, field or protocol version.

## Open findings (out of scope, not fixed)

- A tray Check for Updates within 10 s of a Portal start shows no dialog: show_update_window's spawn_pending branch logs "the Update window is wanted while the Portal starts, ignored", and a main Portal that then registers gets the running state but no Focus, although the function's doc comment says a starting Portal shows it.

## Threat flags

None: no new endpoint, auth path or file access. T-mot-01 and T-mot-02 mitigations are the tests named in the plan.

## Known Stubs

None.

## Self-Check: PASSED

Commits eb4c3569, 8b5c9d1a, de9d4be0, 49ec86bc are ancestors of HEAD; the six files exist; nothing pushed; STATE.md, ROADMAP.md and BATCH.json untouched by this task.

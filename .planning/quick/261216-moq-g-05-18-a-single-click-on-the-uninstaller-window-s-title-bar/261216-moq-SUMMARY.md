---
phase: quick-261216-moq
plan: 01
status: complete
subsystem: sucrose-setup
tags: [setup, uninstaller, title-bar, gpui, G-05-18]
requirements-completed: []
key-files:
  modified:
    - apps/sucrose-setup/src/ui/mod.rs
    - apps/sucrose-setup/src/ui/uninstall.rs
    - docs/GPUI.md
metrics:
  completed: 2026-12-16
actuals:
  tokens: 9000
  tasks: 3
  commits: 3
plan_head_before: fbde46f82cecfefc21af5464dbdb9c7ca0364716
plan_head_after: d71c1c1567f582b3c05bc706a997e2d5e9111f34
---

# Quick 261216-moq: one click on the setup and uninstaller title-bar close marks

Status: complete. G-05-18 is resolved after the maintainer's one-click check on the desktop.

## Commits

- b92661d7 fix(quick-261216-moq): one click on the setup and uninstaller title-bar close marks closes the window
- 2cedd725 docs(quick-261216-moq): record the title-bar close mark cause, fix and test
- d71c1c15 docs(quick-261216-moq): resolve G-05-18 after the maintainer's one-click check

## What changed

- `title_close_mark(selector, on_click)` in apps/sucrose-setup/src/ui/mod.rs: the same ghost small close `Button` (same ids and debug selectors), inside a `div` whose left mouse down calls `window.prevent_default()` and `cx.stop_propagation()`. `SetupWindow::title_bar` and `UninstallDialog::title_bar` use it; their listeners still go through `may_close`.
- Tests: `setup_title_close_mark_closes_on_one_click` (ui/mod.rs) and `uninstall_title_close_mark_closes_on_one_click` (ui/uninstall.rs; Question page closes on press and release, Removing page stays open and still stops the press). Shared helpers `press_left` / `release_left` in `ui::tests` send the events with `Window::dispatch_event` and return `(propagate, default_prevented)`.
- docs/GPUI.md: the window-buttons bullet no longer lists the setup mark as an open finding; it records G-05-18, `title_close_mark` and the test technique.

## RED and GREEN

- RED (target/vlog/261216-moq-red.txt): both new tests FAILED on the assertion "the press on the close mark is stopped (G-05-18) ..." before the helper existed.
- GREEN (target/vlog/261216-moq-green.txt): both pass (2 passed) with `title_close_mark`.

## Gates run

- `cargo test -p sucrose-setup -j 4 --no-fail-fast` (target/vlog/261216-moq-setup-tests.txt): every binary 0 failed (55 lib tests passed).
- `cargo fmt --all -- --check`: clean. `cargo clippy --workspace --all-targets -- -D warnings`: clean (Windows toolchain only; no cfg arm added, so Linux/macOS compile the same code).
- Cargo.toml, Cargo.lock, apps/sucrose-setup/Cargo.toml unchanged against the base commit.
- target/debug/sucrose-setup.exe rebuilt from the fix (PE32+ x86-64), newer than the source.
- Not run: the workspace-wide `cargo test` (the orchestrator's gate), the Windows non-client path itself. Only read: gpui-pre-windows `handle_nc_mouse_down_msg` and the pinned gpui sources; the test proves the dispatch result it reads, not the Windows message loop.

## Task 3 run record (coordinator, 2026-12-16)

- Started `target/debug/sucrose-setup.exe --uninstall` (no other argument) at 14:34:03Z with a scratch SUCROSE_DATA_DIR under target/; PID 32308. The exe was built after commit b92661d7. Language tr.
- Setup log: "uninstall mode args=--uninstall", "uninstall not installed", "uninstall window starts page=NotInstalled", "uninstall page=NotInstalled" (plus GPU and font lines). The page was NotInstalled, so nothing could be removed.
- The maintainer clicked the X of the "Sucrose Undo" window once. Answer, verbatim: "Geçti" (passed: the window closed on one click).
- O3: tasklist for PID 32308 showed no process right after the answer; the shell task ended with exit code 0. Nothing was killed.
- Not clicked on the desktop: the Question page itself (the Sandbox showed the bug there; the title bar is the same on every page).
- 05-UAT.md: only the G-05-18 block changed (status resolved, resolved_by 261216-moq-PLAN.md, resolved_at 2026-12-16, root_cause, artifacts, debug_session). Gates: the block reads status resolved (1), resolved_by present (1), everything before the block is identical to the base commit.

## Task 3 precondition (read-only, done)

- `Test-Path %LOCALAPPDATA%\Sucrose\App\files.json` printed False, so the uninstaller opens on the not-installed page.
- No sucrose-setup.exe process running; the binary is PE32+ x86-64; `git status --porcelain -- apps docs` empty.

## Deviations from Plan

- The tests count windows through `window.cx.windows().len()` (not `window.update`), because `window.update` panics once the window is gone. No other deviation; the structure of the plan's GREEN step (div with the stopping listener around the Button) was enough, so the Portal-style fallback was not needed.

## Notes

- Test 17's earlier pass (setup window mark, same code) is not explained by the code; the fast-double-press reading is the only candidate.
- No stubs, no new threat surface, no new public names beyond `pub(crate) fn title_close_mark` and the test helpers `ui::tests::press_left` / `release_left`.
- Out of scope: none found.

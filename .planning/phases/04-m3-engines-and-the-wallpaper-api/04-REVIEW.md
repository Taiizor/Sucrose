---
phase: 04-m3-engines-and-the-wallpaper-api
reviewed: 2026-12-02T14:45:00Z
depth: standard
files_reviewed: 13
files_reviewed_list:
  - apps/sucrose-portal/src/app/editor.rs
  - apps/sucrose/src/render.rs
  - crates/sucrose-engine-webview2/src/engine.rs
  - crates/sucrose-engine-webview2/src/host.rs
  - crates/sucrose-engine/src/engine.rs
  - crates/sucrose-platform/src/input.rs
  - crates/sucrose-platform/src/lib.rs
  - crates/sucrose-platform/src/os_linux.rs
  - crates/sucrose-platform/src/os_macos.rs
  - crates/sucrose-platform/src/os_windows.rs
  - crates/sucrose-platform/src/os_windows/press.rs
  - crates/sucrose-platform/src/os_windows/surface.rs
  - crates/sucrose-platform/src/unsupported.rs
findings:
  critical: 0
  warning: 0
  info: 2
  total: 2
  necessity: 0
status: issues_found
---

# Phase 4: Code Review Report

**Reviewed:** 2026-12-02T14:45:00Z
**Depth:** standard
**Files Reviewed:** 13
**Status:** issues_found

## Summary

Incremental re-review of the four debug-session fixes since c7a5b6f3 (D13 shell-press wait, D14 PressGate, D15 KeyboardBack and focus_page, place_client for the editor window). The changes were traced end to end: render.rs event path (gate, wait, post, keyboard back), the WebView2 queue and pump (Focus ordered behind the posted release, skipped while Heavy-held), the Win32 calls in press.rs and os_windows.rs, and the non-Windows stubs. No defect a user can hit was found.

Checked and sound:
- Every new `unsafe` block sits in sucrose-platform or sucrose-engine-webview2 and has a `// SAFETY:` comment; the out pointers are live locals and the handles are only passed by value.
- PressGate pairs presses and releases per button. With InputDesktop off nothing is hit-tested and the legacy behaviour is kept. A kept-back press clears on its release or on the next press of the same button.
- KeyboardBack notes the press only for the primary button (swapped buttons followed) and only when the shell took it. It returns the focus request only for a posted release, so it queues behind the release in the WebView2 queue (the new webview2 test shows the order).
- The wait is bounded by SHELL_PRESS_LIMIT (50 ms) even when the shell hangs, and it dispatches only sent messages (`PM_QS_SENDMESSAGE | PM_NOREMOVE`), so event order is kept.
- `place_client` checks the window's thread before any call, measures the frame instead of assuming it, saturates its arithmetic, and a dead handle ends as `Failed`, which the editor logs. Non-Windows returns `Unsupported`, which the editor ignores.
- The new `primary_button` and `press_lands_on_desktop` are re-exported by both os_linux.rs and os_macos.rs, so the diff adds no new item with the known AppProcess re-export gap (deferred-items.md).
- No ledger item was made worse. WR-14 (a full command queue drops commands) now also covers `Command::Focus`, but the effect is one missed keyboard hand-back, so it is not re-reported.

Two test-shape remarks follow.

## Info

### IN-51: Wall-clock bounds in two press.rs tests can fail under load

**File:** `crates/sucrose-platform/src/os_windows/press.rs:412` and `:458`
**Issue:** `a_wait_that_never_sees_the_press_ends_at_its_limit` asserts `took < limit + 100 ms`, and `a_press_over_a_window_of_another_thread_is_not_waited_for` asserts `took < 100 ms`. Both measure real elapsed time on a machine where `cargo test --workspace` runs many window tests in parallel, so a descheduled thread can fail them without any defect. The first one also tests the property the code gives only loosely: `thread::sleep` can overshoot by one timer tick.
**Fix:** Assert the logic instead of the clock. For the first, check `!read` and `waited >= limit` (already there) and drop the upper bound, or give it a generous margin such as 1 s. For the second, `seen == ShellPress::NotShared` already proves nothing was waited for; drop the 100 ms check or raise it to the `limit` passed (200 ms) times a few.

### IN-52: A forwarded press under InputDesktop is hit-tested twice

**File:** `apps/sucrose/src/render.rs:492` and `crates/sucrose-platform/src/os_windows/press.rs:80`
**Issue:** With InputDesktop on, `press_lands_on_desktop(at)` calls `WindowFromPoint` for the gate, and `wait_for_shell_press` then calls `WindowFromPoint` again for the same press (`press_goes_to_shell`). The two answers are taken a few hundred microseconds apart and use different rules (root class against thread id), so a window that appears or closes between them can send a press that the gate called a desktop press down the `NotShared` path (posted at once, the race D13 fixes comes back for that click). The window is small and the result is one duplicated press at most, so it is not a warning.
**Fix:** Not required. If it is ever touched, hit-test once in the renderer, pass the target window to both rules, or let `press_goes_to_shell` take the window the gate found.

---

_Reviewed: 2026-12-02T14:45:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

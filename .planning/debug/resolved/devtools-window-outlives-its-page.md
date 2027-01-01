---
status: resolved
trigger: "open_devtools_reaches_the_web_renderer failed on macos-26-intel in CI run 53119116036 (push 4 of Round D, 06-66-SUMMARY): a CEF renderer with DevTools open ended with SIGSEGV"
created: 2027-01-01T11:30:00.000Z
updated: 2027-01-01T13:40:16.000Z
---

## Current Focus

bug_class: Mandelbug (1 of 14 closes with DevTools open in the runs at hand), forced by the order of two tasks of Chromium
hypothesis: CONFIRMED from the crash report and the sources: CEF's OnBeforeClose is no sign that the DevTools window is gone
test: done, run 53134326449 (1161f1a3), all ten jobs green
expecting: n/a
next_action: none

## Symptoms

expected: DevTools, the browser and the renderer end in this order, with exit code 0
actual: "DevTools closed elapsed_ms=140", "the CEF browser closed elapsed_ms=151", then signal 11 (SIGSEGV)
errors: EXC_BAD_ACCESS, general protection, rdi 0xefefefefefefefef (the pattern PartitionAlloc writes over freed memory that is still pointed at)
reproduction: close a CEF wallpaper on a Mac while its DevTools window is open; rare
started: known since run 51877372415 (every macOS leg then); 06-48 made the close wait for OnBeforeClose of each DevTools browser

## Eliminated

- hypothesis: the mouse of 06-65 and 06-66 keeps something of CEF alive
  evidence: the crashing thread is inside CefShutdown, below Chromium's own profile teardown, and no frame of it is Sucrose's except close()

## Evidence

- checked: the crash report with CEF's published symbols (macosx64_release_symbols of 156.0.31+ge603d97, UUID 4C4C44A5-5555-3144-A125-303C4710B669)
  found: CefShutdown > BrowserProcessImpl::StartTearDown > ~ProfileManager > ~ProfileImpl > BrowserManagerService::Shutdown > ~BrowserAndSubscriptions > Browser::~Browser > ~BrowserWindowFeatures > ~TabDragServiceImpl > the bad read
  implication: a Browser of Chrome, which only the DevTools window has (the wallpaper is an Alloy browser), was still there at the shutdown
- checked: ChromeBrowserHostImpl::OnWebContentsDestroyed (CEF e603d97), NativeWidgetNSWindowBridge::CloseWindow, BrowserWidget::OnNativeWidgetDestroyed (Chromium 156.0.8078.100)
  found: OnBeforeClose comes from a task posted when the page is destroyed; the window is closed by another posted task, and the Browser is deleted inside it
  implication: between the two CEF says closed and the Browser lives; on Windows HWNDMessageHandler::Close posts the same way
- checked: the 14 closes with DevTools open in the logs of runs 52053885639 to 53119116036
  found: the browser closed 9 to 332 ms after DevTools; 11 ms in the crash, which is one turn of the close loop (10 ms)
  implication: a short gap is needed and does not always crash, as for two tasks in a race

## Resolution

root_cause: CefHost::close took OnBeforeClose of a DevTools browser as the end of its window. The window, and with it Chrome's Browser, goes in a task of its own, and CefShutdown could come before that task.
fix: e6a7518e. A DevTools window stays on the list until its page and its window are gone (devtools_open, DevToolsWindows, WindowEnd: NSWindowWillCloseNotification on macOS, IsWindow on Windows). The limits of the close loop are as before.
verification: the unit test a_devtools_window_is_open_until_its_page_and_its_window_are_gone; clippy for macOS and Windows. Run 53134326449: no crash report on the three macOS legs, and each of their renderer logs has the line "the page of DevTools is gone, its window still closes"; the window went 147, 69 and 36 ms after the page. So the state that crashed comes at every such close, and the time the wallpaper browser takes had covered it until then.
files_changed: [crates/sucrose-engine-cef/src/browser.rs, crates/sucrose-engine-cef/src/browser/window_mac.rs, crates/sucrose-engine-cef/src/browser/window_win.rs, crates/sucrose-engine-cef/Cargo.toml, Cargo.lock]

---
paths:
  - "crates/sucrose-platform/**"
  - "crates/sucrose-sysinfo/**"
  - "crates/sucrose-engine*/**"
---

# Platform and FFI crates

- These are the only crates where `unsafe` is allowed (D-011): `sucrose-platform`, the `sucrose-engine*` crates and, from D-039, the system data provider crate `sucrose-sysinfo`. Every `unsafe` block gets a `// SAFETY:` comment stating the invariant the caller upholds. Wrap raw APIs in small safe functions and keep the unsafe surface minimal.
- Use the `windows` crate for Win32/COM/WinRT; do not hand-write declarations it already provides.
- COM: a thread that makes COM objects enters an apartment itself (`CoInitializeEx`, paired with `CoUninitialize` after its last COM object is released; an STA caller keeps its apartment on `RPC_E_CHANGED_MODE`) for as long as it holds them. Never lean on the implicit MTA another thread keeps alive: that thread's `CoUninitialize` ends the apartment under you (access violation or hang). WMI reads go through `sucrose-sysinfo`'s `wmi_info::query::rows`.
- Engine libraries are bundled from `cargo xtask fetch-engines` (D-028). libmpv and libVLC are loaded at runtime with `libloading` and never linked at build time (D-013). CEF's `libcef.dll` is a delay-loaded import, so only a process that calls CEF maps it (D-036). The WebView2 loader is linked statically (D-013). A missing or unloadable library is a normal state: report it with a repair hint, don't panic.
- On macOS the engine libraries have other forms. libmpv and libVLC are dylibs in the `mpv` and `vlc` folder beside the program, or in `Contents/Frameworks` of `Sucrose.app`, never from `PATH` or an installed app. CEF's `Chromium Embedded Framework.framework` is loaded by path, with its Mach-O header read first, so a framework without code for this Mac is reported, not loaded. WKWebView and AVFoundation are system frameworks and always there.
- AppKit, WebKit and AVFoundation objects live on the main thread, and a stop that waits for the main thread (libVLC's) runs on a helper thread beside a turning run loop (D-047).
- Every OS feature is exposed through the `Platform` trait and reported in `Capabilities`. Implement Windows first, but keep macOS and Linux compiling (stubs returning "unsupported" are fine).
- Desktop attachment on Windows must handle the Windows 11 24H2 Progman/WorkerW hierarchy, explorer.exe restarts (`TaskbarCreated`), monitor and DPI changes.
- When porting from Skylark.Wing, port only the behavior Sucrose uses (`docs/PORTING.md`) and record OS quirks in `docs/FEATURES.md`.
- A function that Apple does not document is looked up at run time, stands in one file, has a written answer for when it is missing, and needs the maintainer's word before it is used (D-64 (2), D-65 (2)). These are all of them, and macOS's own media functions run in perl's process only (D-43):
  - `TCCAccessPreflight`, `TCCAccessRequest` (`sucrose-platform/src/os_macos/permission.rs`): without them one line names the missing one, nothing is known about the Mac's sound, and the tap is built, so macOS asks by itself.
  - `responsibility_get_pid_responsible_for_pid` (`sucrose-platform/src/os_macos/responsible.rs`): without it nobody is named; `audio::is_own` still counts a WebKit process as Sucrose's own.
  - the TCP table `net.inet.tcp.pcblist_n` (`sucrose-sysinfo/src/process_watch.rs`): a layout it does not know is "not known", and the Remote rule goes by its list alone.
  - WebKit's `_simulateMouseMove:` (`sucrose-engine-webkit/src/host/macos.rs`): without it a page feels no hover, said once in the log; clicks, drags and the wheel go on.
  - WebKit's `_setScreenCaptureEnabled:` and `_setMediaDevicesEnabled:` (same file): without the first, the second closes the screen together with the microphone and the camera; without both, the delegate and the page script hold.
  - WebKit's delegate method `_webView:requestDisplayCapturePermissionForOrigin:initiatedByFrame:withSystemAudio:decisionHandler:` (same file): WebKit looks for it by name; where it does not, the switch and the script hold.
- A public C function without a crate is declared by hand (the five of Accessibility, D-65 (10); Network.framework in `local_network.rs`).
- macOS permissions are read and asked for through `sucrose-platform`'s `permission.rs`, by the service; a web page's microphone and camera are asked for by the process that shows it (D-093). Nothing a person types, hears or shows is logged.

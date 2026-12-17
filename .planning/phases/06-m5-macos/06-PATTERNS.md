# Phase 6: M5 - macOS - Pattern Map (Round A, the tracer)

**Mapped:** 2026-12-17
**Files analyzed:** 17 (Round A) plus later-round pointers
**Analogs found:** 15 / 17 (two have no in-repo analog)

All paths are repository-relative and git-tracked. Line numbers come from the working tree at the time of mapping; re-check before quoting.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `.github/workflows/macos-probe.yml` (new) | CI workflow | batch | `.github/workflows/rust.yml` | role-match |
| `.github/workflows/rust.yml` (mod: deployment target 14.2, two Intel legs, D-40) | CI workflow | batch | itself (`check` matrix, last two steps) | exact |
| `xtask/engines.toml` (mod: `os` dimension, libmpv macOS rows) | config | transform | itself (libmpv rows) | exact |
| `xtask/src/fetch_engines.rs` (mod: `os` in `Pin`, `ARCHES`, `triple`, `host_arch`, destinations) | utility (xtask) | file-I/O | itself (`Pin`, `parse_manifest`, `triple`) | exact |
| `xtask/src/bindgen_mpv.rs` (mod: render.h, render_gl.h, macOS target) | utility (xtask) | transform | itself | exact |
| `crates/sucrose-engine-mpv/src/sys.rs` (regenerated) | generated bindings | n/a | itself (do not hand-edit) | exact |
| `crates/sucrose-platform/src/os_macos.rs` (mod) + `os_macos/{event_loop,surface,display}.rs` (new) | platform impl | event-driven | `os_windows.rs` + `os_windows/{event_loop,surface,display}.rs` | exact (trait seam) |
| `crates/sucrose-platform/Cargo.toml` (mod: `[target.'cfg(target_os = "macos")'.dependencies]`) | config | n/a | its `[target.'cfg(windows)'.dependencies]` table (line 20) | exact |
| `crates/sucrose-platform/tests/display.rs` (mod: macOS cases) | test | request-response | itself | exact |
| `crates/sucrose-ipc/src/lib.rs` (mod: private socket dir, 0600, peer-uid check) | service/IPC | request-response | itself (`socket_name`, `Listener::bind`, `restrict_to_owner`, `peer_pid`) | exact |
| `crates/sucrose-engine-mpv/src/player.rs` + new `macos/` render-API player | engine | streaming | `player.rs` `open_source` (Windows `wid` path) | role-match |
| `crates/sucrose-engine-mpv/src/loader.rs` (mod: dylib search, rpath) | utility | file-I/O | itself (`LIBRARY_NAMES`, `open`) | exact |
| macOS Video fixture route (`xtask/src/synth_library.rs` / `media.rs`, `apps/sucrose/tests/common/mod.rs::tone_video_file`) | test fixture | file-I/O | `tone_video_file`, `h264_video_file` | exact |
| `apps/sucrose/tests/macos_tracer.rs` (new, end-to-end) | test | request-response | `apps/sucrose/tests/engines.rs` + `common/mod.rs` | role-match |
| `docs/DECISIONS.md`, `docs/FEATURES.md` | docs | n/a | existing entries and the libmpv rows | exact |
| Swift probe (inside `macos-probe.yml`) | CI script | batch | RESEARCH "Probe workflow skeleton" (line 646) | no repo analog |
| Core Foundation / AppKit calls (objc2) | FFI | event-driven | none in `sucrose-platform` yet | no analog (use RESEARCH Code Examples line 582) |

## Pattern Assignments

### `crates/sucrose-platform/src/os_macos.rs` and `os_macos/*` (platform, event-driven)

**Analog:** `crates/sucrose-platform/src/os_windows.rs` (module layout, `Current`, `Platform` impl) and `os_windows/{event_loop,surface,display}.rs`. Signatures to keep come from `crates/sucrose-platform/src/unsupported.rs`.

**Today's stub** (`os_macos.rs` 1-31): it re-exports the unsupported types and reports `autostart`, `recycle_bin`, `system_window_buttons`. Round A replaces only `DesktopSurface`, `EventLoop`, `LoopProxy`, `LoopTimers` (and `LoopSignals` as a no-op that returns false) and adds `user_key` and `monitors`. Everything else stays re-exported from `unsupported`.

```rust
pub use crate::unsupported::{
    AppProcess, DesktopSurface, EventLoop, LoopProxy, LoopSignals, LoopTimers, RendererJob, Tray,
};
```
After the split, `DesktopSurface`, `EventLoop`, `LoopProxy`, `LoopTimers` come from `mod event_loop; mod surface;` (the way `os_windows.rs` does `pub use surface::DesktopSurface;`, `pub use tray::Tray;`). Remove them from the `unsupported` re-export list.

**Platform trait items to implement** (`lib.rs` 701-717): `user_key` (default `Err(PlatformError::Unsupported("user identity"))`) and `monitors` (default `Vec::new()`). Windows counterpart (`os_windows.rs` 139-161):
```rust
fn user_key(&self) -> Result<String, PlatformError> { current_user_sid() }
fn monitors(&self) -> Vec<MonitorInfo> { display::monitors() }
```
macOS: `user_key` = the numeric uid as text (RESEARCH IPC section); `monitors` = `os_macos/display.rs`.

**Capabilities** (`os_windows.rs` 112-137 is the full literal). For Round A set only `desktop_wallpaper: true` on top of the stub's three flags, keep `..Capabilities::default()`. The service tests gate on it (`apps/sucrose/tests/common/mod.rs::service_runs` reads `capabilities().desktop_wallpaper`), so flipping it is what lets the tracer run.

**Seam signatures to match exactly** (`unsupported.rs`):
- `DesktopSurface::attach(rect: RectPx) -> Result<Self, PlatformError>`, `native_handle(&self) -> u64`, `set_rect(&self, rect) -> Result<Placement, PlatformError>`, `hold_frame/raise_held_frame/release_frame/holds_frame/destroyed_externally`, `has_keyboard_focus`, `wait_for_shell_press` (lines 21-79). Keep an explicit `impl Drop` (comment at 23-28 explains why).
- `EventLoop::new() -> Result<Self, PlatformError>`, `proxy() -> LoopProxy`, `run(self, handler: impl FnMut(LoopEvent) -> Flow) -> LoopEnd`, `timers() -> LoopTimers`, `signals() -> LoopSignals`, `register_raw_input(mouse, keyboard)` (lines 82-113).
- `LoopTimers::set(&self, id: u32, ms: u32)` / `kill(&self, id: u32)`; `LoopProxy::wake()` / `quit()` (lines 147-182). `LoopProxy` and `LoopTimers` are `Clone` and cross threads.

**Attach/set_rect behavior to copy** (`os_windows/surface.rs` 985-1060): `attach(rect)` takes physical pixels of the virtual desktop and returns the surface; `set_rect` moves it without recreating, returns the real `Placement`, errors use `PlatformError::Failed { context: "...", message }`:
```rust
Err(PlatformError::Failed {
    context: "attach the desktop surface",
    message: reason,
})
```
macOS differences from RESEARCH Pattern 1: borderless `NSWindow` per `NSScreen`, level below desktop icons (the probe decides the exact level, RESEARCH Pitfall 2), `canJoinAllSpaces | stationary | ignoresCycle`, `ignoresMouseEvents`; convert `RectPx` through the screen frame and `backingScaleFactor`; `native_handle()` returns the content `NSView` pointer as `u64`. No retry loop: macOS has no shell to wait for (the Windows `ATTACH_TIMEOUT` loop does not carry over). Must run on the main thread; the renderer already builds its loop on the main thread (`apps/sucrose/src/render.rs:169` `EventLoop::new()`, `:170` `DesktopSurface::attach(rect)`).

**Monitors** (`os_windows/display.rs` 61-76): returns `Vec<MonitorInfo>`, primary first, then `attach_display_ids(found, &display_targets())` fills stable ids. `MonitorInfo` (`geometry.rs` 58-80) has `id, device_path, edid, friendly, rect, work, dpi, primary`; `stable_id()` falls back to `id`. macOS: `id` = a name such as `DISPLAY<n>` from `CGDirectDisplayID` order, `device_path` = `CGDisplayCreateUUIDFromDisplayID` text (the stable id, RESEARCH Recommended Structure), `dpi = 96 * backingScaleFactor`, rect in physical pixels (`frame * scale`). Reuse `crate::{attach_display_ids, RectPx, MonitorInfo}` helpers; pure conversions (points to pixels, UUID to id, sort primary first) go in functions that unit-test on every OS, like `display.rs`'s `rect_px`.

**unsafe rule** (`.claude/rules/platform-ffi.md`, every Windows block): each block has a `// SAFETY:` comment, e.g.
```rust
// SAFETY: read-only query on a window handle owned by this thread.
let parent = unsafe { GetAncestor(self.hwnd, GA_PARENT) };
```
Prefer objc2's safe `MainThreadMarker` APIs; only the C calls (`CGDisplay*`, `dlsym`) need `unsafe`.

**Cargo.toml:** copy the shape of the `[target.'cfg(windows)'.dependencies]` table (`crates/sucrose-platform/Cargo.toml` line 20) as `[target.'cfg(target_os = "macos")'.dependencies]` with objc2 0.6.5, objc2-app-kit 0.3.2, objc2-foundation 0.3.2, objc2-core-graphics 0.3.2, dispatch2 0.3.1 (versions already in `Cargo.lock`, RESEARCH "Cargo.lock duplicates"). Add them in the workspace manifest the way the existing `windows` dependency is declared, and re-run `cargo deny` (rust.yml has a `deny` job).

**Tests:** `crates/sucrose-platform/tests/display.rs` is the home for monitor tests; keep OS-neutral tests of the pure conversion functions in the module (`#[cfg(test)]`), and gate real-AppKit tests on `target_os = "macos"`.

---

### `crates/sucrose-ipc/src/lib.rs` (service, request-response)

**Analog:** the same file; the Windows branch is the pattern, macOS gets the non-Windows branch hardened.

**Endpoint naming** (lines ~100-135): `endpoint_name_for(user_key, data_dir_override)` appends the FNV-1a hash of the data folder (16 hex digits) so the name stays short and never carries the path. Keep it; the macOS `user_key` (uid) flows in through `service_endpoint_for`.

**Socket name today** (non-Windows falls to `$TMPDIR/<endpoint>.sock`):
```rust
fn socket_name(endpoint: &str) -> io::Result<Name<'static>> {
    if GenericNamespaced::is_supported() {
        endpoint.to_owned().to_ns_name::<GenericNamespaced>()
    } else {
        std::env::temp_dir().join(format!("{endpoint}.sock")).to_fs_name::<GenericFilePath>()
    }
}
```
Round A change: on macOS put the socket in a per-user folder created 0700 (checked: owned by the current uid, not group or world writable, not a symlink), keep the path under about 104 bytes (`sun_path`), and detect a stale socket (connect fails) before replacing it under the single-instance rule. Keep `#[cfg(windows)]` / `#[cfg(not(windows))]` splits as the file already does (`Listener::bind` lines ~150-165).

**Owner restriction pattern** (Windows `restrict_to_owner`, lines ~178-195) is applied inside `Listener::bind` via `#[cfg(windows)] let options = match owner_sid {...}`. macOS counterpart: `#[cfg(unix)]` branch with `interprocess::os::unix::local_socket::ListenerOptionsExt::mode(0o600)` (RESEARCH IPC section, verified in interprocess 2.4.9), and a peer check after `accept` and after `connect` using the existing `peer_creds()` call:
```rust
pub fn peer_pid(&self) -> Option<u32> {
    use interprocess::local_socket::traits::StreamCommon as _;
    let creds = self.stream.peer_creds().ok()?;
    creds.pid().and_then(|pid| u32::try_from(pid).ok())
}
```
Add a sibling that reads the peer's effective uid (interprocess exposes `euid()` on unix creds) and refuses a mismatch with a new `IpcError` variant (follow the existing `IpcError::AlreadyRunning` / `Unsupported` style). Errors are values, never panics.

**Test pattern** (lines ~235-320): table-free `#[test]` functions asserting name shape; add tests for the socket folder checks as pure functions over a `Path` so they run on Linux CI too, and a loopback accept/connect/uid test gated `#[cfg(unix)]`.

---

### `crates/sucrose-engine-mpv` macOS player (engine, streaming)

**Analog:** `crates/sucrose-engine-mpv/src/player.rs` `open` / `open_source` (lines 326-420). The macOS player keeps the `Player` surface (events thread, `set_option`, `load`, pause observation) and replaces only the embedding step.

**Windows embedding to branch away from** (`player.rs` 392-397):
```rust
if let Some(wid) = wid {
    // mpv takes the low 32 bits of the HWND as a decimal number
    let wid_value = (wid as u32).to_string();
    player.set_option("wid", &wid_value)?;
}
```
macOS has no `--wid` (RESEARCH Pattern 2): create the client with `vo=libmpv` set before `mpv_initialize`, then after init create `mpv_render_context` (OpenGL, `get_proc_address` via `dlsym`; software API as the CI fallback), render from the view's display link, update on the wakeup callback. Keep the order the file already uses (user config, generated options, embedding options, then init, then `mpv_request_log_messages`, `observe_pause`, `start_event_thread`, `load`). Use `#[cfg(target_os = "macos")]` for the new module and keep the `wid` code under `#[cfg(not(target_os = "macos"))]`; the public `Player::open(mpv, wid: u64, file, options)` signature should stay, with `wid` the `NSView` pointer on macOS, so `engine.rs` and callers do not change.

**FFI conventions** (every call in `player.rs`):
```rust
// SAFETY: the handle is valid and not yet initialized, which is what mpv_initialize requires.
let status = unsafe { player.mpv.api.mpv_initialize(player.handle.0) };
if status < 0 { return Err(PlayerError::Initialize { message: player.error_text(status) }); }
```
Every early return after `mpv_create` drops through `Handle`'s Drop; the render context needs the same ownership rule (free the render context before `mpv_terminate_destroy`).

**Loader** (`loader.rs` 14-22 and 308-316): `LIBRARY_NAMES` already has `#[cfg(target_os = "macos")] ... ["libmpv.2.dylib"]`, and the non-Windows `open` takes an absolute path through `libloading::Library::new(path)`. Round A work: the search is "folder of the executable, then absolute `PATH` entries" (module doc, lines 1-8); for the bundle layout decide the folder (next to the executable or `../Frameworks`) and keep the "absolute path only, never the C# install or PATH" rule (RESEARCH Pattern 2, D-028). Third-party dylib `@rpath`/signature handling is RESEARCH Pitfall 4.

**Bindings** (`xtask/src/bindgen_mpv.rs`): `FUNCTIONS` and `TYPES` are allowlists; add `mpv_render_context_create`, `mpv_render_context_set_update_callback`, `mpv_render_context_update`, `mpv_render_context_render`, `mpv_render_context_report_swap`, `mpv_render_context_free` and types `mpv_render_context`, `mpv_render_param`, `mpv_render_param_type`, `mpv_opengl_fbo`, `mpv_opengl_init_params`, plus a second header. The builder is a single `.header(...)` with `--target=x86_64-pc-windows-msvc`; macOS needs a header list (render.h, render_gl.h next to client.h) and a macOS clang target (`--target=aarch64-apple-darwin`) for the shared file, or keep the Windows target when the types are target-neutral (verify the generated file is identical in the types it already had). Keep `.dynamic_library_name("Mpv")`, `.wrap_unsafe_ops(true)`, `.generate_comments(false)`. The generated `sys.rs` carries a provenance header from `fetch_engines::pin_summary("libmpv", "x86_64")` (now needs the `os` too).

**Tests:** `crates/sucrose-engine-mpv/tests/*` use the `test-support` feature and `open_source_for_tests(...)` with `vo=null` (no window); the macOS tracer uses the real path, so add the render-API case as an ignored test like the existing option checks.

---

### `xtask/engines.toml` and `xtask/src/fetch_engines.rs` (config + utility, file-I/O)

**Analog:** itself. A row looks like (`engines.toml` 17-31):
```toml
[[engine]]
name = "libmpv"
arch = "x86_64"
url = "https://github.com/.../mpv-dev-x86_64-20261111-git-bcde6b93cc.7z"
sha256 = "273c07..."
size = 31776374
file = "libmpv-2.dll"
header = "include/mpv/client.h"
upstream_repo = "..."; upstream_tag; upstream_commit; mpv_version; client_api = "2.6"
license = "GPL-2.0-or-later"
```
`Pin` (`fetch_engines.rs` 59-80) is a serde struct with `name`, `arch`, `url`, `sha256`, `size`, `license` and optional per-engine fields. Round A adds `os: Option<String>` (absent means `windows`, so existing rows stay valid) and uses it everywhere the code matches on `(name, arch)`.

**Validation to extend** (`parse_manifest`, 179-215): unknown engine/arch rejected (`ENGINES`, `ARCHES`), duplicate `(name, arch)` rejected, https URL, 64 lowercase hex sha256, size > 0, per-engine required fields. Extend: accept `os` in {`windows`,`macos`}, key duplicates on `(name, os, arch)`, allow `arch = "universal"`/`x86_64`/`aarch64` for macOS (mind D-05: the universal vs per-arch rows, RESEARCH Pitfall 12; the libmpv Round A row is the mirrored IINA snapshot named in RESEARCH), keep the "sha256 pinned before open" rule.

**Places that hard-code Windows** and must take `os`: `triple(arch)` (lines 323-329: returns `*-pc-windows-msvc`; add `*-apple-darwin`), `host_arch()` / `arch_for(std::env::consts::ARCH)`, `destinations(...)`, the pin lookups at 893-897 (`pin.name == "libmpv" && pin.arch == arch`), `cef_fetched`, `pin_summary(engine, arch)` (269) and the CLI parser (`--engine`, `--arch` at ~373; add `--os` defaulting to the host OS). The libmpv macOS row ships a tarball/dmg-derived archive; if it is not 7z the extraction code path for `file`/`header` needs a branch; look at how the `layout = "tree"` (CEF tar.bz2) and `layout = "vlc"` rows pick their extractor and follow that rather than inventing a new one.

**Tests** (`fetch_engines.rs` ~1321-1549) mutate a good manifest with `replacen("arch = \"x86_64\"", ...)` and assert the exact error string; add the same style for a macOS row (bad os, duplicate, missing hash).

**CI hook:** `rust.yml` runs `cargo xtask fetch-engines --engine cef --arch ${{ matrix.arch }}` in the `cef` steps; the macOS legs add a `--engine libmpv` fetch step in the same style and cache path `target/engines/...`.

---

### `.github/workflows/rust.yml` and `macos-probe.yml` (CI, batch)

**Analog:** `rust.yml` `check` job.

**Matrix to extend** (lines 40-58): entries are `os`, `arch`, optional `target`, `cef`. The i686 leg is the template for a leg that cross-targets on a native runner (`target: i686-pc-windows-msvc`, passed through `${{ matrix.target && format('--target {0}', matrix.target) || '' }}` in Clippy, Build the tests, Test). Today macOS has `- os: macos-latest / arch: aarch64` plus a tail step `rustup target add x86_64-apple-darwin; cargo check --workspace --target x86_64-apple-darwin` (lines 259-262). D-40 turns the Intel side into two legs; copy the i686 shape (`target: x86_64-apple-darwin`) and a real Intel runner (`macos-13`/`macos-15-intel`, whichever the probe says exists) with `arch: x86_64`.

**Deployment target:** add job- or step-level `env: MACOSX_DEPLOYMENT_TARGET: "14.2"` for `runner.os == 'macOS'` legs (the repo has an `env:` block at the top, line 29-30, as the place for workflow-wide values). Pitfall 5 (hosted runners are macOS 15 and 26) belongs in the step comment.

**New step conventions** to copy: comments explain why (every step above has one), `if: ${{ !cancelled() && ... steps.test-build.outcome == 'success' }}`, OS-guarded steps with `runner.os == 'macOS'`, cache save/restore pairs keyed with `hashFiles('xtask/engines.toml')`. The Windows-only "Make the tone video fixture" step (lines ~216-224) is the model for the macOS fixture step:
```yaml
- name: Make the tone video fixture
  if: ${{ !cancelled() && runner.os == 'Windows' && steps.test-build.outcome == 'success' }}
  shell: bash
  run: |
    rm -rf target/preview-fixtures
    cargo xtask synth-library --out target/preview-fixtures --count 2 --media-fixtures --force
```
Add `|| runner.os == 'macOS'` and the tracer step after `Test`, running the ignored test with `-- --ignored --test-threads=1` and uploading the screenshot as an artifact.

**`macos-probe.yml`:** a new `workflow_dispatch` workflow; permissions `contents: read` as in `rust.yml`; the skeleton and the Swift probe are in RESEARCH "Probe workflow skeleton" (line 646). No repo analog for the Swift part.

---

### macOS Video fixture route (test fixture, file-I/O)

**Analog:** `apps/sucrose/tests/common/mod.rs` `tone_video_file()` (lines ~910-925) and `h264_video_file()`:
```rust
pub fn tone_video_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_TONE_VIDEO").map(PathBuf::from) {
        return Some(path).filter(|path| path.is_file());
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = root.ancestors().nth(2)?.join("target").join("tone-video").join("Library")
        .join("tone-video").join("tone.avi");
    file.is_file().then_some(file)
}
```
The tone fixture is an AVI written by `cargo xtask synth-library --media-fixtures --select tone-video` (`xtask/src/synth_library.rs`, `xtask/src/media.rs`). Round A's route: the same helper, env override first, then the xtask-written path; libmpv plays AVI, so no new codec is needed. Decide in the plan whether the fixture also needs an `mp4` for the AVFoundation engine later (`h264_video_file` shows the "scratch, never committed" pattern).

---

### `apps/sucrose/tests/macos_tracer.rs` (test, request-response)

**Analog:** `apps/sucrose/tests/engines.rs` and `apps/sucrose/tests/common/mod.rs`.

Pattern (engines.rs 1-20, 23-33): a module doc saying the tests start the real service on a scratch folder and are `#[ignore]`d, `mod common;`, one import block of helpers, and small helpers that return `Option` plus `skipped(test, why)`:
```rust
fn tone_video_or_skip(test: &str) -> Option<std::path::PathBuf> {
    let video = tone_video_file();
    if video.is_none() { skipped(test, "no tone video: run cargo xtask synth-library ... first"); }
    video
}
```
Use `TestService::start(name, &overrides)` (common 80-110: scratch dir under `CARGO_TARGET_TMPDIR/portal/<name>`, writes `Setting/Sucrose.json`, spawns the service and waits for the endpoint, kills on Drop), `write_video_theme`, `use_theme(&mut portal, folder)`, `wait_for_engines`, `wait_for_renderer_log(service, needle, seconds)`, `renderer_logs_by_slot`. Gate with `service_runs("name")` (it returns false and prints a skip line unless `capabilities().desktop_wallpaper`), which now becomes true on macOS. The "Playing report arrives" assertion reads renderer logs the way `wait_for_renderer_log` does, and the "surface at the expected level" check is a new helper that lists windows through `CGWindowListCopyWindowInfo` (macOS only, `#[cfg(target_os = "macos")]`); `wait_for_embedded`/`Embedded` (common 778-865) is the Windows analog of "find the surface in the window list". Note `common/mod.rs` already says "The Linux and macOS loops are stubs" (line 44): update that doc comment.

Desktop-safety rules from CLAUDE.md apply: never synthesize input, set `SUCROSE_DATA_DIR` to the scratch folder (TestService already does), close what you start.

---

### `docs/DECISIONS.md` and `docs/FEATURES.md` (docs)

**Analog:** existing entries. New DECISIONS entries start at the next free number after D-069 (`docs/DECISIONS.md`; CONTEXT D-37 lists which: D-04, D-05+D-08, D-09, D-21). Round A writes only the entries whose code lands in Round A (RESEARCH Round A item 8). FEATURES: the libmpv Video row (row 13, `Video`) and the "Surface behind the desktop icons" row (row 24) get a short macOS clause in the same style as their existing "Rust (M1, Windows): ..." sentences; the Architectures table mac columns for libmpv. Write true statements only; rows stay `🟨` until verified (the Round A tracer completes no requirement).

## Shared Patterns

### Errors are values, OS gaps are Capabilities
**Source:** `crates/sucrose-platform/src/unsupported.rs` (every stub returns `PlatformError::Unsupported("...")`), `crates/sucrose-platform/src/lib.rs` `Capabilities` (struct at 295). **Apply to:** all `os_macos` code. A feature the OS cannot do is a false flag, never a fake. Flip a flag only when a CI run proves it.

### `unsafe` isolation with `// SAFETY:`
**Source:** `os_windows/display.rs` (e.g. lines 45-50, 72-75) and `player.rs` FFI calls. **Apply to:** `os_macos/*`, `sucrose-engine-mpv/src/macos`. `unsafe_code` is allowed only in `sucrose-platform`, `sucrose-sysinfo` and engine crates (`sucrose-engine-mpv/src/lib.rs` has `#![allow(unsafe_code)]`).

### cfg gating, other targets keep compiling
**Source:** `crates/sucrose-platform/src/lib.rs` lines 15-30 (`mod os_linux; mod os_macos; mod os_windows;` each behind `#[cfg(target_os)]`), `loader.rs` triple `LIBRARY_NAMES`. **Apply to:** every new macOS-only module and Cargo dependency table (target-gated), so Windows and Linux legs still pass clippy `-D warnings`.

### Main-thread rule
**Source:** `apps/sucrose/src/render.rs:169-170` (the renderer creates `EventLoop` and `DesktopSurface` on its main thread). **Apply to:** `EventLoop`, `DesktopSurface`, the libmpv render context creation (AppKit and OpenGL contexts are main-thread only, RESEARCH Pitfall 1).

### Pins are hash-verified, binaries never committed
**Source:** `xtask/engines.toml` header comment and `parse_manifest`. **Apply to:** the libmpv macOS row and any mirrored snapshot.

### Test shape
**Source:** `apps/sucrose/tests/common/mod.rs` (`service_runs`, `skipped`, `TestService`), `#[ignore]` desktop tests run with `-- --ignored --test-threads=1`. **Apply to:** the tracer; unit tests for pure conversions run everywhere.

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| Swift probe in `macos-probe.yml` | CI script | batch | No Swift or probe workflow exists; use RESEARCH line 646 skeleton |
| AppKit/objc2 window and run-loop code | FFI | event-driven | No objc2 use in `sucrose-platform` yet (only in gpui-pre neighbours); use RESEARCH Code Examples (line 582, `NSWindow` desktop level) |
| libmpv render-API player | engine | streaming | Windows uses `wid`; no render-context code exists; use RESEARCH Pattern 2 and "libmpv render context" (line 635) |
| macOS universal/IINA libmpv extraction | xtask | file-I/O | Existing rows are 7z (Windows) and tar.bz2 (CEF); follow the `layout` switch but the macOS archive format is new |

## Later rounds (B-F): analog pointers

- **B (desktop behavior, tray, login, bundle skeleton):** `os_windows/{foreground,session,awake,desktop_icons,os_wallpaper,gpu,known_folders,save_dialog,thumbnail,tray}.rs` for each seam; `crates/sucrose-platform/src/autostart.rs` (`LAUNCH_AGENT_LABEL`, `launch_agent_plist`) for the login item; `crates/sucrose-platform/tests/{autostart,os_wallpaper,display}.rs`; `xtask/src/package.rs` for the dev `.app` builder.
- **C (engines):** `crates/sucrose-engine-cef` and `-vlc` (Windows-only target tables), `crates/sucrose-engine-webview2` for WKWebView, `crates/sucrose-engine-mf` for AVFoundation, `crates/sucrose-engine-gif` for the macOS GIF presenter, `crates/sucrose-engine/src/choice.rs` (`EngineId::WebView2`, `from_legacy`), `crates/sucrose-engine-web` shared pages.
- **D (system data, audio, input, rules):** `crates/sucrose-sysinfo/src/{wmi_info,audio,visualizer,media,power}.rs`, `crates/sucrose-platform/src/{audio,input,power_override}.rs`, `os_windows/{raw_input,audio_session}.rs`, `docs/legacy/services.md` 1.1 for the rules.
- **E (packages, signing, update):** `xtask/src/package.rs`, `.github/workflows/release.yml`, `xtask/src/{serve_update,update_keys}.rs`, `crates/sucrose-platform/src/install.rs` and `os_windows/{install,installer}.rs`, `apps/sucrose-setup`.
- **F (Portal on macOS, closure):** `apps/sucrose-portal`, `docs/GPUI.md`, `.planning/phases/06-m5-macos/06-UI-SPEC.md`, the existing capability-driven hide/explain code paths and the `render_to_image` capture tests.

## Metadata

**Analog search scope:** `crates/sucrose-platform`, `crates/sucrose-ipc`, `crates/sucrose-engine-mpv`, `xtask`, `.github/workflows`, `apps/sucrose/tests`, `docs/FEATURES.md`.
**Files read:** about 20 (large files by targeted ranges).
**Pattern extraction date:** 2026-12-17

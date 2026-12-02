---
paths:
  - "**/Cargo.toml"
  - "deny.toml"
  - "rust-toolchain.toml"
---

# Dependencies

- Versions live in the root `[workspace.dependencies]`; member crates use `dep = { workspace = true }`.
- Before adding a crate, check on crates.io that it is maintained (recent release), widely used, and GPL-3.0 compatible; `cargo-deny` enforces licenses and advisories.
- `gpui-kit` is pinned to an exact version (`=x.y.z`); upgrade it deliberately and re-check the UI.
- Do not add: `vlc-rs`, `libmpv-sys`, `single-instance`, `libmpv2` (see D-013). Only `cef` (D-036: built through `CEF_PATH` from the dist pinned in `xtask/engines.toml`, `libcef.dll` delay-loaded; every target compiles `cef` from the Taiizor/cef-rs fork rev pinned in the root `[patch.crates-io]`, D-052, and that patch is the only git dependency, allowed by `deny.toml` `allow-git`) and `webview2-com` (D-013) may bind an engine; no crate may download or link another engine runtime.
- Engine binaries come from the pins in `xtask/engines.toml` (D-028), never from a crate.
- Prefer one crate per job across the workspace (one HTTP client, one image stack, one channel crate).

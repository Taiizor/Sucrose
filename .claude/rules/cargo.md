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
- `gpui-pre` and `gpui-pre-windows` are patched in the root `[patch.crates-io]` to the Taiizor/gpui-pre repository at ONE rev (the two lines always carry the same rev, and `Cargo.lock` shows both from that source). `gpui-pre` (D-059): the published version plus Zed PR #67197, right-to-left text wraps in reading order. On a gpui-kit upgrade check whether its gpui-pre has the fix: then drop the patch line, otherwise re-apply the PR on a fork branch of the new version. `gpui-pre-windows` (D-061, a second crate in the subdirectory `gpui-pre-windows/` of that repository): the published crate plus one change in `src/window.rs` so a dropped http or https address reaches the Portal (`gpui-pre-windows/SUCROSE.md` there). On a gpui-kit upgrade check whether its gpui-pre-windows accepts text drops: then drop that line, otherwise re-apply the change to the new version's `src/window.rs` on a fork branch. A patch for another version is only a cargo warning; `rtl_the_windows_text_system_wraps_a_sentence_with_its_first_words_on_the_first_line` (D-059) and `the_gpui_pre_windows_text_drop_patch_is_in_use` (D-061; both Portal, the first Windows only) fail when a patch is gone or the two revs differ. Both crates sit in the one repository, so `deny.toml` has one `allow-git` entry for both.
- Do not add: `vlc-rs`, `libmpv-sys`, `single-instance`, `libmpv2` (see D-013). Only `cef` (D-036: built through `CEF_PATH` from the dist pinned in `xtask/engines.toml`, `libcef.dll` delay-loaded; every target compiles `cef` from the Taiizor/cef-rs fork rev pinned in the root `[patch.crates-io]`, D-052; that patch and the `gpui-pre` and `gpui-pre-windows` patches of D-059 and D-061 are the only git dependencies, each allowed by `deny.toml` `allow-git`) and `webview2-com` (D-013) may bind an engine; no crate may download or link another engine runtime.
- Engine binaries come from the pins in `xtask/engines.toml` (D-028), never from a crate.
- Prefer one crate per job across the workspace (one HTTP client, one image stack, one channel crate).

---
paths:
  - "crates/**/*.rs"
  - "apps/**/*.rs"
  - "xtask/**/*.rs"
  - "exp/GPUI/**/*.rs"
---

# Rust code

- Errors: `thiserror` enums in library crates, `anyhow` in binaries. No `unwrap()`/`expect()` on I/O, parsing, IPC or FFI results; `expect` is fine for true invariants with a message that says why.
- Logging: `tracing` macros with structured fields. No `println!`/`eprintln!` outside `xtask` and tests.
- Public items of library crates get a short doc comment saying what they are for, not how.
- Keep `sucrose-core` free of OS-specific code. If you need `#[cfg(target_os)]` outside `sucrose-platform` or an engine crate, the code is in the wrong crate.
- Prefer plain threads + `crossbeam-channel` in the service; never block the GPUI thread with I/O or decoding (D-012).
- Tests: unit tests next to the code; format compatibility tests use fixtures under the crate's `tests/fixtures/`, taken from real files with personal data removed.
- In `apps/sucrose` unit tests, capture `tracing` output only through `crate::test_log::with_subscriber`: a scoped subscriber alone can miss a callsite another test thread reached first (tracing-core caches it as never; quick 261217-quu), and the scan test `every_log_capture_of_the_unit_tests_goes_through_with_subscriber` enforces it. The scoped captures of other crates (`apps/sucrose-portal/src/ipc.rs`, `apps/sucrose-portal/src/library/mod.rs`, `apps/sucrose-setup/tests/uninstall.rs`) have the same latent race and were left as they are (separate test binaries, no recorded failure; a shared helper across crates is a separate decision).
- Before finishing: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

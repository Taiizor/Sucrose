//! The run paths of this crate's integration tests on macOS: the bundled dylibs name each other through `@rpath` and
//! carry no run path of their own, so a test binary that loads libmpv has to bring one (06-RESEARCH Pitfall 4). The
//! executables get theirs from `apps/sucrose/build.rs`. Nothing is linked at build time (D-013).

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // A build script runs on the host; the target decides.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        // Both lead to `<profile dir>/mpv/`, where fetch-engines places the dylibs: Cargo puts a test binary in
        // `<profile dir>/build/<package>/<hash>/out/`, and older layouts in `<profile dir>/deps/`.
        println!("cargo::rustc-link-arg-tests=-Wl,-rpath,@executable_path/../../../../mpv");
        println!("cargo::rustc-link-arg-tests=-Wl,-rpath,@executable_path/../mpv");
    }
}

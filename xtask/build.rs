//! Link setup of the development client (05-114): the VC++ runtime is linked statically and the UCRT stays the OS's API set, so
//! `xtask.exe` starts on a Windows without the Visual C++ redistributable. The Windows Sandbox of the early lock screen trial
//! (`cargo xtask sandbox --trial round-f-early`) runs `xtask.exe lockscreen apply` there, and a dynamic runtime stopped its first
//! run with "vcruntime140.dll was not found". The setup of the maintainer's own machine is not affected.
//!
//! The target decides, never the host: everything below runs for a `windows-msvc` target only (`CARGO_CFG_TARGET_OS` and
//! `CARGO_CFG_TARGET_ENV`); Linux, macOS and the gnu Windows targets link as before. The arguments are binary arguments, so the
//! unit-test harness of the crate is linked as before, and the arguments are the ones of `apps/sucrose-elevate/build.rs`.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os != "windows" || env != "msvc" {
        return;
    }
    // Rust links the dynamic VC++ runtime by default (msvcrt.lib pulls VCRUNTIME140.dll); take the static VC++ runtime and
    // keep the UCRT dynamic (ucrt.lib imports the api-ms-win-crt-* API sets, which every supported Windows has).
    for argument in [
        "/NODEFAULTLIB:msvcrt.lib",
        "/NODEFAULTLIB:vcruntime.lib",
        "/NODEFAULTLIB:libucrt.lib",
        "/NODEFAULTLIB:msvcrtd.lib",
        "/NODEFAULTLIB:vcruntimed.lib",
        "/NODEFAULTLIB:libucrtd.lib",
        "/DEFAULTLIB:libcmt.lib",
        "/DEFAULTLIB:libvcruntime.lib",
        "/DEFAULTLIB:ucrt.lib",
    ] {
        println!("cargo::rustc-link-arg-bins={argument}");
    }
}

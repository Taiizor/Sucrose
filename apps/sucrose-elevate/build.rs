//! Link setup of the elevated helper (D-054): the VC++ runtime is linked statically and the UCRT stays the OS's API set,
//! so the import table holds only KnownDLLs, `ntdll.dll` and `api-ms-win-*` libraries (a library planted beside the helper in the
//! per-user App folder can then never be loaded into the elevated process), and an asInvoker manifest is embedded.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os != "windows" {
        return;
    }
    if env != "msvc" {
        println!(
            "cargo::warning=the elevated helper's static runtime and manifest are set up for the MSVC linker only; this build \
             has neither, so its import table is not checked"
        );
        return;
    }
    // Rust links the dynamic VC++ runtime by default (msvcrt.lib pulls VCRUNTIME140.dll, which is not a KnownDLL); take the
    // static VC++ runtime instead and keep the UCRT dynamic (ucrt.lib imports the api-ms-win-crt-* API sets).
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
        "/MANIFEST:EMBED",
        "/MANIFESTUAC:level='asInvoker' uiAccess='false'",
    ] {
        println!("cargo::rustc-link-arg-bin=sucrose-elevate={argument}");
    }
}

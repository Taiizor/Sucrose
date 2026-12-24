//! Names the targets with CEF (`has_cef`), stops a build without the fetched dist, and delay-loads libcef.dll for this
//! crate's own test executable on Windows (D-32).

use std::{env, path::PathBuf};

/// The version folder of the pinned dist below `CEF_PATH`; the same as `CEF_VERSION` of src/lib.rs and xtask/engines.toml.
const CEF_VERSION: &str = "156.0.31";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(has_cef)");
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    // Same targets as the `cef` dependency in Cargo.toml.
    let has_cef = match os.as_str() {
        "windows" => matches!(arch.as_str(), "x86" | "x86_64" | "aarch64"),
        "macos" => matches!(arch.as_str(), "x86_64" | "aarch64"),
        _ => false,
    };
    if !has_cef {
        return;
    }
    println!("cargo::rustc-cfg=has_cef");

    if env::var_os("CARGO_FEATURE_DOX").is_some() {
        // cef-dll-sys builds and links nothing with this feature. A lint never links; anything that does stops at a
        // library that does not exist, and its name says why.
        println!("cargo::rustc-link-lib=dylib=the_feature_dox_of_sucrose_engine_cef_is_for_lints_only");
    } else {
        require_dist(&os, &arch);
    }

    if os == "windows" {
        // Delay-load libcef.dll (D-32): it is mapped on the first CEF call, so a process that never calls CEF never
        // loads it. Test executables get the same, or they would need libcef.dll beside them to start.
        println!("cargo::rustc-link-arg=/DELAYLOAD:libcef.dll");
        println!("cargo::rustc-link-lib=delayimp");
    }
}

/// Fails the build when the dist of this target is not there. cef-dll-sys would try to download it instead, which
/// `CEF_DOWNLOAD_URL` of .cargo/config.toml refuses; cargo runs the two build scripts in no fixed order, so both name
/// the command.
fn require_dist(os: &str, arch: &str) {
    println!("cargo::rerun-if-env-changed=CEF_PATH");
    if let Some(path) = env::var_os("CEF_PATH") {
        let archive = PathBuf::from(path)
            .join(CEF_VERSION)
            .join(format!("cef_{os}_{arch}"))
            .join("archive.json");
        println!("cargo::rerun-if-changed={}", archive.display());
        if archive.is_file() {
            return;
        }
    }
    // Without `--arch` the command fetches the dist of the machine that builds.
    let host = env::var("HOST").unwrap_or_default();
    let other = match arch {
        _ if host.split('-').next() == Some(arch) => String::new(),
        // xtask's name for 32-bit x86.
        "x86" => " (add --arch i686 for this target)".to_owned(),
        _ => format!(" (add --arch {arch} for this target)"),
    };
    println!("cargo::error=The pinned CEF is not fetched. Run: cargo xtask fetch-engines --engine cef{other}");
}

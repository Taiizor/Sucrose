//! Link setup of the lock screen DLL (D-054's rule for a library that SYSTEM loads): the VC++ runtime is linked statically
//! and the UCRT stays the OS's API set, so the import table names no `vcruntime*` or `msvcp*` library and nothing has to be
//! installed beside the DLL in LogonUI's process; the version resource (product name, version, no icon) is added to it.
//!
//! The target decides, never the host: everything below runs for a `windows-msvc` target only (`CARGO_CFG_TARGET_OS` and
//! `CARGO_CFG_TARGET_ENV`) and is a no-op elsewhere. The link arguments are `-cdylib` arguments, so no other binary of the
//! workspace changes how it links.

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // Read on every target, so a malformed SUCROSE_BUILD_VERSION fails every build the same way.
    let version = build_version();
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os != "windows" {
        return;
    }
    if env != "msvc" {
        println!(
            "cargo::warning=the lock screen DLL's static runtime is set up for the MSVC linker only; this build has no \
             static runtime, so its import table is not checked"
        );
        return;
    }
    // Rust links the dynamic VC++ runtime by default (msvcrt.lib pulls VCRUNTIME140.dll, which a SYSTEM process may not
    // find): take the static VC++ runtime and keep the UCRT dynamic (ucrt.lib imports the api-ms-win-crt-* API sets).
    println!("cargo::rustc-link-arg-cdylib=/NODEFAULTLIB:msvcrt.lib");
    println!("cargo::rustc-link-arg-cdylib=/NODEFAULTLIB:vcruntime.lib");
    println!("cargo::rustc-link-arg-cdylib=/NODEFAULTLIB:libucrt.lib");
    println!("cargo::rustc-link-arg-cdylib=/NODEFAULTLIB:msvcrtd.lib");
    println!("cargo::rustc-link-arg-cdylib=/NODEFAULTLIB:vcruntimed.lib");
    println!("cargo::rustc-link-arg-cdylib=/NODEFAULTLIB:libucrtd.lib");
    println!("cargo::rustc-link-arg-cdylib=/DEFAULTLIB:libcmt.lib");
    println!("cargo::rustc-link-arg-cdylib=/DEFAULTLIB:libvcruntime.lib");
    println!("cargo::rustc-link-arg-cdylib=/DEFAULTLIB:ucrt.lib");
    write_version_rc(version);
}

/// The four-part version of this build (05-91): the packaging override `SUCROSE_BUILD_VERSION`, else the workspace version
/// mapped like `LegacyVersion::from_cargo` (D-029, `26.11.22+1` is `26.11.22.1`). Checked on every target.
fn build_version() -> [u16; 4] {
    println!("cargo::rerun-if-env-changed=SUCROSE_BUILD_VERSION");
    if let Some(text) = std::env::var_os("SUCROSE_BUILD_VERSION") {
        let text = text.to_string_lossy().into_owned();
        return four_parts(&text).unwrap_or_else(|| {
            panic!("SUCROSE_BUILD_VERSION must have four numeric parts like 26.11.22.1, got {text}")
        });
    }
    let cargo = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let text = match cargo.split_once('+') {
        Some((core, revision)) => format!("{core}.{revision}"),
        None => format!("{cargo}.0"),
    };
    four_parts(&text)
        .unwrap_or_else(|| panic!("the workspace version {cargo} does not map onto four numeric parts (D-029)"))
}

/// Exactly four plain numbers (no sign, no leading zero), each at most 65535, the limit of a Windows file version.
fn four_parts(text: &str) -> Option<[u16; 4]> {
    let mut parts = [0u16; 4];
    let mut count = 0;
    for part in text.split('.') {
        let plain = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        if count == 4 || !plain || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        parts[count] = part.parse().ok()?;
        count += 1;
    }
    (count == 4).then_some(parts)
}

/// Writes the VERSIONINFO resource of the DLL into `OUT_DIR` and links it in with embed-resource (cdylib only). The product
/// name is `Sucrose`, because SignPath enforces the product name and version of what it signs (D-14).
fn write_version_rc(version: [u16; 4]) {
    let [a, b, c, d] = version;
    let rc = format!(
        "1 VERSIONINFO\n\
         FILEVERSION {a},{b},{c},{d}\n\
         PRODUCTVERSION {a},{b},{c},{d}\n\
         FILEFLAGSMASK 0x3fL\n\
         FILEFLAGS 0x0L\n\
         FILEOS 0x40004L\n\
         FILETYPE 0x2L\n\
         FILESUBTYPE 0x0L\n\
         BEGIN\n\
         BLOCK \"StringFileInfo\"\n\
         BEGIN\n\
         BLOCK \"040904b0\"\n\
         BEGIN\n\
         VALUE \"CompanyName\", \"Taiizor\"\n\
         VALUE \"FileDescription\", \"Sucrose lock screen\"\n\
         VALUE \"FileVersion\", \"{a}.{b}.{c}.{d}\"\n\
         VALUE \"InternalName\", \"sucrose_lockscreen\"\n\
         VALUE \"LegalCopyright\", \"Copyright (C) Taiizor. Licensed under GPL-3.0-only.\"\n\
         VALUE \"OriginalFilename\", \"sucrose_lockscreen.dll\"\n\
         VALUE \"ProductName\", \"Sucrose\"\n\
         VALUE \"ProductVersion\", \"{a}.{b}.{c}.{d}\"\n\
         END\n\
         END\n\
         BLOCK \"VarFileInfo\"\n\
         BEGIN\n\
         VALUE \"Translation\", 0x409, 1200\n\
         END\n\
         END\n"
    );
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let file = out_dir.join("version.rc");
    std::fs::write(&file, rc).unwrap_or_else(|error| panic!("cannot write {}: {error}", file.display()));
    embed_resource::compile_for_cdylib(&file, embed_resource::NONE)
        .manifest_required()
        .unwrap_or_else(|error| panic!("cannot embed the version resource of the lock screen DLL: {error}"));
}

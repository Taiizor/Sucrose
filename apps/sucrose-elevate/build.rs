//! Link setup of the elevated helper (D-054): the VC++ runtime is linked statically and the UCRT stays the OS's API set,
//! so the import table holds only KnownDLLs, `ntdll.dll` and `api-ms-win-*` libraries (a library planted beside the helper in the
//! per-user App folder can then never be loaded into the elevated process), an asInvoker manifest is embedded, and the version
//! resource (product name, version, no icon) is added beside it.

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
    write_version_rc(version, "sucrose-elevate", "Sucrose elevated helper", None);
}

/// The four-part version of this build (05-91): the packaging override `SUCROSE_BUILD_VERSION`, else the workspace version
/// mapped like `LegacyVersion::from_cargo` (D-029, `26.11.22+1` is `26.11.22.1`). Checked on every target, so no binary is
/// built with a version the C# updater would read differently (Versionly.Clear).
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

/// Writes the VERSIONINFO resource of `binary` into `OUT_DIR` and links it in with embed-resource (MSVC targets only). It
/// carries no manifest: the linker's manifest stays as it is. The product name is `Sucrose` in every binary, because SignPath
/// enforces the product name and version of what it signs (D-14).
fn write_version_rc(version: [u16; 4], binary: &str, description: &str, icon: Option<&str>) {
    let [a, b, c, d] = version;
    let icon = icon.map_or_else(String::new, |relative| {
        let path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join(relative);
        println!("cargo::rerun-if-changed={}", path.display());
        // The resource compiler reads forward slashes in a string; a backslash would need doubling.
        format!("1 ICON \"{}\"\n\n", path.display().to_string().replace('\\', "/"))
    });
    let rc = format!(
        "{icon}1 VERSIONINFO\n\
         FILEVERSION {a},{b},{c},{d}\n\
         PRODUCTVERSION {a},{b},{c},{d}\n\
         FILEFLAGSMASK 0x3fL\n\
         FILEFLAGS 0x0L\n\
         FILEOS 0x40004L\n\
         FILETYPE 0x1L\n\
         FILESUBTYPE 0x0L\n\
         BEGIN\n\
         BLOCK \"StringFileInfo\"\n\
         BEGIN\n\
         BLOCK \"040904b0\"\n\
         BEGIN\n\
         VALUE \"CompanyName\", \"Taiizor\"\n\
         VALUE \"FileDescription\", \"{description}\"\n\
         VALUE \"FileVersion\", \"{a}.{b}.{c}.{d}\"\n\
         VALUE \"InternalName\", \"{binary}\"\n\
         VALUE \"LegalCopyright\", \"Copyright (C) Taiizor. Licensed under GPL-3.0-only.\"\n\
         VALUE \"OriginalFilename\", \"{binary}.exe\"\n\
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
    embed_resource::compile_for(&file, [binary], embed_resource::NONE)
        .manifest_required()
        .unwrap_or_else(|error| panic!("cannot embed the version resource of {binary}: {error}"));
}

//! Delay-loads libcef.dll into the sucrose binary and its test executable (D-32), embeds the Windows application manifest
//! and the version resource (product name, version, icon) of the sucrose binary, gives the macOS binary the run paths of
//! the bundled libmpv and libVLC, and rebuilds the crate when a locale file changes.

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // rust-i18n embeds the files of `locales/` at compile time but tells cargo about none of them, so an added or edited
    // file would leave the old texts in the binary. Cargo scans a folder recursively.
    println!("cargo::rerun-if-changed=locales");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    // Read on every target, so a malformed SUCROSE_BUILD_VERSION fails every build the same way.
    let version = build_version();
    if os == "windows" {
        embed_manifest();
        if std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() == "msvc" {
            write_version_rc(version, "sucrose", "Sucrose", Some("resources/windows/sucrose.ico"));
        }
    }
    if os == "macos" {
        // The bundled libmpv dylibs (IINA's) name each other through `@rpath` and carry no LC_RPATH, so the executable
        // provides the run path: `mpv` next to it in a development build, `Frameworks/mpv` in Sucrose.app (the folders
        // of sucrose-engine-mpv's loader). The vendor files are never edited (06-RESEARCH Pitfall 4).
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,@executable_path/mpv");
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,@executable_path/../Frameworks/mpv");
        // VideoLAN's libVLC the same way: `libvlc.dylib` names `libvlccore.dylib` through `@rpath` and carries no run path
        // (the folders of sucrose-engine-vlc's loader).
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,@executable_path/vlc");
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,@executable_path/../Frameworks/vlc");
    }
    // Same targets as the `cef` dependency in Cargo.toml.
    if os == "windows" && matches!(arch.as_str(), "x86" | "x86_64" | "aarch64") {
        // Delay-load libcef.dll (D-32): it is mapped on the first CEF call, so a process that never calls CEF never
        // loads it. Test executables get the same, or they would need libcef.dll beside them to start.
        println!("cargo::rustc-link-arg=/DELAYLOAD:libcef.dll");
        println!("cargo::rustc-link-lib=delayimp");
    }
}

/// Embeds `resources/windows/sucrose.manifest.xml` into the sucrose binary with the MSVC linker. CEF also runs this
/// executable as its GPU, renderer and utility subprocesses (D-036), and Chromium's GPU process needs the Windows 10
/// `supportedOS` entry that CEF's own sample executables carry: without it the GPU process crashes on its first command
/// buffer, Chromium turns GL off after three crashes and no page gets WebGL. The manifest also makes the segment heap the
/// process heap of every sucrose process (D-058). The test executables need no manifest.
fn embed_manifest() {
    let manifest: PathBuf = [
        std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default().as_str(),
        "resources",
        "windows",
        "sucrose.manifest.xml",
    ]
    .iter()
    .collect();
    println!("cargo::rerun-if-changed={}", manifest.display());
    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() != "msvc" {
        println!(
            "cargo::warning=the Windows application manifest is embedded by the MSVC linker only; this sucrose binary \
             has none, so CEF's GPU subprocess will crash and web wallpapers get no WebGL"
        );
        return;
    }
    // The linker merges the input into the manifest it writes and stores the result as resource 1 of the binary. The
    // input carries its own trustInfo (asInvoker), so the linker must not add a second one.
    println!("cargo::rustc-link-arg-bin=sucrose=/MANIFEST:EMBED");
    println!(
        "cargo::rustc-link-arg-bin=sucrose=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!("cargo::rustc-link-arg-bin=sucrose=/MANIFESTUAC:NO");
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

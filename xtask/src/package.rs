//! The packages (SVC-04, D-06, D-14, D-027, D-028): `cargo xtask package` builds the release binaries of one Windows
//! architecture, writes the payload (the four programs, the engines the architecture needs and the license texts) and appends it to
//! the setup stub as the installer `Sucrose_Bundle_.NET_Framework_4.8_<x64|x86|ARM64>_<YY.M.D.R>.exe`, then the `.7z` holding
//! that installer. `cargo xtask verify-package` reads such an installer back and checks it.
//!
//! Signing (D-14): the release workflow signs in two requests, so the command is split into stages. `--stage binaries` builds and
//! collects the four programs, which SignPath signs; `--stage installer --binaries <folder>` writes the payload from the signed
//! programs and appends it to the setup stub (signature cut off), and SignPath signs the installer, which now covers its payload;
//! `--stage archive --installer <exe>` makes the `.7z` from the signed installer. `--sign-dev` signs the same files locally with
//! `signtool` and a development certificate whose path and password come from two environment variables and are never printed
//! (D-025). Nothing here pushes, tags or publishes.
//!
//! Everything but the build, `signtool` and the signer read is std only and runs on every OS (D-002); the three Windows-only steps
//! refuse with `package runs on Windows only` on another host.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use sucrose_core::version::LegacyVersion;
use sucrose_platform::TrustError;
use sucrose_update::{
    naming::{ArchToken, Extension, installer_name, signature_name},
    package::{PackageManifest, append_payload, open_payload, read_trailer, write_payload},
};

use crate::{
    cargo,
    fetch_engines::{self, EngineFolders},
    pe_imports, target_dir, workspace_root,
};

/// The four programs every package lists at its root (05-86's `REQUIRED_FILES` in `apps/sucrose-setup/src/layout.rs`): the service,
/// the Portal, the elevated helper and the setup stub without its overlay, which becomes the installed uninstaller.
const PROGRAMS: [&str; 4] = [
    "sucrose.exe",
    "sucrose-portal.exe",
    "sucrose-elevate.exe",
    "sucrose-setup.exe",
];

/// Sucrose's own libraries every package lists at its root beside [`PROGRAMS`] (05-113): the lock screen's credential provider, which
/// the elevated helper finds in its own folder and copies to `%ProgramFiles%\Sucrose\LockScreen` (D-069). Never the development client
/// `xtask`.
pub const OWN_LIBRARIES: [&str; 1] = ["sucrose_lockscreen.dll"];

/// The service inside [`PROGRAMS`]: the one program a trial package takes from the trial build.
const SERVICE_EXE: &str = "sucrose.exe";

/// The elevated helper inside [`PROGRAMS`]: its import table is held to D-054's allow-list.
const ELEVATE_EXE: &str = "sucrose-elevate.exe";

/// The setup stub inside [`PROGRAMS`].
const SETUP_EXE: &str = "sucrose-setup.exe";

/// The folder of the license texts inside the payload.
const LICENSES: &str = "licenses";

/// The file name of the libmpv source offer under `xtask/licenses`.
const SOURCE_OFFER: &str = "libmpv-source-offer.txt";

/// The files at the top of the CEF dist that are build material or license texts, not runtime: they are not shipped (the texts go
/// to [`LICENSES`]).
const CEF_NOT_RUNTIME: [&str; 7] = [
    "cmakelists.txt",
    "readme.txt",
    "archive.json",
    "bootstrap.exe",
    "bootstrapc.exe",
    "credits.html",
    "license.txt",
];

/// The files the CEF runtime cannot work without.
const CEF_REQUIRED: [&str; 3] = ["libcef.dll", "icudtl.dat", "resources.pak"];

/// The environment variables of development signing (D-025); their values are never printed.
const SIGN_CERT_ENV: &str = "SUCROSE_SIGN_CERT";
const SIGN_PASSWORD_ENV: &str = "SUCROSE_SIGN_PASSWORD";

/// The RFC 3161 timestamp service of development signing (D-14).
const TIMESTAMP_URL: &str = "http://timestamp.digicert.com";

/// The publisher the Foundation certificate names; no upstream library may carry it (a Foundation condition).
const FOUNDATION_PUBLISHER: &str = "SignPath Foundation";

/// The most bytes of a file read to find its machine type.
const MACHINE_PREFIX: u64 = 64 * 1024;

/// One architecture a package is built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    /// The name `fetch-engines` and rustup use.
    arch: &'static str,
    /// The Rust target triple.
    triple: &'static str,
    /// The architecture of asset names and `files.json`.
    token: ArchToken,
    /// The machine type every PE file of the package has.
    machine: u16,
}

const TARGETS: [Target; 3] = [
    Target {
        arch: "x86_64",
        triple: "x86_64-pc-windows-msvc",
        token: ArchToken::X64,
        machine: pe_imports::MACHINE_AMD64,
    },
    Target {
        arch: "i686",
        triple: "i686-pc-windows-msvc",
        token: ArchToken::X86,
        machine: pe_imports::MACHINE_I386,
    },
    Target {
        arch: "aarch64",
        triple: "aarch64-pc-windows-msvc",
        token: ArchToken::Arm64,
        machine: pe_imports::MACHINE_ARM64,
    },
];

fn target_of(name: &str) -> Result<Target, String> {
    TARGETS
        .iter()
        .find(|target| target.arch == name)
        .copied()
        .ok_or_else(|| format!("unknown architecture '{name}'; use x86_64, i686 or aarch64"))
}

fn host_target() -> Option<Target> {
    let name = match std::env::consts::ARCH {
        "x86" => "i686",
        other => other,
    };
    target_of(name).ok()
}

/// Which part of the work a run does (the two SignPath requests of CI split it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    All,
    Binaries,
    Installer,
    Archive,
}

#[derive(Debug)]
struct Options {
    target: Target,
    stage: Stage,
    binaries: Option<PathBuf>,
    installer: Option<PathBuf>,
    version: Option<String>,
    print_version: bool,
    sign_dev: bool,
    /// Build the service with the update trial feature (05-93); the packages are for the Sandbox trials only.
    trial_update: bool,
    out: PathBuf,
}

const USAGE: &str = "usage: cargo xtask package [--arch x86_64|i686|aarch64] [--stage all|binaries|installer|archive] [--binaries <dir>] [--installer <exe>] [--version <YY.M.D.R>] [--print-version] [--sign-dev] [--trial-update] [--out <dir>]";

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut arch: Option<String> = None;
    let mut options = Options {
        target: TARGETS[0],
        stage: Stage::All,
        binaries: None,
        installer: None,
        version: None,
        print_version: false,
        sign_dev: false,
        trial_update: false,
        out: target_dir().join("package"),
    };
    let mut out_given = false;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let mut value = |name: &str| rest.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match flag.as_str() {
            "--arch" => arch = Some(value("--arch")?),
            "--stage" => {
                options.stage = match value("--stage")?.as_str() {
                    "all" => Stage::All,
                    "binaries" => Stage::Binaries,
                    "installer" => Stage::Installer,
                    "archive" => Stage::Archive,
                    other => {
                        return Err(format!(
                            "unknown stage '{other}'; use all, binaries, installer or archive"
                        ));
                    }
                };
            }
            "--binaries" => options.binaries = Some(PathBuf::from(value("--binaries")?)),
            "--installer" => options.installer = Some(PathBuf::from(value("--installer")?)),
            "--version" => options.version = Some(value("--version")?),
            "--out" => {
                options.out = PathBuf::from(value("--out")?);
                out_given = true;
            }
            "--trial-update" => options.trial_update = true,
            "--print-version" => options.print_version = true,
            "--sign-dev" => options.sign_dev = true,
            other => return Err(format!("unknown argument '{other}'\n{USAGE}")),
        }
    }
    options.target = match arch {
        Some(name) => target_of(&name)?,
        None => host_target().ok_or("this host has no package architecture: pass --arch")?,
    };
    if options.trial_update {
        if matches!(options.stage, Stage::Installer | Stage::Archive) {
            return Err("--trial-update builds the programs: use --stage all or binaries".to_owned());
        }
        // A trial package never lands next to the real ones: it carries the same release number.
        if !out_given {
            options.out = target_dir().join("package-trial");
        }
    }
    match options.stage {
        Stage::Installer if options.binaries.is_none() => {
            return Err("--stage installer needs --binaries <dir>".to_owned());
        }
        Stage::Archive if options.installer.is_none() => {
            return Err("--stage archive needs --installer <exe>".to_owned());
        }
        Stage::Archive if options.sign_dev => {
            return Err(
                "--sign-dev signs the programs or the installer; the archive stage holds the signed installer"
                    .to_owned(),
            );
        }
        _ => {}
    }
    Ok(options)
}

/// The four-part version a package carries: the `--version` text, else the workspace version mapped as D-029 says.
fn resolve_version(requested: Option<&str>) -> Result<String, String> {
    match requested {
        Some(text) => LegacyVersion::from_four_parts(text)
            .map(|version| version.to_string())
            .map_err(|_| format!("--version must have four numeric parts like 26.11.22.1, got {text}")),
        None => LegacyVersion::from_cargo(env!("CARGO_PKG_VERSION"))
            .map(|version| version.to_string())
            .map_err(|error| format!("the workspace version is not a four-part version: {error}")),
    }
}

/// The names of the installer, the archive and the signature file of a release (D-06).
fn package_names(target: Target, version: &str) -> (String, String, String) {
    (
        installer_name(target.token, version, Extension::Executable),
        installer_name(target.token, version, Extension::Compressed),
        signature_name(target.token, version),
    )
}

/// The cargo arguments of the main release build. Never `--workspace`, `--features` or `--all-features`: no verification feature
/// (the two that build a deliberate crash or the test keys into a binary) can reach a release.
pub fn release_build_args(triple: &str) -> Vec<String> {
    ["build", "--release", "--target", triple]
        .into_iter()
        .chain([
            "-p",
            "sucrose",
            "-p",
            "sucrose-portal",
            "-p",
            "sucrose-elevate",
            "-p",
            "sucrose-lockscreen",
        ])
        .map(str::to_owned)
        .collect()
}

/// The folder of the trial build of the service, relative to the workspace root (05-93): only a Sandbox trial package is built there.
const TRIAL_TARGET_DIR: &str = "target/update-trial";

/// The cargo arguments of the update trial build of the service (05-93): `sucrose` alone, with the one verification feature that
/// makes its update module read releases from the local fixture server and verify with the committed test keys, into its own
/// target folder so that no release build ever holds it. Only `--trial-update` runs it.
pub fn trial_build_args(triple: &str) -> Vec<String> {
    [
        "build",
        "--release",
        "--target",
        triple,
        "-p",
        "sucrose",
        "--features",
        "update-trial",
        "--target-dir",
    ]
    .into_iter()
    .chain([TRIAL_TARGET_DIR])
    .map(str::to_owned)
    .collect()
}

/// The installer, archive and signature file names of the x64 package of `version`: the Sandbox trial packages (05-93) are x64.
pub fn package_names_of_trial(version: &str) -> (String, String, String) {
    package_names(TARGETS[0], version)
}

/// Builds the update trial package of `version` for x64 into `out` (the files land in `<out>/x86_64`) and returns the installer and
/// the archive. The service in it is the trial build; nothing is signed here, the trial's `.sig` comes from the test key.
pub fn build_trial_package(version: &str, out: &Path) -> Result<(PathBuf, PathBuf), String> {
    if !cfg!(windows) {
        return Err("package runs on Windows only".to_owned());
    }
    let version = resolve_version(Some(version))?;
    let options = Options {
        target: TARGETS[0],
        stage: Stage::All,
        binaries: None,
        installer: None,
        version: Some(version.clone()),
        print_version: false,
        sign_dev: false,
        trial_update: true,
        out: out.to_path_buf(),
    };
    execute(&options, &version)?;
    let (installer, archive, _) = package_names(options.target, &version);
    let folder = out.join(options.target.arch);
    Ok((folder.join(installer), folder.join(archive)))
}

/// The cargo arguments of the programs a trial package takes from the ordinary release build: the Portal, the elevated helper and
/// the lock screen DLL (every package carries it, and `SUCROSE_BUILD_VERSION` has to reach its build too).
/// The service comes from [`trial_build_args`].
fn trial_companion_args(triple: &str) -> Vec<String> {
    [
        "build",
        "--release",
        "--target",
        triple,
        "-p",
        "sucrose-portal",
        "-p",
        "sucrose-elevate",
        "-p",
        "sucrose-lockscreen",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// The cargo arguments of the setup build: its own target folder, so that the static C runtime of its flags never mixes with the
/// other binaries' build.
fn setup_build_args(triple: &str, setup_dir: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "build",
        "--release",
        "--target",
        triple,
        "-p",
        "sucrose-setup",
        "--target-dir",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    args.push(setup_dir.display().to_string());
    args
}

/// Runs `cargo <args>` with the packaging environment: the version override only when asked for (05-91), the static C runtime
/// flags only for the setup.
fn run_cargo(args: &[String], version: Option<&str>, static_crt: bool) -> Result<(), String> {
    println!("$ cargo {}", args.join(" "));
    let mut command = Command::new(cargo());
    command
        .args(args)
        .current_dir(workspace_root())
        .env_remove("CARGO_ENCODED_RUSTFLAGS");
    match version {
        Some(version) => command.env("SUCROSE_BUILD_VERSION", version),
        None => command.env_remove("SUCROSE_BUILD_VERSION"),
    };
    if static_crt {
        command.env("RUSTFLAGS", "-C target-feature=+crt-static");
    } else {
        command.env_remove("RUSTFLAGS");
    }
    let status = command.status().map_err(|error| format!("cannot run cargo: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("failed: cargo {}", args.join(" ")))
    }
}

/// Builds the four programs and copies them into `<out>/<arch>/binaries`.
fn build_binaries(options: &Options) -> Result<PathBuf, String> {
    let target_dir = target_dir();
    let target = options.target;
    if !fetch_engines::dist_fetched(&target_dir, target.arch) {
        return Err(format!(
            "CEF is not fetched for {0}: run cargo xtask fetch-engines --arch {0}",
            target.arch
        ));
    }
    let service_release = if options.trial_update {
        run_cargo(&trial_companion_args(target.triple), options.version.as_deref(), false)?;
        run_cargo(&trial_build_args(target.triple), options.version.as_deref(), false)?;
        workspace_root()
            .join(TRIAL_TARGET_DIR)
            .join(target.triple)
            .join("release")
    } else {
        run_cargo(&release_build_args(target.triple), options.version.as_deref(), false)?;
        target_dir.join(target.triple).join("release")
    };
    let setup_dir = target_dir.join("setup");
    run_cargo(
        &setup_build_args(target.triple, &setup_dir),
        options.version.as_deref(),
        true,
    )?;
    let release = target_dir.join(target.triple).join("release");
    let setup = setup_dir.join(target.triple).join("release").join(SETUP_EXE);
    let folder = options.out.join(target.arch).join("binaries");
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(|error| format!("cannot clear {}: {error}", folder.display()))?;
    }
    fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    for name in OWN_LIBRARIES {
        let source = release.join(name);
        fs::copy(&source, folder.join(name)).map_err(|error| format!("cannot copy {}: {error}", source.display()))?;
    }
    for name in PROGRAMS {
        let source = if name == SETUP_EXE {
            setup.clone()
        } else if name == SERVICE_EXE {
            service_release.join(name)
        } else {
            release.join(name)
        };
        fs::copy(&source, folder.join(name)).map_err(|error| format!("cannot copy {}: {error}", source.display()))?;
    }
    Ok(folder)
}

/// Adds every file below `folder` to `out` as `<prefix>/<relative path>`, in name order.
fn walk(folder: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(folder)
        .map_err(|error| format!("cannot read {}: {error}", folder.display()))?
        .collect::<Result<_, _>>()
        .map_err(|error| format!("cannot read {}: {error}", folder.display()))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let inner = format!("{prefix}/{name}");
        if kind.is_dir() {
            walk(&path, &inner, out)?;
        } else if kind.is_file() {
            out.push((inner, path));
        }
    }
    Ok(())
}

/// The CEF runtime: the files at the top of the dist that are not build material, and `locales/`.
fn cef_files(dist: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(dist)
        .map_err(|error| {
            format!(
                "cannot read {} (run cargo xtask fetch-engines): {error}",
                dist.display()
            )
        })?
        .collect::<Result<_, _>>()
        .map_err(|error| format!("cannot read {}: {error}", dist.display()))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !entry.path().is_file() || CEF_NOT_RUNTIME.contains(&lower.as_str()) || lower.ends_with(".lib") {
            continue;
        }
        files.push((name, entry.path()));
    }
    for required in CEF_REQUIRED {
        if !files.iter().any(|(name, _)| name == required) {
            return Err(format!("the CEF dist {} has no {required}", dist.display()));
        }
    }
    let before = files.len();
    walk(&dist.join("locales"), "locales", &mut files)?;
    if files.len() == before {
        return Err(format!("the CEF dist {} has no locales", dist.display()));
    }
    Ok(files)
}

/// The libVLC folder the player finds: `vlc/libvlc.dll`, `vlc/libvlccore.dll` and `vlc/plugins`.
fn vlc_files(dist: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    for name in ["libvlc.dll", "libvlccore.dll"] {
        let path = dist.join(name);
        if !path.is_file() {
            return Err(format!(
                "the libVLC dist {} has no {name} (run cargo xtask fetch-engines)",
                dist.display()
            ));
        }
        files.push((format!("vlc/{name}"), path));
    }
    let before = files.len();
    walk(&dist.join("plugins"), "vlc/plugins", &mut files)?;
    if files.len() == before {
        return Err(format!("the libVLC dist {} has no plugins", dist.display()));
    }
    Ok(files)
}

/// The license texts: Sucrose's GPL-3.0, libmpv's GPL-2.0 text (the `COPYING.txt` of the VLC archive, which the libmpv archive
/// lacks) with the source offer, CEF's license and credits, and VLC's text (D-028).
fn license_files(root: &Path, folders: &EngineFolders) -> Vec<(String, PathBuf)> {
    let vlc_copying = folders.vlc_dist.join("COPYING.txt");
    vec![
        (format!("{LICENSES}/Sucrose-GPL-3.0.txt"), root.join("LICENSE")),
        (format!("{LICENSES}/libmpv-GPL-2.0.txt"), vlc_copying.clone()),
        (
            format!("{LICENSES}/{SOURCE_OFFER}"),
            root.join("xtask").join("licenses").join(SOURCE_OFFER),
        ),
        (
            format!("{LICENSES}/CEF-LICENSE.txt"),
            folders.cef_dist.join("LICENSE.txt"),
        ),
        (
            format!("{LICENSES}/CEF-CREDITS.html"),
            folders.cef_dist.join("CREDITS.html"),
        ),
        (format!("{LICENSES}/libVLC-COPYING.txt"), vlc_copying),
    ]
}

/// Every file of the payload with the place it is read from: the programs, libmpv, CEF, libVLC, the licenses.
fn plan_payload(binaries: &Path, folders: &EngineFolders, root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files: Vec<(String, PathBuf)> = PROGRAMS
        .iter()
        .map(|name| ((*name).to_owned(), binaries.join(name)))
        .collect();
    files.extend(
        OWN_LIBRARIES
            .iter()
            .map(|name| ((*name).to_owned(), binaries.join(name))),
    );
    files.push(("libmpv-2.dll".to_owned(), folders.libmpv_dll.clone()));
    files.extend(cef_files(&folders.cef_dist)?);
    files.extend(vlc_files(&folders.vlc_dist)?);
    files.extend(license_files(root, folders));
    if let Some((name, path)) = files.iter().find(|(_, path)| !path.is_file()) {
        return Err(format!("{name} is missing: {} is not a file", path.display()));
    }
    Ok(files)
}

/// A string of the version resource of an image, read from the resource section (UTF-16, the key, padding, the value).
fn version_string(image: &[u8], key: &str) -> Option<String> {
    let resource = pe_imports::resource_bytes(image).ok()??;
    let needle: Vec<u8> = key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let at = resource
        .windows(needle.len())
        .position(|window| window == needle.as_slice())?
        + needle.len();
    let mut units = Vec::new();
    let mut words = resource[at..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair));
    let mut word = words.by_ref().find(|word| *word != 0)?;
    while word != 0 {
        units.push(word);
        word = words.next()?;
    }
    String::from_utf16(&units).ok()
}

/// Checks that an image is a program of this architecture with the product name and version of the package.
fn check_program(name: &str, image: &[u8], target: Target, version: &str) -> Result<(), String> {
    let machine = pe_imports::machine(image).map_err(|error| format!("{name}: {error}"))?;
    if machine != target.machine {
        return Err(format!(
            "{name} is built for {} and the package for {}",
            pe_imports::machine_name(machine),
            target.token.as_str()
        ));
    }
    let product = version_string(image, "ProductName");
    if product.as_deref() != Some("Sucrose") {
        return Err(format!("{name} has ProductName {product:?}, not \"Sucrose\""));
    }
    let product_version = version_string(image, "ProductVersion");
    if product_version.as_deref() != Some(version) {
        return Err(format!(
            "{name} has ProductVersion {product_version:?}, but the package is {version}"
        ));
    }
    Ok(())
}

/// The installer: the setup stub without a signature, then the payload of `plan_payload` and the trailer.
fn build_installer_image(
    target: Target,
    version: &str,
    binaries: &Path,
    folders: &EngineFolders,
    root: &Path,
) -> Result<Vec<u8>, String> {
    let files = plan_payload(binaries, folders, root)?;
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(files.len());
    for (name, path) in &files {
        let bytes = fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if PROGRAMS.contains(&name.as_str()) || OWN_LIBRARIES.contains(&name.as_str()) {
            check_program(name, &bytes, target, version).map_err(|reason| {
                format!(
                    "the programs in {} are not this package's: {reason}",
                    binaries.display()
                )
            })?;
        }
        loaded.push((name.clone(), bytes));
    }
    let stub = {
        let setup = loaded
            .iter()
            .find(|(name, _)| name == SETUP_EXE)
            .map(|(_, bytes)| bytes)
            .ok_or("the setup stub is not in the payload")?;
        pe_imports::strip_signature(setup).map_err(|error| format!("{SETUP_EXE}: {error}"))?
    };
    let entries: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    let payload = write_payload(version, target.token.as_str(), &entries)
        .map_err(|error| format!("cannot write the payload: {error}"))?;
    Ok(append_payload(&stub, &payload))
}

/// Writes the installer of `<out>/<arch>` from the four programs in `binaries`.
fn make_installer(options: &Options, version: &str, binaries: &Path) -> Result<PathBuf, String> {
    let target_dir = target_dir();
    let folders = fetch_engines::engine_folders(options.target.arch, &target_dir)?;
    let image = build_installer_image(options.target, version, binaries, &folders, &workspace_root())?;
    let folder = options.out.join(options.target.arch);
    fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    let path = folder.join(package_names(options.target, version).0);
    fs::write(&path, &image).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(path)
}

/// Writes the `.7z` holding `installer` at its root, next to a copy of the installer under `<out>/<arch>`.
fn make_archive(options: &Options, version: &str, installer: &Path) -> Result<(PathBuf, PathBuf), String> {
    let (installer_file, archive_file, _) = package_names(options.target, version);
    if installer.file_name().and_then(|name| name.to_str()) != Some(installer_file.as_str()) {
        return Err(format!(
            "{} is not named {installer_file}: the archive holds the installer under its release name",
            installer.display()
        ));
    }
    let folder = options.out.join(options.target.arch);
    fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    let placed = folder.join(&installer_file);
    if !same_path(installer, &placed) {
        fs::copy(installer, &placed).map_err(|error| format!("cannot copy {}: {error}", installer.display()))?;
    }
    let archive = folder.join(archive_file);
    if archive.exists() {
        fs::remove_file(&archive).map_err(|error| format!("cannot replace {}: {error}", archive.display()))?;
    }
    sevenz_rust2::compress_to_path(&placed, &archive).map_err(|error| format!("cannot write the archive: {error}"))?;
    Ok((placed, archive))
}

fn same_path(first: &Path, second: &Path) -> bool {
    match (fs::canonicalize(first), fs::canonicalize(second)) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

/// The development certificate of `--sign-dev`; never printed.
struct SignConfig {
    cert: String,
    password: String,
}

impl fmt::Debug for SignConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SignConfig { cert: <hidden>, password: <hidden> }")
    }
}

impl SignConfig {
    /// The two values; the error names the variable that is missing and never a value.
    fn from_values(cert: Option<String>, password: Option<String>) -> Result<Self, String> {
        let cert = cert
            .filter(|value| !value.is_empty())
            .ok_or(format!("{SIGN_CERT_ENV} is not set"))?;
        let password = password
            .filter(|value| !value.is_empty())
            .ok_or(format!("{SIGN_PASSWORD_ENV} is not set"))?;
        Ok(Self { cert, password })
    }

    fn from_env() -> Result<Self, String> {
        Self::from_values(std::env::var(SIGN_CERT_ENV).ok(), std::env::var(SIGN_PASSWORD_ENV).ok())
    }

    /// `text` with both values replaced, for output that comes from another program.
    fn redact(&self, text: &str) -> String {
        text.replace(&self.password, "<hidden>").replace(&self.cert, "<hidden>")
    }

    /// The `signtool sign` arguments for `files`. They hold the values, so they are only ever handed to the program.
    fn signtool_args(&self, files: &[PathBuf]) -> Vec<String> {
        let mut args: Vec<String> = [
            "sign",
            "/fd",
            "SHA256",
            "/tr",
            TIMESTAMP_URL,
            "/td",
            "SHA256",
            "/f",
            &self.cert,
            "/p",
            &self.password,
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        args.extend(files.iter().map(|file| file.display().to_string()));
        args
    }

    /// The message of a failed signing run: the program's own output with the values removed.
    fn failure(&self, files: &[PathBuf], output: &str) -> String {
        format!(
            "signtool failed on {} file(s): {}",
            files.len(),
            self.redact(output).trim()
        )
    }
}

/// The newest `signtool.exe` of the Windows SDK.
fn find_signtool() -> Result<PathBuf, String> {
    let kits = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .ok_or("ProgramFiles(x86) is not set")?
        .join("Windows Kits")
        .join("10")
        .join("bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(&kits)
        .map_err(|error| format!("the Windows SDK is not installed ({}: {error})", kits.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join("x64").join("signtool.exe").is_file())
        .collect();
    versions.sort();
    versions
        .pop()
        .map(|folder| folder.join("x64").join("signtool.exe"))
        .ok_or_else(|| format!("no signtool.exe below {}: install the Windows SDK", kits.display()))
}

/// Signs `files` with the development certificate (`--sign-dev`).
fn sign_files(files: &[PathBuf]) -> Result<(), String> {
    let config = SignConfig::from_env()?;
    if !Path::new(&config.cert).is_file() {
        return Err(format!("the file {SIGN_CERT_ENV} names does not exist"));
    }
    let signtool = find_signtool()?;
    println!("signing {} file(s) with the development certificate", files.len());
    let output = Command::new(signtool)
        .args(config.signtool_args(files))
        .output()
        .map_err(|error| format!("cannot run signtool: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Err(config.failure(files, &text))
}

/// `cargo xtask package ...`.
pub fn run(args: &[String]) -> ExitCode {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let version = match resolve_version(options.version.as_deref()) {
        Ok(version) => version,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if options.print_version {
        println!("{version}");
        return ExitCode::SUCCESS;
    }
    if !cfg!(windows) {
        eprintln!("package runs on Windows only");
        return ExitCode::FAILURE;
    }
    match execute(&options, &version) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("failed: {message}");
            ExitCode::FAILURE
        }
    }
}

fn describe(path: &Path) {
    let size = fs::metadata(path).map_or(0, |meta| meta.len());
    println!("{} ({size} bytes)", path.display());
}

fn execute(options: &Options, version: &str) -> Result<(), String> {
    let mut binaries = options.binaries.clone();
    if matches!(options.stage, Stage::All | Stage::Binaries) {
        let folder = build_binaries(options)?;
        if options.sign_dev {
            let programs: Vec<PathBuf> = PROGRAMS
                .iter()
                .chain(&OWN_LIBRARIES)
                .map(|name| folder.join(name))
                .collect();
            sign_files(&programs)?;
        }
        println!("programs: {}", folder.display());
        binaries = Some(folder);
    }
    let mut installer = options.installer.clone();
    if matches!(options.stage, Stage::All | Stage::Installer) {
        let folder = binaries.ok_or("no programs folder")?;
        let path = make_installer(options, version, &folder)?;
        if options.sign_dev {
            sign_files(std::slice::from_ref(&path))?;
        }
        describe(&path);
        installer = Some(path);
    }
    if matches!(options.stage, Stage::All | Stage::Archive) {
        let source = installer.ok_or("no installer")?;
        let (placed, archive) = make_archive(options, version, &source)?;
        describe(&placed);
        describe(&archive);
    }
    Ok(())
}

/// What a check found wrong.
#[derive(Debug, PartialEq, Eq)]
struct Failure {
    check: &'static str,
    reason: String,
}

fn fail<T>(check: &'static str, reason: impl Into<String>) -> Result<T, Failure> {
    Err(Failure {
        check,
        reason: reason.into(),
    })
}

/// The signer answer of one file: its trusted publisher, `None` when it carries no signature Windows trusts.
type SignerRead<'a> = &'a dyn Fn(&Path) -> Result<Option<String>, TrustError>;

fn is_pe_name(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".exe") || lower.ends_with(".dll")
}

fn read_prefix(path: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    File::open(path)?.take(MACHINE_PREFIX).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// What `verify_with` needs from the machine that verifies.
struct Rules<'a> {
    /// The KnownDLLs of this machine (`pe_imports::known_dlls`), for D-054's allow-list of the elevated helper; `None` where the list
    /// cannot be read (not Windows), which skips only that one check.
    known_dlls: Option<&'a [String]>,
    /// A release package: every program and library of Sucrose's own has to carry a signature Windows trusts from the Foundation
    /// (T-05-331). Off for development and CI packages, which are unsigned or self-signed.
    require_signed: bool,
}

/// The release rule for one of Sucrose's own files: its trusted signer is the Foundation's.
fn check_own_signer(path: &str, publisher: Option<&str>) -> Result<(), String> {
    match publisher {
        Some(text) if text.contains(FOUNDATION_PUBLISHER) => Ok(()),
        Some(text) => Err(format!(
            "{path} is signed by {text}, a release needs {FOUNDATION_PUBLISHER}"
        )),
        None => Err(format!(
            "{path} has no signature Windows trusts, a release needs {FOUNDATION_PUBLISHER}"
        )),
    }
}

/// D-054 on the files that ship: the elevated helper may import only KnownDLLs, `ntdll.dll` and API sets (when `known` is given), and
/// no library of Sucrose's own may import a Visual C++ runtime library (the lock screen DLL that LogonUI loads as SYSTEM links the
/// static runtime). The CI steps read the debug builds; this reads the release bytes of the package.
fn check_shipped_imports(
    helper: &[String],
    libraries: &[(&str, Vec<String>)],
    known: Option<&[String]>,
) -> Result<(), String> {
    if let Some(known) = known
        && let Err(refused) = pe_imports::check_against(helper, known)
    {
        return Err(format!(
            "{ELEVATE_EXE} imports {}: D-054 allows only KnownDLLs, ntdll.dll and API sets",
            refused.join(", ")
        ));
    }
    for (name, imports) in libraries {
        if let Err(refused) = pe_imports::check_no_vc_runtime(imports) {
            return Err(format!(
                "{name} imports {}: D-054 allows no Visual C++ runtime library there",
                refused.join(", ")
            ));
        }
    }
    Ok(())
}

/// Reads `installer` back: the trailer and payload, the file list, the machine type of every PE file, the version resource of the
/// programs, the static runtime of the setup and the signers. `scratch` is where the files are extracted for reading (removed by
/// the caller); nothing extracted is run.
fn verify_with(
    installer: &Path,
    scratch: &Path,
    signer: SignerRead<'_>,
    rules: &Rules<'_>,
) -> Result<Vec<String>, Failure> {
    let mut lines = Vec::new();
    let name = installer
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    let open = || {
        File::open(installer).map_err(|error| Failure {
            check: "trailer",
            reason: format!("cannot open {}: {error}", installer.display()),
        })
    };
    let trailer = read_trailer(&mut open()?).map_err(|error| Failure {
        check: "trailer",
        reason: error.to_string(),
    })?;
    let mut package = open_payload(open()?, &trailer).map_err(|error| Failure {
        check: "trailer",
        reason: error.to_string(),
    })?;
    let manifest: PackageManifest = package.manifest().clone();
    lines.push(format!(
        "ok trailer: payload of {} bytes at {}, SHA-256 matches; files.json lists {} files for {} {}",
        trailer.len,
        trailer.offset,
        manifest.files.len(),
        manifest.arch,
        manifest.version
    ));
    let Some(arch) = ArchToken::from_text(&manifest.arch) else {
        return fail(
            "architecture",
            format!("files.json names the architecture {:?}", manifest.arch),
        );
    };
    let Some(target) = TARGETS.iter().find(|target| target.token == arch).copied() else {
        return fail("architecture", format!("no package architecture {}", manifest.arch));
    };
    let expected = installer_name(arch, &manifest.version, Extension::Executable);
    if name != expected {
        return fail(
            "name",
            format!("the file is {name}, the legacy name of this package is {expected}"),
        );
    }
    lines.push(format!("ok name: {name}"));
    for program in PROGRAMS {
        if !manifest.files.iter().any(|entry| entry.path == program) {
            return fail("programs", format!("files.json does not list {program}"));
        }
    }
    for library in OWN_LIBRARIES {
        if !manifest.files.iter().any(|entry| entry.path == library) {
            return fail("programs", format!("files.json does not list {library}"));
        }
    }
    lines.push(format!(
        "ok programs: {} and {} are listed at the root",
        PROGRAMS.join(", "),
        OWN_LIBRARIES.join(", ")
    ));

    // Every listed file is read back through the package, which checks its size and SHA-256.
    let mut extracted: Vec<(String, PathBuf)> = Vec::new();
    for entry in &manifest.files {
        let path = scratch.join(&entry.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| Failure {
                check: "files",
                reason: format!("cannot create {}: {error}", parent.display()),
            })?;
        }
        let mut file = File::create(&path).map_err(|error| Failure {
            check: "files",
            reason: format!("cannot write {}: {error}", path.display()),
        })?;
        package.copy_file(&entry.path, &mut file).map_err(|error| Failure {
            check: "files",
            reason: format!("{}: {error}", entry.path),
        })?;
        file.flush().map_err(|error| Failure {
            check: "files",
            reason: format!("{}: {error}", entry.path),
        })?;
        extracted.push((entry.path.clone(), path));
    }
    lines.push(format!(
        "ok files: {} files match files.json (size and SHA-256)",
        extracted.len()
    ));

    // The installer is a PE image of the package's architecture too.
    let mut pe_files: Vec<(String, PathBuf)> = extracted.iter().filter(|(path, _)| is_pe_name(path)).cloned().collect();
    pe_files.push((name.clone(), installer.to_path_buf()));
    for (path, file) in &pe_files {
        let prefix = read_prefix(file).map_err(|error| Failure {
            check: "machine",
            reason: format!("{path}: {error}"),
        })?;
        match pe_imports::machine(&prefix) {
            Ok(machine) if machine == target.machine => {}
            Ok(machine) => {
                return fail(
                    "machine",
                    format!(
                        "{path} is built for {} and the package for {}",
                        pe_imports::machine_name(machine),
                        manifest.arch
                    ),
                );
            }
            Err(error) => return fail("machine", format!("{path}: {error}")),
        }
    }
    lines.push(format!(
        "ok machine: {} PE files are all {}",
        pe_files.len(),
        manifest.arch
    ));

    for program in PROGRAMS.iter().chain(&OWN_LIBRARIES).copied() {
        let Some((_, file)) = extracted.iter().find(|(path, _)| path == program) else {
            return fail("version", format!("{program} was not extracted"));
        };
        let image = fs::read(file).map_err(|error| Failure {
            check: "version",
            reason: format!("{program}: {error}"),
        })?;
        check_program(program, &image, target, &manifest.version).map_err(|reason| Failure {
            check: "version",
            reason,
        })?;
    }
    lines.push(format!(
        "ok version: the four programs and the lock screen DLL carry ProductName Sucrose and ProductVersion {}",
        manifest.version
    ));

    // The installer and the installed uninstaller start on a PC without the Visual C++ runtime.
    for (label, file) in [
        (name.as_str(), installer.to_path_buf()),
        (
            SETUP_EXE,
            extracted
                .iter()
                .find(|(path, _)| path == SETUP_EXE)
                .map(|(_, file)| file.clone())
                .unwrap_or_default(),
        ),
    ] {
        let image = fs::read(&file).map_err(|error| Failure {
            check: "imports",
            reason: format!("{label}: {error}"),
        })?;
        let names = pe_imports::imports(&image).map_err(|error| Failure {
            check: "imports",
            reason: format!("{label}: {error}"),
        })?;
        if let Err(refused) = pe_imports::check_no_vc_runtime(&names) {
            return fail("imports", format!("{label} imports {}", refused.join(", ")));
        }
    }
    lines.push("ok imports: the installer and the uninstaller import no Visual C++ runtime library".to_owned());

    // D-054 on the shipped helper and Sucrose's own libraries (the lock screen DLL).
    let imports_of = |label: &str| -> Result<Vec<String>, Failure> {
        let Some((_, file)) = extracted.iter().find(|(path, _)| path == label) else {
            return fail("imports", format!("{label} was not extracted"));
        };
        let image = fs::read(file).map_err(|error| Failure {
            check: "imports",
            reason: format!("{label}: {error}"),
        })?;
        pe_imports::imports(&image).map_err(|error| Failure {
            check: "imports",
            reason: format!("{label}: {error}"),
        })
    };
    let helper = imports_of(ELEVATE_EXE)?;
    let mut libraries = Vec::new();
    for library in OWN_LIBRARIES {
        libraries.push((library, imports_of(library)?));
    }
    check_shipped_imports(&helper, &libraries, rules.known_dlls).map_err(|reason| Failure {
        check: "imports",
        reason,
    })?;
    lines.push(format!(
        "ok imports: {}; {} import no Visual C++ runtime library",
        if rules.known_dlls.is_some() {
            format!("{ELEVATE_EXE} imports only KnownDLLs, ntdll.dll and API sets")
        } else {
            format!("note: this OS cannot read KnownDLLs, so the import allow-list of {ELEVATE_EXE} was not checked")
        },
        OWN_LIBRARIES.join(", ")
    ));

    // Signers. The plugin folders hold hundreds of upstream files: they are counted, every other file is listed.
    let mut unsupported = false;
    let mut plugins = 0_usize;
    for (path, file) in &pe_files {
        let sucrose = PROGRAMS.contains(&path.as_str()) || OWN_LIBRARIES.contains(&path.as_str()) || *path == name;
        let own_file = PROGRAMS.contains(&path.as_str()) || OWN_LIBRARIES.contains(&path.as_str());
        let publisher = match signer(file) {
            Ok(publisher) => publisher,
            Err(TrustError::Unsupported) => {
                if rules.require_signed && own_file {
                    return fail(
                        "signers",
                        format!("{path}: this OS has no Authenticode, so --require-signed cannot be proven here"),
                    );
                }
                unsupported = true;
                None
            }
            Err(error) => return fail("signers", format!("{path}: {error}")),
        };
        if rules.require_signed && own_file {
            check_own_signer(path, publisher.as_deref()).map_err(|reason| Failure {
                check: "signers",
                reason,
            })?;
        }
        if !sucrose
            && publisher
                .as_deref()
                .is_some_and(|text| text.contains(FOUNDATION_PUBLISHER))
        {
            return fail(
                "upstream",
                format!(
                    "{path} is an upstream file and is signed by {FOUNDATION_PUBLISHER}: the Foundation certificate signs Sucrose's own programs only"
                ),
            );
        }
        if path.starts_with("vlc/plugins/") {
            plugins += 1;
        } else {
            lines.push(format!(
                "signer {path}: {}",
                publisher.as_deref().unwrap_or("no signature Windows trusts")
            ));
        }
    }
    if plugins > 0 {
        lines.push(format!(
            "signer vlc/plugins: {plugins} files, none signed by {FOUNDATION_PUBLISHER}"
        ));
    }
    if unsupported {
        lines.push("note signers: this OS has no Authenticode, so no signer was read".to_owned());
    }
    if rules.require_signed {
        lines.push(format!(
            "ok signed: the four programs and the lock screen DLL are signed by {FOUNDATION_PUBLISHER}"
        ));
    }
    lines.push(format!(
        "ok upstream: no upstream file is signed by {FOUNDATION_PUBLISHER}"
    ));
    Ok(lines)
}

/// The installer and the `--require-signed` flag of `verify-package`, or `None` for any other argument list.
fn parse_verify_args(args: &[String]) -> Option<(&str, bool)> {
    match args {
        [installer] if installer != "--require-signed" => Some((installer, false)),
        [flag, installer] if flag == "--require-signed" && installer != "--require-signed" => Some((installer, true)),
        _ => None,
    }
}

/// `cargo xtask verify-package [--require-signed] <installer>`: one line per check, then `package ok <file name>` or
/// `package failed: <check>: <reason>`. `--require-signed` is for a release: every program and the lock screen DLL must carry the
/// Foundation's trusted signature (T-05-331); without it an unsigned or self-signed development package verifies.
pub fn run_verify(args: &[String]) -> ExitCode {
    let Some((installer, require_signed)) = parse_verify_args(args) else {
        eprintln!("usage: cargo xtask verify-package [--require-signed] <installer>");
        return ExitCode::FAILURE;
    };
    let installer = Path::new(installer);
    let scratch = target_dir().join(format!("package-verify-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let platform = sucrose_platform::current();
    let signer = |path: &Path| platform.authenticode_publisher(path);
    // The KnownDLLs list is the Windows registry's; a machine that cannot read it skips the helper's allow-list only.
    let known = if cfg!(windows) {
        match pe_imports::known_dlls() {
            Ok(known) => Some(known),
            Err(error) => {
                println!("package failed: imports: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };
    let rules = Rules {
        known_dlls: known.as_deref(),
        require_signed,
    };
    let result = verify_with(installer, &scratch, &signer, &rules);
    let _ = fs::remove_dir_all(&scratch);
    match result {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            let name = installer.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            println!("package ok {name}");
            ExitCode::SUCCESS
        }
        Err(failure) => {
            println!("package failed: {}: {}", failure.check, failure.reason);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use sucrose_update::release::{Asset, Channel, Choice, Release, choose};

    use super::*;

    /// A scratch folder removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-xtask-package-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const VERSION: &str = "26.11.22.1";

    fn put_u16(image: &mut [u8], at: usize, value: u16) {
        image[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u32(image: &mut [u8], at: usize, value: u32) {
        image[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }

    /// A small PE32+ image of `machine` with a `.rsrc` section that holds the product strings of `version` (when given), followed by
    /// `body` so that two images differ.
    fn fake_pe(machine: u16, version: Option<(&str, &str)>, body: &[u8]) -> Vec<u8> {
        let mut image = vec![0_u8; 0x400];
        image[0..2].copy_from_slice(b"MZ");
        put_u32(&mut image, 0x3C, 0x40);
        image[0x40..0x44].copy_from_slice(b"PE\0\0");
        put_u16(&mut image, 0x44, machine);
        put_u16(&mut image, 0x46, 1);
        put_u16(&mut image, 0x54, 240);
        let optional = 0x58;
        put_u16(&mut image, optional, 0x20B);
        put_u32(&mut image, optional + 108, 16);
        let mut data = Vec::new();
        if let Some((product, product_version)) = version {
            for (key, value) in [("ProductName", product), ("ProductVersion", product_version)] {
                data.extend(utf16(key));
                while data.len() % 4 != 0 {
                    data.push(0);
                }
                data.extend(utf16(value));
                while data.len() % 4 != 0 {
                    data.push(0);
                }
            }
            put_u32(&mut image, optional + 112 + 16, 0x1000);
            put_u32(
                &mut image,
                optional + 112 + 20,
                u32::try_from(data.len()).expect("small"),
            );
        }
        let table = optional + 240;
        image[table..table + 6].copy_from_slice(b".rsrc\0");
        put_u32(&mut image, table + 8, u32::try_from(data.len()).expect("small"));
        put_u32(&mut image, table + 12, 0x1000);
        put_u32(&mut image, table + 16, u32::try_from(data.len()).expect("small"));
        put_u32(&mut image, table + 20, 0x400);
        image.extend_from_slice(&data);
        image.extend_from_slice(body);
        image
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().expect("parent")).expect("create folder");
        fs::write(path, bytes).expect("write file");
    }

    /// The folders of a fake build for `target`: the four programs, the engine folders of `fetch-engines` and the files the licenses
    /// come from.
    struct Build {
        binaries: PathBuf,
        folders: EngineFolders,
        root: PathBuf,
    }

    fn lay_out(scratch: &Scratch, target: Target) -> Build {
        let binaries = scratch.0.join("binaries");
        for (index, name) in PROGRAMS.iter().enumerate() {
            let body = vec![u8::try_from(index).expect("small"); 64 + index];
            write_file(
                &binaries.join(name),
                &fake_pe(target.machine, Some(("Sucrose", VERSION)), &body),
            );
        }
        for (index, name) in OWN_LIBRARIES.iter().enumerate() {
            let body = vec![0xA0 + u8::try_from(index).expect("small"); 48];
            write_file(
                &binaries.join(name),
                &fake_pe(target.machine, Some(("Sucrose", VERSION)), &body),
            );
        }
        let engines = scratch.0.join("target");
        let folders = fetch_engines::engine_folders(target.arch, &engines).expect("pinned folders");
        write_file(&folders.libmpv_dll, &fake_pe(target.machine, None, b"mpv"));
        let cef = &folders.cef_dist;
        write_file(&cef.join("libcef.dll"), &fake_pe(target.machine, None, b"cef"));
        for name in ["icudtl.dat", "resources.pak"] {
            write_file(&cef.join(name), name.as_bytes());
        }
        write_file(&cef.join("chrome_elf.dll"), &fake_pe(target.machine, None, b"elf"));
        for name in [
            "CMakeLists.txt",
            "README.txt",
            "archive.json",
            "libcef.lib",
            "bootstrap.exe",
            "bootstrapc.exe",
            "LICENSE.txt",
            "CREDITS.html",
        ] {
            write_file(&cef.join(name), name.as_bytes());
        }
        write_file(&cef.join("include").join("cef_version.h"), b"header");
        write_file(&cef.join("locales").join("en-US.pak"), b"locale");
        let vlc = &folders.vlc_dist;
        write_file(&vlc.join("libvlc.dll"), &fake_pe(target.machine, None, b"vlc"));
        write_file(&vlc.join("libvlccore.dll"), &fake_pe(target.machine, None, b"core"));
        write_file(
            &vlc.join("plugins").join("audio").join("plugin.dll"),
            &fake_pe(target.machine, None, b"plugin"),
        );
        write_file(&vlc.join("COPYING.txt"), b"GPL 2");
        let root = scratch.0.join("root");
        write_file(&root.join("LICENSE"), b"GPL 3");
        write_file(&root.join("xtask").join("licenses").join(SOURCE_OFFER), b"offer");
        Build {
            binaries,
            folders,
            root,
        }
    }

    fn paths_of(image: &[u8]) -> Vec<String> {
        let trailer = read_trailer(&mut Cursor::new(image)).expect("trailer");
        let package = open_payload(Cursor::new(image), &trailer).expect("payload");
        package
            .manifest()
            .files
            .iter()
            .map(|entry| entry.path.clone())
            .collect()
    }

    #[test]
    fn the_payload_holds_the_lock_screen_dll_beside_the_programs() {
        let scratch = Scratch::new("payload-lock");
        let target = TARGETS[0];
        let build = lay_out(&scratch, target);
        let image =
            build_installer_image(target, VERSION, &build.binaries, &build.folders, &build.root).expect("installer");
        let paths = paths_of(&image);

        assert_eq!(OWN_LIBRARIES, ["sucrose_lockscreen.dll"]);
        for name in PROGRAMS.iter().chain(&OWN_LIBRARIES) {
            assert!(
                paths.iter().any(|path| path == name),
                "{name} is at the payload root: {paths:?}"
            );
        }
        assert!(
            !paths.iter().any(|path| path.contains("xtask")),
            "the development client is never packaged: {paths:?}"
        );
        // A DLL built for another architecture or with another product version is refused like a program.
        let wrong = fake_pe(TARGETS[1].machine, Some(("Sucrose", VERSION)), b"other machine");
        write_file(&build.binaries.join(OWN_LIBRARIES[0]), &wrong);
        assert!(
            build_installer_image(target, VERSION, &build.binaries, &build.folders, &build.root).is_err(),
            "the DLL of another machine type does not go into the package"
        );
        // The DLL is part of the package, so a missing one is named.
        fs::remove_file(build.binaries.join(OWN_LIBRARIES[0])).expect("remove the DLL");
        let error = build_installer_image(target, VERSION, &build.binaries, &build.folders, &build.root)
            .expect_err("a package without the DLL");
        assert!(error.contains(OWN_LIBRARIES[0]), "{error}");
    }

    #[test]
    fn the_payload_holds_the_four_exes_the_engines_and_the_licenses() {
        let scratch = Scratch::new("payload");
        let target = TARGETS[0];
        let build = lay_out(&scratch, target);
        let image =
            build_installer_image(target, VERSION, &build.binaries, &build.folders, &build.root).expect("installer");
        let paths = paths_of(&image);

        let mut root_exes: Vec<&str> = paths
            .iter()
            .map(String::as_str)
            .filter(|path| !path.contains('/') && path.ends_with(".exe"))
            .collect();
        root_exes.sort_unstable();
        let mut expected = PROGRAMS.to_vec();
        expected.sort_unstable();
        assert_eq!(root_exes, expected, "exactly the four programs at the payload root");

        for wanted in [
            "libmpv-2.dll",
            "libcef.dll",
            "icudtl.dat",
            "resources.pak",
            "chrome_elf.dll",
            "locales/en-US.pak",
            "vlc/libvlc.dll",
            "vlc/libvlccore.dll",
            "vlc/plugins/audio/plugin.dll",
            "licenses/Sucrose-GPL-3.0.txt",
            "licenses/libmpv-GPL-2.0.txt",
            "licenses/libmpv-source-offer.txt",
            "licenses/CEF-LICENSE.txt",
            "licenses/CEF-CREDITS.html",
            "licenses/libVLC-COPYING.txt",
        ] {
            assert!(
                paths.iter().any(|path| path == wanted),
                "{wanted} is in the payload: {paths:?}"
            );
        }
        for unwanted in [
            "CMakeLists.txt",
            "README.txt",
            "archive.json",
            "libcef.lib",
            "bootstrap.exe",
            "bootstrapc.exe",
            "LICENSE.txt",
            "CREDITS.html",
            "include/cef_version.h",
        ] {
            assert!(!paths.iter().any(|path| path == unwanted), "{unwanted} is not shipped");
        }

        // The setup program of the payload is the stub the installer starts with, without the overlay.
        let setup = fs::read(build.binaries.join(SETUP_EXE)).expect("setup");
        assert!(image.starts_with(&setup), "the installer starts with the setup stub");
        let trailer = read_trailer(&mut Cursor::new(&image[..])).expect("trailer");
        let mut package = open_payload(Cursor::new(&image[..]), &trailer).expect("payload");
        let mut copied = Vec::new();
        package.copy_file(SETUP_EXE, &mut copied).expect("copy");
        assert_eq!(copied, setup);
        assert_eq!(package.manifest().arch, "x64");
        assert_eq!(package.manifest().version, VERSION);
    }

    #[test]
    fn the_installer_and_archive_names_are_the_legacy_ones_for_each_arch() {
        let expected = [
            (
                TARGETS[0],
                "Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.1.exe",
                "Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.1.7z",
                "Sucrose_Bundle_x64_26.11.22.1.sig",
            ),
            (
                TARGETS[1],
                "Sucrose_Bundle_.NET_Framework_4.8_x86_26.11.22.1.exe",
                "Sucrose_Bundle_.NET_Framework_4.8_x86_26.11.22.1.7z",
                "Sucrose_Bundle_x86_26.11.22.1.sig",
            ),
            (
                TARGETS[2],
                "Sucrose_Bundle_.NET_Framework_4.8_ARM64_26.11.22.1.exe",
                "Sucrose_Bundle_.NET_Framework_4.8_ARM64_26.11.22.1.7z",
                "Sucrose_Bundle_ARM64_26.11.22.1.sig",
            ),
        ];
        let mut assets = Vec::new();
        for (target, exe, archive, signature) in expected {
            let names = package_names(target, VERSION);
            assert_eq!(names, (exe.to_owned(), archive.to_owned(), signature.to_owned()));
            for name in [exe, archive, signature] {
                assets.push(Asset {
                    name: name.to_owned(),
                    size: 10,
                    url: format!("https://example.invalid/{name}"),
                });
            }
        }
        let list = [Release {
            tag: "v26.11.22.1".to_owned(),
            prerelease: false,
            assets,
        }];
        let running = LegacyVersion::new(26, 11, 22, 0);
        for (target, exe, archive, signature) in expected {
            for (extension, wanted) in [(Extension::Executable, exe), (Extension::Compressed, archive)] {
                match choose(&list, Channel::Release, running, target.token, extension) {
                    Choice::Update {
                        installer,
                        signature: found,
                        ..
                    } => {
                        assert_eq!(installer.name, wanted);
                        assert_eq!(found.name, signature);
                    }
                    other => panic!("{} {extension:?}: {other:?}", target.arch),
                }
            }
        }
    }

    #[test]
    fn the_sign_variables_are_never_printed() {
        let cert = "C:\\secret-place\\dev-certificate.pfx";
        let password = "hunter2-not-a-real-password";
        let config = SignConfig::from_values(Some(cert.to_owned()), Some(password.to_owned())).expect("config");
        let shown = format!("{config:?} {config:#?}");
        assert!(!shown.contains(password) && !shown.contains(cert), "{shown}");

        // What another program printed is cleaned before it is shown.
        let output = format!("SignTool Error: cannot open {cert} with {password}\n");
        let message = config.failure(&[PathBuf::from("a.exe")], &output);
        assert!(!message.contains(password) && !message.contains(cert), "{message}");
        assert!(message.contains("signtool failed on 1 file(s)"));

        // A missing variable is named, a present one never is.
        let missing = SignConfig::from_values(Some(cert.to_owned()), None).expect_err("no password");
        assert!(
            missing.contains(SIGN_PASSWORD_ENV) && !missing.contains(cert),
            "{missing}"
        );
        let missing = SignConfig::from_values(None, Some(password.to_owned())).expect_err("no certificate");
        assert!(
            missing.contains(SIGN_CERT_ENV) && !missing.contains(password),
            "{missing}"
        );
        assert!(SignConfig::from_values(Some(String::new()), Some(password.to_owned())).is_err());

        // The values reach only the arguments handed to signtool, and the timestamp is RFC 3161.
        let args = config.signtool_args(&[PathBuf::from("a.exe")]);
        assert!(args.contains(&"/tr".to_owned()) && args.contains(&"/td".to_owned()));
        assert_eq!(args.last().map(String::as_str), Some("a.exe"));
    }

    #[test]
    fn the_release_build_names_its_packages_and_never_a_feature() {
        let args = release_build_args("x86_64-pc-windows-msvc");
        for forbidden in ["--workspace", "--features", "--all-features", "-F"] {
            assert!(!args.iter().any(|arg| arg == forbidden), "{forbidden}");
        }
        assert_eq!(&args[..4], ["build", "--release", "--target", "x86_64-pc-windows-msvc"]);
        let packages: Vec<&str> = args
            .windows(2)
            .filter(|pair| pair[0] == "-p")
            .map(|pair| pair[1].as_str())
            .collect();
        assert_eq!(
            packages,
            ["sucrose", "sucrose-portal", "sucrose-elevate", "sucrose-lockscreen"]
        );
        let setup = setup_build_args("i686-pc-windows-msvc", Path::new("target/setup"));
        assert!(setup.iter().any(|arg| arg == "sucrose-setup") && !setup.iter().any(|arg| arg == "--features"));
        assert_eq!(setup.last().map(String::as_str), Some("target/setup"));
    }

    #[test]
    fn only_the_trial_build_enables_update_trial() {
        let release = release_build_args("x86_64-pc-windows-msvc");
        for forbidden in ["update-trial", "--features", "--all-features", "--workspace", "-F"] {
            assert!(!release.iter().any(|arg| arg == forbidden), "{forbidden}");
        }
        let trial = trial_build_args("x86_64-pc-windows-msvc");
        assert_eq!(
            &trial[..4],
            ["build", "--release", "--target", "x86_64-pc-windows-msvc"]
        );
        let after = |flag: &str| {
            trial
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].as_str())
        };
        assert_eq!(after("--features"), Some("update-trial"));
        assert_eq!(after("--target-dir"), Some("target/update-trial"));
        assert_eq!(after("-p"), Some("sucrose"), "the trial build is the service alone");
        assert_eq!(trial.iter().filter(|arg| arg.as_str() == "-p").count(), 1);
        for forbidden in ["--all-features", "--workspace", "-F"] {
            assert!(!trial.iter().any(|arg| arg == forbidden), "{forbidden}");
        }
    }

    #[test]
    fn a_trial_package_goes_to_its_own_folder_unless_told_otherwise() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let trial = parse_args(&args(&["--arch", "x86_64", "--trial-update"])).expect("parses");
        assert!(trial.trial_update);
        assert!(trial.out.ends_with("package-trial"), "{:?}", trial.out);
        let given = parse_args(&args(&["--arch", "x86_64", "--trial-update", "--out", "somewhere"])).expect("parses");
        assert_eq!(given.out, PathBuf::from("somewhere"));
        let stage = [
            "--arch",
            "x86_64",
            "--trial-update",
            "--stage",
            "archive",
            "--installer",
            "x.exe",
        ];
        assert!(parse_args(&args(&stage)).is_err(), "a trial build makes programs");
        let plain = parse_args(&args(&["--arch", "x86_64"])).expect("parses");
        assert!(!plain.trial_update);
        assert!(plain.out.ends_with("package"), "{:?}", plain.out);
        let companions = trial_companion_args("x86_64-pc-windows-msvc");
        assert!(!companions.iter().any(|arg| arg == "--features" || arg == "sucrose"));
        // Every package carries the lock screen DLL, so the trial build has to build it with the trial version.
        for crate_name in ["sucrose-portal", "sucrose-elevate", "sucrose-lockscreen"] {
            assert!(
                companions.iter().any(|arg| arg == crate_name),
                "{crate_name}: {companions:?}"
            );
        }
    }

    #[test]
    fn the_four_programs_are_the_ones_the_setup_requires() {
        let source = fs::read_to_string(workspace_root().join("apps/sucrose-setup/src/layout.rs")).expect("layout.rs");
        let start = source.find("pub const REQUIRED_FILES").expect("REQUIRED_FILES");
        let block = &source[start..];
        let block = &block[..block.find("];").expect("end of the list")];
        let required: Vec<&str> = block.split('"').skip(1).step_by(2).collect();
        assert_eq!(required, PROGRAMS);
    }

    #[test]
    fn arguments_choose_the_stage_and_refuse_what_cannot_run() {
        let args = |list: &[&str]| list.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();
        let all = parse_args(&args(&["--arch", "aarch64"])).expect("defaults");
        assert_eq!(
            (all.stage, all.target.arch, all.sign_dev),
            (Stage::All, "aarch64", false)
        );
        let stage = parse_args(&args(&[
            "--arch",
            "i686",
            "--stage",
            "installer",
            "--binaries",
            "b",
            "--version",
            "26.1.2.3",
        ]))
        .expect("installer");
        assert_eq!(
            (stage.stage, stage.binaries.as_deref(), stage.version.as_deref()),
            (Stage::Installer, Some(Path::new("b")), Some("26.1.2.3"))
        );
        assert!(parse_args(&args(&["--arch", "x86_64", "--stage", "installer"])).is_err());
        assert!(parse_args(&args(&["--arch", "x86_64", "--stage", "archive"])).is_err());
        assert!(
            parse_args(&args(&[
                "--arch",
                "x86_64",
                "--stage",
                "archive",
                "--installer",
                "i.exe",
                "--sign-dev"
            ]))
            .is_err()
        );
        assert!(parse_args(&args(&["--arch", "arm"])).is_err());
        assert!(parse_args(&args(&["--arch", "x86_64", "--stage", "everything"])).is_err());
        assert!(parse_args(&args(&["--arch", "x86_64", "--publish"])).is_err());
    }

    #[test]
    fn the_version_is_four_numbers() {
        let workspace = LegacyVersion::from_cargo(env!("CARGO_PKG_VERSION")).expect("workspace version");
        assert_eq!(resolve_version(None), Ok(workspace.to_string()));
        assert_eq!(resolve_version(Some("26.11.22.9")), Ok("26.11.22.9".to_owned()));
        for bad in [
            "26.11.22",
            "26.11.22.9.1",
            "26.11.22.x",
            "26.011.22.9",
            "26.11.22.65536",
        ] {
            assert!(resolve_version(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_program_must_be_this_architectures_with_the_product_name_and_version() {
        let target = TARGETS[0];
        let good = fake_pe(target.machine, Some(("Sucrose", VERSION)), b"x");
        assert_eq!(check_program("sucrose.exe", &good, target, VERSION), Ok(()));
        let wrong_machine = fake_pe(pe_imports::MACHINE_ARM64, Some(("Sucrose", VERSION)), b"x");
        assert!(
            check_program("sucrose.exe", &wrong_machine, target, VERSION)
                .expect_err("machine")
                .contains("ARM64")
        );
        let wrong_name = fake_pe(target.machine, Some(("Other", VERSION)), b"x");
        assert!(
            check_program("sucrose.exe", &wrong_name, target, VERSION)
                .expect_err("name")
                .contains("ProductName")
        );
        let wrong_version = fake_pe(target.machine, Some(("Sucrose", "26.11.22.0")), b"x");
        assert!(
            check_program("sucrose.exe", &wrong_version, target, VERSION)
                .expect_err("version")
                .contains("ProductVersion")
        );
        let none = fake_pe(target.machine, None, b"x");
        assert!(check_program("sucrose.exe", &none, target, VERSION).is_err());
        assert_eq!(version_string(&good, "ProductName").as_deref(), Some("Sucrose"));
        assert_eq!(version_string(&good, "ProductVersion").as_deref(), Some(VERSION));
        assert_eq!(version_string(&none, "ProductName"), None);
    }

    fn verify(path: &Path, scratch: &Scratch, signer: SignerRead<'_>) -> Result<Vec<String>, Failure> {
        verify_signed(path, scratch, signer, false)
    }

    fn verify_signed(
        path: &Path,
        scratch: &Scratch,
        signer: SignerRead<'_>,
        require_signed: bool,
    ) -> Result<Vec<String>, Failure> {
        let extracted = scratch.0.join("extracted");
        let _ = fs::remove_dir_all(&extracted);
        let rules = Rules {
            known_dlls: Some(&[]),
            require_signed,
        };
        verify_with(path, &extracted, signer, &rules)
    }

    #[test]
    fn the_shipped_helper_and_lock_screen_imports_are_held_to_d_054() {
        let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let known = names(&["kernel32.dll", "advapi32.dll"]);
        let lock_screen = |imports: &[&str]| vec![("sucrose_lockscreen.dll", names(imports))];
        let clean = lock_screen(&["KERNEL32.dll", "ole32.dll"]);

        // KnownDLLs (any case), ntdll and API sets are allowed in the helper.
        let helper = names(&["KERNEL32.dll", "ntdll.dll", "api-ms-win-core-synch-l1-2-0.dll"]);
        assert_eq!(check_shipped_imports(&helper, &clean, Some(&known)), Ok(()));

        // A library of the App folder in the helper is named; without the KnownDLLs list the helper is not judged.
        let planted = names(&["kernel32.dll", "dbghelp.dll"]);
        let error = check_shipped_imports(&planted, &clean, Some(&known)).expect_err("planted import");
        assert!(
            error.contains("sucrose-elevate.exe") && error.contains("dbghelp.dll"),
            "{error}"
        );
        assert_eq!(check_shipped_imports(&planted, &clean, None), Ok(()));

        // A Visual C++ runtime import in the lock screen DLL is refused on every OS, also without the KnownDLLs list.
        for runtime in ["VCRUNTIME140.dll", "msvcp140.dll"] {
            let dll = lock_screen(&["kernel32.dll", runtime]);
            for known in [Some(known.as_slice()), None] {
                let error = check_shipped_imports(&helper, &dll, known).expect_err("runtime import");
                assert!(
                    error.contains("sucrose_lockscreen.dll") && error.contains(runtime),
                    "{error}"
                );
            }
        }
    }

    #[test]
    fn a_release_package_needs_the_foundation_signer_on_its_own_files() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert_eq!(parse_verify_args(&args(&["a.exe"])), Some(("a.exe", false)));
        assert_eq!(
            parse_verify_args(&args(&["--require-signed", "a.exe"])),
            Some(("a.exe", true))
        );
        for bad in [
            &[][..],
            &["--require-signed"],
            &["a.exe", "--require-signed"],
            &["a", "b"],
        ] {
            assert_eq!(parse_verify_args(&args(bad)), None, "{bad:?}");
        }

        assert_eq!(check_own_signer("sucrose.exe", Some("SignPath Foundation")), Ok(()));
        assert!(check_own_signer("sucrose.exe", Some("Someone Else")).is_err());
        assert!(
            check_own_signer("sucrose_lockscreen.dll", None)
                .expect_err("unsigned")
                .contains("sucrose_lockscreen.dll")
        );

        let scratch = Scratch::new("verify-signed");
        let target = TARGETS[2];
        let build = lay_out(&scratch, target);
        let installer = installer_of(&scratch, &build, target);
        let signed_by = |only: &'static [&'static str]| {
            move |path: &Path| {
                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
                Ok(only.contains(&name).then(|| "SignPath Foundation".to_owned()))
            }
        };

        // Every program and the DLL signed: a release passes. The default run does not ask for signatures at all.
        let all: &[&str] = &[
            "sucrose.exe",
            "sucrose-portal.exe",
            "sucrose-elevate.exe",
            "sucrose-setup.exe",
            "sucrose_lockscreen.dll",
        ];
        let lines = verify_signed(&installer, &scratch, &signed_by(all), true).expect("a signed release");
        assert!(lines.iter().any(|line| line.starts_with("ok signed:")), "{lines:?}");
        let unsigned = |_: &Path| Ok(None);
        verify(&installer, &scratch, &unsigned).expect("a development package may be unsigned");

        // The DLL alone unsigned, or one program unsigned, fails a release.
        let without_dll = &all[..4];
        let failure = verify_signed(&installer, &scratch, &signed_by(without_dll), true).expect_err("unsigned DLL");
        assert_eq!(failure.check, "signers");
        assert!(failure.reason.contains("sucrose_lockscreen.dll"), "{}", failure.reason);
        let without_helper = &[
            "sucrose.exe",
            "sucrose-portal.exe",
            "sucrose-setup.exe",
            "sucrose_lockscreen.dll",
        ];
        let failure =
            verify_signed(&installer, &scratch, &signed_by(without_helper), true).expect_err("unsigned helper");
        assert!(failure.reason.contains("sucrose-elevate.exe"), "{}", failure.reason);
        assert_eq!(
            verify_signed(&installer, &scratch, &unsigned, true)
                .expect_err("nothing signed")
                .check,
            "signers"
        );

        // A machine without Authenticode cannot prove a release, so the flag fails there instead of passing silently.
        let unsupported = |_: &Path| Err(TrustError::Unsupported);
        assert_eq!(
            verify_signed(&installer, &scratch, &unsupported, true)
                .expect_err("unsupported")
                .check,
            "signers"
        );
    }

    fn installer_of(scratch: &Scratch, build: &Build, target: Target) -> PathBuf {
        let image =
            build_installer_image(target, VERSION, &build.binaries, &build.folders, &build.root).expect("installer");
        let path = scratch.0.join(package_names(target, VERSION).0);
        fs::write(&path, image).expect("write installer");
        path
    }

    #[test]
    fn a_package_verifies_and_a_changed_or_foreign_one_does_not() {
        let scratch = Scratch::new("verify");
        let target = TARGETS[2];
        let build = lay_out(&scratch, target);
        let installer = installer_of(&scratch, &build, target);
        let unsigned = |_: &Path| Ok(None);

        let lines = verify(&installer, &scratch, &unsigned).expect("a good package");
        for check in [
            "trailer", "name", "programs", "files", "machine", "version", "imports", "upstream",
        ] {
            assert!(
                lines.iter().any(|line| line.starts_with(&format!("ok {check}:"))),
                "{check}: {lines:?}"
            );
        }
        assert!(lines.iter().any(|line| line.starts_with("signer sucrose.exe: ")));

        // An upstream file signed with the Foundation certificate is refused; the programs may be.
        let foundation = |path: &Path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            Ok(Some(
                if name == "libmpv-2.dll" {
                    "SignPath Foundation"
                } else {
                    "Someone Else"
                }
                .to_owned(),
            ))
        };
        let failure = verify(&installer, &scratch, &foundation).expect_err("upstream signed by the Foundation");
        assert_eq!(failure.check, "upstream");
        let programs_only = |path: &Path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            Ok(Some(
                if PROGRAMS.contains(&name) {
                    "SignPath Foundation"
                } else {
                    "Upstream"
                }
                .to_owned(),
            ))
        };
        verify(&installer, &scratch, &programs_only).expect("the Foundation may sign the programs");

        // A signature that no longer matches its file is a failure; no Authenticode on this OS only a note.
        let broken = |_: &Path| Err(TrustError::BadSignature);
        assert_eq!(
            verify(&installer, &scratch, &broken).expect_err("bad signature").check,
            "signers"
        );
        let unsupported = |_: &Path| Err(TrustError::Unsupported);
        let lines = verify(&installer, &scratch, &unsupported).expect("unsupported is a note");
        assert!(lines.iter().any(|line| line.starts_with("note signers:")));

        // A changed payload byte is found by the digest; a renamed installer is not the legacy name.
        let mut bytes = fs::read(&installer).expect("read");
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xFF;
        let changed = scratch.0.join("changed").join(package_names(target, VERSION).0);
        write_file(&changed, &bytes);
        assert_eq!(
            verify(&changed, &scratch, &unsigned).expect_err("changed").check,
            "trailer"
        );
        let renamed = scratch.0.join("renamed").join("Sucrose.exe");
        write_file(&renamed, &fs::read(&installer).expect("read"));
        assert_eq!(
            verify(&renamed, &scratch, &unsigned).expect_err("renamed").check,
            "name"
        );
        let plain = scratch.0.join("plain.exe");
        write_file(&plain, &fake_pe(target.machine, None, b"no payload"));
        assert_eq!(
            verify(&plain, &scratch, &unsigned).expect_err("no payload").check,
            "trailer"
        );
    }

    #[test]
    fn the_lock_screen_dll_is_one_of_sucroses_own_files_for_signing() {
        // The release workflow signs the DLL with the programs (D-064), so a Foundation signature on it is expected, never upstream.
        assert!(OWN_LIBRARIES.contains(&"sucrose_lockscreen.dll"));
        assert!(
            !PROGRAMS.contains(&"sucrose_lockscreen.dll"),
            "it is a library, not a program"
        );
        let scratch = Scratch::new("own-dll");
        let target = TARGETS[1];
        let build = lay_out(&scratch, target);
        let installer = installer_of(&scratch, &build, target);

        let own_only = |path: &Path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            Ok(Some(
                if PROGRAMS.contains(&name) || OWN_LIBRARIES.contains(&name) {
                    "SignPath Foundation"
                } else {
                    "Upstream"
                }
                .to_owned(),
            ))
        };
        let lines = verify(&installer, &scratch, &own_only).expect("the Foundation may sign Sucrose's own DLL");
        assert!(
            lines
                .iter()
                .any(|line| line == "signer sucrose_lockscreen.dll: SignPath Foundation"),
            "{lines:?}"
        );

        // The same signer on an upstream library is still refused.
        let upstream_too = |path: &Path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            Ok(Some(
                if name == "libmpv-2.dll" || OWN_LIBRARIES.contains(&name) {
                    "SignPath Foundation"
                } else {
                    "Upstream"
                }
                .to_owned(),
            ))
        };
        assert_eq!(
            verify(&installer, &scratch, &upstream_too)
                .expect_err("an upstream file signed by the Foundation")
                .check,
            "upstream"
        );
    }

    #[test]
    fn a_library_of_another_architecture_fails_the_machine_check() {
        let scratch = Scratch::new("machine");
        let target = TARGETS[0];
        let build = lay_out(&scratch, target);
        write_file(
            &build.folders.libmpv_dll,
            &fake_pe(pe_imports::MACHINE_I386, None, b"a 32-bit libmpv"),
        );
        let installer = installer_of(&scratch, &build, target);
        let failure = verify(&installer, &scratch, &|_: &Path| Ok(None)).expect_err("machine");
        assert_eq!(failure.check, "machine");
        assert!(
            failure.reason.contains("libmpv-2.dll") && failure.reason.contains("x86"),
            "{}",
            failure.reason
        );
    }

    #[test]
    fn programs_built_as_another_version_are_refused_before_the_payload_is_written() {
        let scratch = Scratch::new("stale");
        let target = TARGETS[0];
        let build = lay_out(&scratch, target);
        let error = build_installer_image(target, "26.11.22.2", &build.binaries, &build.folders, &build.root)
            .expect_err("stale");
        assert!(error.contains("ProductVersion"), "{error}");
        let missing = scratch.0.join("nowhere");
        assert!(build_installer_image(target, VERSION, &missing, &build.folders, &build.root).is_err());
    }
}

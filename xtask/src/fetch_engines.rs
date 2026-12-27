//! `cargo xtask fetch-engines`: download the pinned engine archives, check their SHA256, and put the files where the
//! builds read them (D-016, D-028, D-32).
//!
//! libmpv: extract the DLL and header, and place the DLL next to the development executables. CEF: extract the
//! whole dist as a tree under `target/engines/cef/<cef_version>/<os_arch>/`, the folder `cef-dll-sys` reads through
//! `CEF_PATH` (`.cargo/config.toml`), so no build script ever downloads CEF. On Windows, copy its runtime files (the
//! files at the top of the dist and `locales/`) next to the development executables on every run; on macOS, lay its
//! framework out in a small bundle beside them (`engines_mac`). libVLC: extract only the two
//! DLLs, the plugins, the headers and the license of the one top folder under `target/engines/vlc/<arch>/dist/`, and
//! copy the DLLs and `plugins/` into a `vlc` folder next to the development executables (D-028, D-047). The Windows
//! libmpv rows also extract the render API headers next to `client.h`.
//!
//! macOS libmpv is a set of dylibs in one 7z (`layout = "dylibs"`, 06-CONTEXT D-39): every dylib is checked against the
//! SHA256 list inside the archive, extracted to `target/engines/mpv-macos/<arch>/dist/` and copied whole into an `mpv`
//! folder next to the development executables. macOS libVLC is VideoLAN's dmg (06-CONTEXT D-54): after its hash matched
//! it is opened on a macOS host only, the two libraries and the plugins are extracted to
//! `target/engines/vlc-macos/<arch>/dist/` and copied into the `vlc` folder, the same shape as on Windows
//! (`engines_mac`). A pin names its OS; only the pins of the chosen OS are fetched (`--os`, default this machine's), and
//! only the pins of this machine's OS are placed.
//!
//! The now playing reader of macOS (`layout = "source"`, 06-CONTEXT D-43) is the one pin that is not a binary: the
//! archive of its source is checked on every machine and compiled on a macOS host only, and the result is placed as
//! `media-remote/` next to the development executables (`media_adapter`).
//!
//! The pins live in `xtask/engines.toml`. Nothing is written outside `target/`, and nothing from an archive is
//! trusted before its hash matches: a mismatch deletes the file and fails.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use bzip2::read::BzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sucrose_engine::mach_o;
use sucrose_engine_vlc::vlccore::SYMBOLS as VLC_CORE_SYMBOLS;
use sucrose_platform::Arch;

use crate::{engines_mac, media_adapter};

/// The pin manifest, compiled in so the task works from any working directory.
const MANIFEST: &str = include_str!("../engines.toml");
/// Architectures the manifest may pin on Windows (D-027).
const WINDOWS_ARCHES: [&str; 3] = ["x86_64", "i686", "aarch64"];
/// Architectures the manifest may pin on macOS: the universal package and the two single-architecture ones (06-CONTEXT
/// D-05).
const MACOS_ARCHES: [&str; 3] = ["universal", "aarch64", "x86_64"];
/// The list of SHA256 values inside a macOS dylibs archive, one line per dylib.
const DYLIB_MANIFEST: &str = "MANIFEST.sha256";
/// The files a dylibs archive may hold beside its dylibs and [`DYLIB_MANIFEST`].
const DYLIB_TEXTS: [&str; 2] = ["LICENSES.md", "SOURCE.txt"];
/// Engines the manifest may pin.
const ENGINES: [&str; 4] = ["libmpv", "cef", "libvlc", media_adapter::NAME];
/// The files whose absence means an extracted libVLC dist (or a placed `vlc` folder) is not usable.
const VLC_REQUIRED_FILES: [&str; 2] = ["libvlc.dll", "libvlccore.dll"];
/// The same of a macOS dist.
const VLC_REQUIRED_FILES_MACOS: [&str; 2] = ["libvlc.dylib", "libvlccore.dylib"];
/// Written into the cache folder once the archive is verified and extracted.
const MARKER: &str = ".verified";
// CI caches the extracted CEF dist under the cef-dist-vN key in .github/workflows/rust.yml, which hashes only
// xtask/engines.toml: bump N in the same commit when the extracted tree (CEF_REQUIRED, CEF_TOP_ENTRIES, install_cef,
// extract_cef), archive.json, the .verified marker or fetch_cef's up-to-date check changes.
/// The CEF files whose absence means the extracted tree of a Windows dist is not usable; the first one is its library.
const CEF_REQUIRED: [&str; 4] = [
    "libcef.dll",
    "libcef.lib",
    "CMakeLists.txt",
    "include/cef_api_versions.h",
];
/// The same for a macOS dist, which also needs a V8 context snapshot (its name carries the processor).
const CEF_REQUIRED_MACOS: [&str; 7] = [
    "Chromium Embedded Framework.framework/Chromium Embedded Framework",
    "Chromium Embedded Framework.framework/Resources/icudtl.dat",
    "Chromium Embedded Framework.framework/Resources/resources.pak",
    "CMakeLists.txt",
    "cmake/cef_variables.cmake",
    "include/cef_api_versions.h",
    "libcef_dll/CMakeLists.txt",
];
/// Top-level entries of the CEF archive that are copied as they are (the rest is dropped).
const CEF_TOP_ENTRIES: [&str; 7] = [
    "CMakeLists.txt",
    "CREDITS.html",
    "LICENSE.txt",
    "README.txt",
    "cmake",
    "include",
    "libcef_dll",
];

/// One pinned engine archive from `engines.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct Pin {
    name: String,
    /// `windows` or `macos`; absent means `windows`.
    os: Option<String>,
    arch: String,
    url: String,
    sha256: String,
    size: u64,
    license: String,
    // libmpv rows
    file: Option<String>,
    header: Option<String>,
    upstream_repo: Option<String>,
    upstream_tag: Option<String>,
    upstream_commit: Option<String>,
    mpv_version: Option<String>,
    client_api: Option<String>,
    // cef rows
    version: Option<String>,
    upstream_sha1: Option<String>,
    layout: Option<String>,
    // macOS libmpv rows (layout "dylibs")
    snapshot: Option<String>,
    source: Option<String>,
    files: Option<u32>,
}

/// The machine xtask runs on, as the manifest names it; `None` for an OS or architecture with no pins.
#[derive(Debug, Clone, Copy)]
struct Host<'a> {
    os: Option<&'a str>,
    arch: Option<&'a str>,
}

#[derive(Deserialize)]
struct Manifest {
    engine: Vec<Pin>,
}

/// The `archive.json` that `download-cef` (and so `cef-dll-sys`) reads to check the dist version.
#[derive(Serialize)]
struct ArchiveJson<'a> {
    #[serde(rename = "type")]
    file_type: &'a str,
    name: &'a str,
    sha1: &'a str,
}

fn text(field: &Option<String>) -> &str {
    field.as_deref().unwrap_or_default()
}

impl Pin {
    /// The archive file name, the last segment of the URL.
    fn asset(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or(&self.url)
    }

    fn os(&self) -> &str {
        self.os.as_deref().unwrap_or("windows")
    }

    /// A set of dylibs in one archive: the macOS libmpv rows.
    fn is_dylibs(&self) -> bool {
        self.os() == "macos" && self.layout.as_deref() == Some("dylibs")
    }

    fn is_cef(&self) -> bool {
        self.name == "cef"
    }

    fn is_libvlc(&self) -> bool {
        self.name == "libvlc"
    }

    /// An archive of source that is built rather than unpacked: the now playing reader. Its one row is universal and
    /// serves a Mac of either processor.
    fn is_source(&self) -> bool {
        self.layout.as_deref() == Some("source")
    }

    /// The two libraries of a libVLC dist of this pin's OS.
    fn vlc_libraries(&self) -> &'static [&'static str; 2] {
        if self.os() == "macos" {
            &VLC_REQUIRED_FILES_MACOS
        } else {
            &VLC_REQUIRED_FILES
        }
    }

    /// The single folder every entry of the libVLC archive lives in: `vlc-<version>`.
    fn vlc_top_folder(&self) -> String {
        format!("vlc-{}", text(&self.version))
    }

    /// The libmpv DLL name inside the archive.
    fn file(&self) -> &str {
        text(&self.file)
    }

    /// The libmpv header path inside the archive.
    fn header(&self) -> &str {
        text(&self.header)
    }

    /// The render API headers of a Windows libmpv archive: `render.h` and `render_gl.h` in the folder of `client.h`.
    fn render_headers(&self) -> [String; 2] {
        let folder = self
            .header()
            .rsplit_once('/')
            .map_or(String::new(), |(folder, _)| format!("{folder}/"));
        ["render.h", "render_gl.h"].map(|name| format!("{folder}{name}"))
    }

    fn describe(&self) -> String {
        if self.is_source() {
            return format!(
                "{} {} (source of {} @ {}, {})",
                self.name,
                text(&self.upstream_tag),
                text(&self.upstream_repo),
                text(&self.upstream_commit),
                self.license
            );
        }
        if self.is_cef() {
            return format!(
                "cef {} (sha1 {}, {})",
                text(&self.version),
                text(&self.upstream_sha1),
                self.license
            );
        }
        if self.is_libvlc() {
            return format!("libvlc {} ({})", text(&self.version), self.license);
        }
        if self.is_dylibs() {
            return format!(
                "libmpv {} (IINA dylibs snapshot {}, {} files, {})",
                text(&self.mpv_version),
                text(&self.snapshot),
                self.files.unwrap_or_default(),
                self.license
            );
        }
        format!(
            "{} {} (client API {}, {} {} @ {}, {})",
            self.name,
            text(&self.mpv_version),
            text(&self.client_api),
            text(&self.upstream_repo),
            text(&self.upstream_tag),
            text(&self.upstream_commit),
            self.license
        )
    }

    /// The CEF archive's real file name: the URL spells `+` as `%2B`.
    fn cef_archive_name(&self) -> String {
        self.asset().replace("%2B", "+").replace("%2b", "+")
    }

    /// The single folder every entry of the CEF archive lives in: the archive name without `.tar.bz2`.
    fn cef_top_folder(&self) -> String {
        let name = self.cef_archive_name();
        name.strip_suffix(".tar.bz2").map_or(name.clone(), str::to_owned)
    }

    /// The version folder `cef-dll-sys` joins to `CEF_PATH`: the crate's build metadata, `156.0.31`.
    fn cef_version_folder(&self) -> &str {
        text(&self.version).split('+').next().unwrap_or_default()
    }

    /// The os/arch folder `download-cef` names the dist after (`OsAndArch`), e.g. `cef_windows_x86_64`.
    fn cef_os_arch(&self) -> &'static str {
        match (self.os(), self.arch.as_str()) {
            ("macos", "aarch64") => "cef_macos_aarch64",
            ("macos", _) => "cef_macos_x86_64",
            (_, "i686") => "cef_windows_x86",
            (_, "aarch64") => "cef_windows_aarch64",
            _ => "cef_windows_x86_64",
        }
    }

    /// The files an extracted CEF dist of this pin must hold; the first one is the library that is loaded.
    fn cef_required(&self) -> &'static [&'static str] {
        if self.os() == "macos" {
            &CEF_REQUIRED_MACOS
        } else {
            &CEF_REQUIRED
        }
    }
}

/// Parses and checks the pin manifest: known engines and architectures once each, HTTPS URLs, hashes, the fields each
/// engine needs, safe file names.
pub fn parse_manifest(text_in: &str) -> Result<Vec<Pin>, String> {
    let manifest: Manifest = toml::from_str(text_in).map_err(|e| format!("engines.toml: {e}"))?;
    let mut seen: Vec<(&str, &str, &str)> = Vec::new();
    for pin in &manifest.engine {
        let (name, os, arch) = (pin.name.as_str(), pin.os(), pin.arch.as_str());
        if !ENGINES.contains(&name) {
            return Err(format!("engines.toml: unknown engine '{name}'"));
        }
        if name == media_adapter::NAME && os != "macos" {
            return Err(format!("engines.toml: {name} {arch}: os must be \"macos\""));
        }
        let arches = match os {
            "windows" => WINDOWS_ARCHES,
            "macos" => MACOS_ARCHES,
            other => return Err(format!("engines.toml: unknown os '{other}'")),
        };
        if !arches.contains(&arch) {
            return Err(format!("engines.toml: unknown arch '{arch}'"));
        }
        if seen.contains(&(name, os, arch)) {
            return Err(format!("engines.toml: {name} {os} arch '{arch}' is pinned twice"));
        }
        seen.push((name, os, arch));
        if !pin.url.starts_with("https://") || pin.asset().is_empty() {
            return Err(format!(
                "engines.toml: {name} {arch}: url must be an https URL ending in the archive name"
            ));
        }
        if !is_lower_hex(&pin.sha256, 64) {
            return Err(format!(
                "engines.toml: {name} {arch}: sha256 must be 64 lowercase hex digits"
            ));
        }
        if pin.size == 0 {
            return Err(format!(
                "engines.toml: {name} {arch}: size must be the archive size in bytes"
            ));
        }
        if os == "macos" {
            check_macos_pin(pin)?;
            continue;
        }
        if name == "cef" {
            check_cef_pin(pin, &format!("cef {arch}"))?;
            continue;
        }
        if name == "libvlc" {
            if text(&pin.version).is_empty() {
                return Err(format!("engines.toml: libvlc {arch}: version is required"));
            }
            if pin.layout.as_deref() != Some("vlc") {
                return Err(format!("engines.toml: libvlc {arch}: layout must be \"vlc\""));
            }
            if !pin.asset().ends_with(".7z") {
                return Err(format!("engines.toml: libvlc {arch}: url must name a .7z archive"));
            }
            continue;
        }
        for (field, value) in [
            ("file", &pin.file),
            ("header", &pin.header),
            ("mpv_version", &pin.mpv_version),
            ("client_api", &pin.client_api),
            ("upstream_repo", &pin.upstream_repo),
            ("upstream_tag", &pin.upstream_tag),
            ("upstream_commit", &pin.upstream_commit),
        ] {
            if text(value).is_empty() {
                return Err(format!("engines.toml: libmpv {arch}: {field} is required"));
            }
        }
        for path in [pin.file(), pin.header()] {
            let safe = !path.is_empty()
                && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)))
                && !path.contains('\\');
            if !safe {
                return Err(format!("engines.toml: {arch}: '{path}' must be a plain relative path"));
            }
        }
    }
    Ok(manifest.engine)
}

/// The fields a CEF row needs, on either OS; `row` names it in the refusal.
fn check_cef_pin(pin: &Pin, row: &str) -> Result<(), String> {
    let refuse = |what: &str| Err(format!("engines.toml: {row}: {what}"));
    if text(&pin.version).is_empty() {
        return refuse("version is required");
    }
    if !is_lower_hex(text(&pin.upstream_sha1), 40) {
        return refuse("upstream_sha1 must be 40 lowercase hex digits");
    }
    if pin.layout.as_deref() != Some("tree") {
        return refuse("layout must be \"tree\"");
    }
    if !pin.asset().ends_with(".tar.bz2") {
        return refuse("url must name a .tar.bz2 archive");
    }
    Ok(())
}

/// The fields a macOS row needs: libmpv a set of dylibs, CEF a tree, libVLC a dmg, the now playing reader its source.
fn check_macos_pin(pin: &Pin) -> Result<(), String> {
    let (name, arch) = (pin.name.as_str(), pin.arch.as_str());
    if name == media_adapter::NAME {
        let refuse = |what: &str| Err(format!("engines.toml: {name} {arch}: {what}"));
        if pin.layout.as_deref() != Some("source") {
            return refuse("layout must be \"source\"");
        }
        if arch != "universal" {
            return refuse("arch must be universal");
        }
        if text(&pin.upstream_tag).is_empty() {
            return refuse("upstream_tag is required");
        }
        if !is_lower_hex(text(&pin.upstream_commit), 40) {
            return refuse("upstream_commit must be 40 lowercase hex digits");
        }
        // The archive GitHub makes of a commit is addressed by the commit alone.
        if pin.asset() != text(&pin.upstream_commit) {
            return refuse("url must end in the commit");
        }
        return Ok(());
    }
    if name == "cef" {
        // CEF publishes one archive per processor; the universal framework is merged when the package is built.
        if arch == "universal" {
            return Err("engines.toml: cef macos universal: arch must be aarch64 or x86_64".to_owned());
        }
        return check_cef_pin(pin, &format!("cef macos {arch}"));
    }
    if name == "libvlc" {
        let refuse = |what: &str| Err(format!("engines.toml: libvlc macos {arch}: {what}"));
        if text(&pin.version).is_empty() {
            return refuse("version is required");
        }
        if pin.layout.as_deref() != Some("dmg") {
            return refuse("layout must be \"dmg\"");
        }
        if !pin.asset().ends_with(".dmg") {
            return refuse("url must name a .dmg archive");
        }
        return Ok(());
    }
    let refuse = |what: &str| Err(format!("engines.toml: libmpv macos {arch}: {what}"));
    if pin.layout.as_deref() != Some("dylibs") {
        return refuse("layout must be \"dylibs\"");
    }
    if !pin.asset().ends_with(".7z") {
        return refuse("url must name a .7z archive");
    }
    if !is_plain_dylib_name(pin.file()) {
        return refuse("file must be a plain name ending in .dylib");
    }
    if text(&pin.mpv_version).is_empty() {
        return refuse("mpv_version is required");
    }
    if !is_date(text(&pin.snapshot)) {
        return refuse("snapshot must be a date (YYYY-MM-DD)");
    }
    if !text(&pin.source).starts_with("https://") {
        return refuse("source must be an https URL");
    }
    if pin.files.is_none_or(|files| files == 0) {
        return refuse("files must be the number of dylibs");
    }
    Ok(())
}

/// Whether `value` has the shape `YYYY-MM-DD`.
fn is_date(value: &str) -> bool {
    value.len() == 10
        && value.bytes().enumerate().all(|(at, b)| {
            if at == 4 || at == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Whether `name` is the file name of a dylib and nothing more: no folder, no `..`, no hidden file.
pub(crate) fn is_plain_dylib_name(name: &str) -> bool {
    name.len() > ".dylib".len()
        && name.ends_with(".dylib")
        && !name.starts_with('.')
        && !name.contains("..")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

fn is_lower_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// One line naming the pinned build of an engine for an architecture, for provenance comments in generated files.
#[cfg(feature = "bindgen")]
pub fn pin_summary(engine: &str, arch: &str) -> Result<String, String> {
    let pins = parse_manifest(MANIFEST)?;
    pins.iter()
        .find(|p| p.name == engine && p.os() == "windows" && p.arch == arch)
        .map(Pin::describe)
        .ok_or_else(|| format!("no {engine} pin for arch '{arch}'"))
}

/// Hashes the whole file and compares it with the expected lowercase hex SHA256.
pub fn verify_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let name = path
        .file_name()
        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let actual = file_sha256(path)?;
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(format!("sha256 mismatch for {name}: expected {expected}, got {actual}"))
    }
}

/// The lowercase hex SHA256 of a whole file.
pub(crate) fn file_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 16];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Maps a `std::env::consts::ARCH` value to the architecture names used in the manifest.
fn arch_for(consts_arch: &str) -> Option<&'static str> {
    match consts_arch {
        "x86_64" => Some("x86_64"),
        "x86" => Some("i686"),
        "aarch64" => Some("aarch64"),
        _ => None,
    }
}

/// The manifest architecture of the machine running xtask.
fn host_arch() -> Option<&'static str> {
    arch_for(std::env::consts::ARCH)
}

/// Maps a `std::env::consts::OS` value to the OS names used in the manifest.
fn os_for(consts_os: &str) -> Option<&'static str> {
    match consts_os {
        "windows" => Some("windows"),
        "macos" => Some("macos"),
        _ => None,
    }
}

/// The manifest OS of the machine running xtask.
fn host_os() -> Option<&'static str> {
    os_for(std::env::consts::OS)
}

/// The Rust target triple whose build folder holds the executables of an OS and architecture. `universal` is a package,
/// not a build target.
fn triple(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        ("windows", "i686") => Some("i686-pc-windows-msvc"),
        ("windows", "aarch64") => Some("aarch64-pc-windows-msvc"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        _ => None,
    }
}

/// Folders that should receive the runtime files of a pin of `os` and `arch`: none on a machine of another OS;
/// otherwise `target/debug` (always) and `target/release` (when it exists) for the host architecture and for
/// `universal`, and `target/<triple>/{debug,release}` where they already exist.
fn destinations(target_dir: &Path, os: &str, arch: &str, host: Host) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if host.os != Some(os) {
        return folders;
    }
    if arch == "universal" || host.arch == Some(arch) {
        folders.push(target_dir.join("debug"));
        let release = target_dir.join("release");
        if release.is_dir() {
            folders.push(release);
        }
    }
    if let Some(triple) = triple(os, arch) {
        for profile in ["debug", "release"] {
            let folder = target_dir.join(triple).join(profile);
            if folder.is_dir() {
                folders.push(folder);
            }
        }
    }
    folders
}

/// Command line of the task.
struct Options {
    /// `None` means the host OS.
    os: Option<String>,
    /// `None` means the host architecture; `Some("all")` every pinned one.
    arch: Option<String>,
    /// `None` means every pinned engine; otherwise one name of [`ENGINES`].
    engine: Option<String>,
    from: Option<PathBuf>,
    /// Download (or take `--from`), check the size, print the SHA256 and stop.
    print_sha256: bool,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        os: None,
        arch: None,
        engine: None,
        from: None,
        print_sha256: false,
    };
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let mut value = |name: &str| rest.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match flag.as_str() {
            "--os" => {
                let os = value("--os")?;
                if os != "windows" && os != "macos" {
                    return Err(format!("unknown os '{os}'; use windows or macos"));
                }
                options.os = Some(os);
            }
            "--arch" => options.arch = Some(value("--arch")?),
            "--engine" => {
                let engine = value("--engine")?;
                if engine != "all" && !ENGINES.contains(&engine.as_str()) {
                    return Err(format!(
                        "unknown engine '{engine}'; use libmpv, cef, libvlc, {} or all",
                        media_adapter::NAME
                    ));
                }
                options.engine = (engine != "all").then_some(engine);
            }
            "--from" => options.from = Some(PathBuf::from(value("--from")?)),
            "--print-sha256" => options.print_sha256 = true,
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(options)
}

/// `cargo xtask fetch-engines [--engine libmpv|cef|libvlc|mediaremote-adapter|all] [--os windows|macos] [--arch x86_64|i686|aarch64|universal|all]
/// [--from <archive>] [--print-sha256]`.
pub fn run(args: &[String]) -> ExitCode {
    match fetch(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("failed: {message}");
            ExitCode::FAILURE
        }
    }
}

/// The pins a command line asks for: the chosen engine (default every one) for the chosen OS (default the host's) and
/// architecture (default the host's, `all` for every pinned one). A source pin is one universal build: every processor of
/// a Mac picks it.
fn select<'a>(pins: &'a [Pin], options: &Options, host: Host) -> Result<Vec<&'a Pin>, String> {
    let os = match options.os.as_deref() {
        Some(os) => os,
        None => host.os.ok_or("this machine's OS has no pins; pass --os")?,
    };
    let arch = match options.arch.as_deref() {
        Some("all") => None,
        Some(arch) => Some(arch),
        None => Some(host.arch.ok_or("this machine's architecture has no pin; pass --arch")?),
    };
    let wanted: Vec<&Pin> = pins
        .iter()
        .filter(|p| p.os() == os)
        .filter(|p| options.engine.as_deref().is_none_or(|engine| p.name == engine))
        .filter(|p| arch.is_none_or(|arch| p.arch == arch || (p.is_source() && MACOS_ARCHES.contains(&arch))))
        .collect();
    if wanted.is_empty() {
        return Err(format!(
            "no {os} pin for engine '{}' and arch '{}'",
            options.engine.as_deref().unwrap_or("all"),
            arch.unwrap_or("all")
        ));
    }
    Ok(wanted)
}

fn fetch(args: &[String]) -> Result<(), String> {
    let options = parse_args(args)?;
    let pins = parse_manifest(MANIFEST)?;
    let host = Host {
        os: host_os(),
        arch: host_arch(),
    };
    let wanted = select(&pins, &options, host)?;
    if options.from.is_some() && wanted.len() != 1 {
        return Err("--from needs a single --engine and a single --arch".to_owned());
    }

    let target_dir = crate::target_dir();
    for pin in wanted {
        if options.print_sha256 {
            print_sha256(pin, options.from.as_deref(), &target_dir)?;
        } else if pin.is_source() {
            fetch_media_adapter(
                pin,
                options.from.as_deref(),
                &target_dir,
                host,
                &media_adapter::AppleTools,
            )?;
        } else if pin.is_dylibs() {
            fetch_libmpv_dylibs(pin, options.from.as_deref(), &target_dir, host)?;
        } else if pin.is_cef() {
            fetch_cef(pin, options.from.as_deref(), &target_dir, host)?;
        } else if pin.is_libvlc() {
            fetch_libvlc(pin, options.from.as_deref(), &target_dir, host)?;
        } else {
            fetch_libmpv(pin, options.from.as_deref(), &target_dir, host)?;
        }
    }
    Ok(())
}

/// Where the files of a macOS libmpv pin live: the archive, the extracted `dist` and the `.verified` marker.
fn dylibs_cache_dir(pin: &Pin, target_dir: &Path) -> PathBuf {
    target_dir.join("engines").join("mpv-macos").join(&pin.arch)
}

/// Where the archive and the builds of the now playing reader live.
fn media_cache_dir(pin: &Pin, target_dir: &Path) -> PathBuf {
    target_dir.join("engines").join(&pin.name)
}

/// The now playing reader of macOS (06-CONTEXT D-43): the archive of its source is verified on every machine and
/// compiled on a Mac only, where the result is placed as `media-remote/` beside the development programs
/// (`media_adapter`). `tool` runs the build's programs.
fn fetch_media_adapter(
    pin: &Pin,
    from: Option<&Path>,
    target_dir: &Path,
    host: Host,
    tool: &dyn media_adapter::BuildTool,
) -> Result<(), String> {
    println!("{}: {}", pin.arch, pin.describe());
    let cache = media_cache_dir(pin, target_dir);
    fs::create_dir_all(&cache).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
    let archive = archive_path(pin, target_dir);
    let obtain = || {
        obtain_archive(pin, from, &archive).map_err(|e| {
            format!(
                "{e}\nGitHub makes this archive from commit {} on request. If it came through and only its size or \
                 hash differs, GitHub may pack it anew now: compare what it holds with the commit by hand, and move the \
                 pin in xtask/engines.toml only after that.",
                text(&pin.upstream_commit)
            )
        })
    };
    if host.os != Some(pin.os()) {
        obtain()?;
        println!("{}: the archive is checked, it is built on macOS only", pin.name);
        return Ok(());
    }
    let pinned = media_adapter::Pinned {
        commit: text(&pin.upstream_commit),
        tag: text(&pin.upstream_tag),
        sha256: &pin.sha256,
    };
    let folders = destinations(target_dir, pin.os(), &pin.arch, host);
    media_adapter::provide(&pinned, &archive, &cache, &folders, obtain, tool)
}

/// Where the archive of a pin is cached: libmpv next to its extracted files, CEF in `target/engines/cef/downloads`
/// (outside every version folder, so `cef-dll-sys` never sees it), libVLC in its own `target/engines/vlc/<arch>`,
/// the macOS libmpv in `target/engines/mpv-macos/<arch>`.
fn archive_path(pin: &Pin, target_dir: &Path) -> PathBuf {
    if pin.is_source() {
        // The address ends in the commit alone.
        media_cache_dir(pin, target_dir).join(format!("{}.tar.gz", pin.asset()))
    } else if pin.is_dylibs() {
        dylibs_cache_dir(pin, target_dir).join(pin.asset())
    } else if pin.is_cef() {
        target_dir
            .join("engines")
            .join("cef")
            .join("downloads")
            .join(pin.cef_archive_name())
    } else if pin.is_libvlc() {
        vlc_cache_dir(pin, target_dir).join(pin.asset())
    } else {
        target_dir.join("engines").join(&pin.arch).join(pin.asset())
    }
}

/// `--print-sha256`: the pinning step. Takes the archive from `--from`, a cached download of the right size, or the
/// pinned URL, and prints its SHA256 for `engines.toml`. The manifest is never edited by code.
fn print_sha256(pin: &Pin, from: Option<&Path>, target_dir: &Path) -> Result<(), String> {
    let cached = archive_path(pin, target_dir);
    let source = match from {
        Some(path) => path.to_path_buf(),
        None => {
            if let Some(parent) = cached.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
            if fs::metadata(&cached).map_or(true, |meta| meta.len() != pin.size) {
                download(&pin.url, pin.size, &cached)?;
            }
            cached
        }
    };
    let actual = fs::metadata(&source)
        .map_err(|e| format!("cannot read {}: {e}", source.display()))?
        .len();
    if actual != pin.size {
        return Err(format!(
            "{} is {actual} bytes, the pin says {}",
            source.display(),
            pin.size
        ));
    }
    println!("{} {}: size ok ({actual} bytes)", pin.name, pin.arch);
    println!("{}  sha256 {}", source.display(), file_sha256(&source)?);
    Ok(())
}

fn fetch_libmpv(pin: &Pin, from: Option<&Path>, target_dir: &Path, host: Host) -> Result<(), String> {
    println!("{}: {}", pin.arch, pin.describe());
    let cache = target_dir.join("engines").join(&pin.arch);
    fs::create_dir_all(&cache).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
    let dll = cache.join(pin.file());
    let header = cache.join(pin.header());
    let marker = cache.join(MARKER);

    let current = fs::read_to_string(&marker).is_ok_and(|text| text.trim() == pin.sha256);
    // A cache from before the render headers were extracted is extracted again.
    let render_headers = pin.render_headers().iter().all(|name| cache.join(name).is_file());
    if current && dll.is_file() && header.is_file() && render_headers {
        println!("{}: up to date ({})", pin.arch, pin.sha256);
    } else {
        // A failed run must not leave a marker that vouches for half-extracted files.
        let _ = fs::remove_file(&marker);
        let archive = archive_path(pin, target_dir);
        obtain_archive(pin, from, &archive)?;
        extract_pinned(&archive, pin, &cache)?;
        fs::write(&marker, &pin.sha256).map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
    }

    for folder in destinations(target_dir, pin.os(), &pin.arch, host) {
        fs::create_dir_all(&folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
        let placed = folder.join(pin.file());
        fs::copy(&dll, &placed).map_err(|e| {
            format!(
                "cannot place {} (is a Sucrose process still running?): {e}",
                placed.display()
            )
        })?;
        println!("{}: placed {}", pin.arch, placed.display());
    }
    Ok(())
}

/// Fetches, verifies and extracts the pinned macOS dylibs, then places them all in an `mpv` folder next to every
/// development executable folder of this machine, where the macOS loader looks (06-CONTEXT D-48).
fn fetch_libmpv_dylibs(pin: &Pin, from: Option<&Path>, target_dir: &Path, host: Host) -> Result<(), String> {
    println!("{}: {}", pin.arch, pin.describe());
    let cache = dylibs_cache_dir(pin, target_dir);
    fs::create_dir_all(&cache).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
    let dist = cache.join("dist");
    let marker = cache.join(MARKER);

    let current = fs::read_to_string(&marker).is_ok_and(|text| text.trim() == pin.sha256);
    if current && dist.join(pin.file()).is_file() {
        println!("{}: up to date ({})", pin.arch, pin.sha256);
    } else {
        // A failed run must not leave a marker that vouches for another set.
        let _ = fs::remove_file(&marker);
        let archive = archive_path(pin, target_dir);
        obtain_archive(pin, from, &archive)?;
        extract_dylibs(&archive, pin, &dist)?;
        fs::write(&marker, &pin.sha256).map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
    }

    for folder in destinations(target_dir, pin.os(), &pin.arch, host) {
        place_dylibs(&dist, &folder, pin)?;
    }
    Ok(())
}

/// Extracts the verified dylibs archive into `dist`. Entries go to a staging folder `dist.new` that replaces `dist` only
/// when every name is allowed and every dylib matches its line of `MANIFEST.sha256`; otherwise nothing is kept and
/// `dist` stays as it was (T-06-04, T-06-07).
fn extract_dylibs(archive: &Path, pin: &Pin, dist: &Path) -> Result<(), String> {
    let staging = dist.with_file_name("dist.new");
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("cannot clear {}: {e}", staging.display()))?;
    }
    fs::create_dir_all(&staging).map_err(|e| format!("cannot create {}: {e}", staging.display()))?;

    let checked = extract_dylib_entries(archive, &staging).and_then(|dylibs| {
        check_dylib_manifest(pin, &staging, &dylibs).map_err(|message| format!("{}: {message}", archive.display()))
    });
    let count = match checked {
        Ok(count) => count,
        Err(message) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(message);
        }
    };
    if dist.exists() {
        fs::remove_dir_all(dist).map_err(|e| format!("cannot replace {}: {e}", dist.display()))?;
    }
    fs::rename(&staging, dist).map_err(|e| format!("cannot move {} into place: {e}", staging.display()))?;
    println!(
        "{}: {count} dylibs match {DYLIB_MANIFEST}, extracted into {}",
        pin.arch,
        dist.display()
    );
    Ok(())
}

/// Why an entry of a dylibs archive is refused, or `None` for one that may be written: a plain file that is a dylib, the
/// manifest or one of the two texts. Folders, anti-items, links and every name with a folder in it are refused.
fn dylib_entry_refusal(entry: &sevenz_rust2::ArchiveEntry) -> Option<&'static str> {
    /// The Windows attribute of a reparse point (a link).
    const REPARSE_POINT: u32 = 0x400;
    /// The attribute bit that says the upper 16 bits are a Unix `st_mode`, and the file type bits of that mode.
    const UNIX_MODE: u32 = 0x8000;
    const UNIX_TYPE: u32 = 0o170_000;
    const UNIX_REGULAR: u32 = 0o100_000;

    let name = entry.name();
    if !(is_plain_dylib_name(name) || name == DYLIB_MANIFEST || DYLIB_TEXTS.contains(&name)) {
        return Some("is not a dylib, the manifest or a license text with a plain name");
    }
    if entry.is_directory() || entry.is_anti_item || !entry.has_stream() {
        return Some("is not a file with content");
    }
    if entry.has_windows_attributes {
        let attributes = entry.windows_attributes;
        let kind = (attributes >> 16) & UNIX_TYPE;
        if attributes & REPARSE_POINT != 0 || (attributes & UNIX_MODE != 0 && kind != 0 && kind != UNIX_REGULAR) {
            return Some("is a link or a special file");
        }
    }
    None
}

/// Writes every entry of a dylibs archive into `staging` and returns the names of the dylibs.
fn extract_dylib_entries(archive: &Path, staging: &Path) -> Result<BTreeSet<String>, String> {
    let source = File::open(archive).map_err(|e| format!("cannot open {}: {e}", archive.display()))?;
    let mut reader = sevenz_rust2::ArchiveReader::new(source, sevenz_rust2::Password::empty())
        .map_err(|e| format!("cannot read {}: {e}", archive.display()))?;
    // Lower case: the file systems of Windows and macOS take two names that differ in case for one file.
    let mut written: HashSet<String> = HashSet::new();
    let mut dylibs = BTreeSet::new();
    let mut problem: Option<String> = None;

    let walked = reader.for_each_entries(|entry, data| {
        // Returning `false` skips only the rest of a block, so the later blocks come here again.
        if problem.is_some() {
            return Ok(false);
        }
        let name = entry.name();
        if let Some(why) = dylib_entry_refusal(entry) {
            problem = Some(format!("{}: entry '{name}' {why}", archive.display()));
            return Ok(false);
        }
        if !written.insert(name.to_ascii_lowercase()) {
            problem = Some(format!("{} holds two entries named {name}", archive.display()));
            return Ok(false);
        }
        let path = staging.join(name);
        let stored = (|| -> io::Result<()> {
            let mut file = File::create(&path)?;
            io::copy(data, &mut file)?;
            file.flush()
        })();
        match stored {
            Ok(()) => {
                if is_plain_dylib_name(name) {
                    dylibs.insert(name.to_owned());
                }
                Ok(true)
            }
            Err(e) => {
                problem = Some(format!("cannot write {}: {e}", path.display()));
                Ok(false)
            }
        }
    });
    walked.map_err(|e| format!("cannot extract {}: {e}", archive.display()))?;
    match problem {
        Some(message) => Err(message),
        None => Ok(dylibs),
    }
}

/// Reads a `MANIFEST.sha256`: one `<sha256>  <name>.dylib` line per dylib, each name once. Returns name to hash.
pub(crate) fn parse_dylib_manifest(manifest: &str) -> Result<BTreeMap<String, String>, String> {
    let mut hashes = BTreeMap::new();
    for (index, line) in manifest.lines().enumerate() {
        let parsed = line
            .split_once("  ")
            .filter(|(hash, name)| is_lower_hex(hash, 64) && is_plain_dylib_name(name));
        let Some((hash, name)) = parsed else {
            return Err(format!(
                "{DYLIB_MANIFEST} line {} is not '<sha256>  <name>.dylib'",
                index + 1
            ));
        };
        if hashes.insert(name.to_owned(), hash.to_owned()).is_some() {
            return Err(format!("{DYLIB_MANIFEST} lists {name} twice"));
        }
    }
    Ok(hashes)
}

/// Checks the extracted `dylibs` in `folder` against its `MANIFEST.sha256`: as many as the pin says, the pin's `file`
/// among them, the same names on both sides and every SHA256 equal. Returns how many there are.
fn check_dylib_manifest(pin: &Pin, folder: &Path, dylibs: &BTreeSet<String>) -> Result<usize, String> {
    let manifest =
        fs::read_to_string(folder.join(DYLIB_MANIFEST)).map_err(|e| format!("cannot read {DYLIB_MANIFEST}: {e}"))?;
    let hashes = parse_dylib_manifest(&manifest)?;
    let files = pin.files.unwrap_or_default();
    if u32::try_from(hashes.len()).ok() != Some(files) {
        return Err(format!(
            "{DYLIB_MANIFEST} lists {} dylibs, the pin says {files}",
            hashes.len()
        ));
    }
    if !hashes.contains_key(pin.file()) {
        return Err(format!("{DYLIB_MANIFEST} does not list {}", pin.file()));
    }
    if let Some(name) = hashes.keys().find(|name| !dylibs.contains(*name)) {
        return Err(format!("{name} is listed in {DYLIB_MANIFEST} but not in the archive"));
    }
    if let Some(name) = dylibs.iter().find(|name| !hashes.contains_key(*name)) {
        return Err(format!("{name} is in the archive but not listed in {DYLIB_MANIFEST}"));
    }
    for (name, expected) in &hashes {
        verify_sha256(&folder.join(name), expected)?;
    }
    Ok(hashes.len())
}

/// The dylibs directly in `folder`, by name.
fn dylib_names(folder: &Path) -> io::Result<BTreeSet<std::ffi::OsString>> {
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        if Path::new(&name)
            .extension()
            .is_some_and(|extension| extension == "dylib")
        {
            names.insert(name);
        }
    }
    Ok(names)
}

/// Copies every dylib of `dist` into `<folder>/mpv`, replacing what was there. The folder is built beside the old one and
/// swapped in only when complete; a folder that already holds these files is left alone.
fn place_dylibs(dist: &Path, folder: &Path, pin: &Pin) -> Result<(), String> {
    let target = folder.join("mpv");
    let names = dylib_names(dist).map_err(|e| format!("cannot read {}: {e}", dist.display()))?;
    let current = dylib_names(&target).is_ok_and(|placed| placed == names)
        && names
            .iter()
            .all(|name| fs::metadata(dist.join(name)).is_ok_and(|meta| same_file(&meta, &target.join(name))));
    if current {
        println!("{}: {} is up to date", pin.arch, target.display());
        return Ok(());
    }
    fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let staging = folder.join("mpv.new");
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("cannot clear {}: {e}", staging.display()))?;
    }
    let built = fs::create_dir_all(&staging)
        .map_err(|e| format!("cannot create {}: {e}", staging.display()))
        .and_then(|()| {
            names.iter().try_for_each(|name| {
                let source = dist.join(name);
                let meta = fs::metadata(&source).map_err(|e| format!("cannot read {}: {e}", source.display()))?;
                copy_with_time(&source, &staging.join(name), &meta)
            })
        });
    let swapped = built.and_then(|()| {
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|e| {
                format!(
                    "cannot replace {} (is a Sucrose process still running?): {e}",
                    target.display()
                )
            })?;
        }
        fs::rename(&staging, &target).map_err(|e| format!("cannot move {} into place: {e}", staging.display()))
    });
    if let Err(message) = swapped {
        let _ = fs::remove_dir_all(&staging);
        return Err(message);
    }
    println!("{}: placed {} dylibs in {}", pin.arch, names.len(), target.display());
    Ok(())
}

/// Where the files of a libVLC pin live: the archive, the extracted `dist` and the `.verified` marker. The two systems
/// have folders of their own, because both name their architectures alike.
fn vlc_cache_dir(pin: &Pin, target_dir: &Path) -> PathBuf {
    let folder = if pin.os() == "macos" { "vlc-macos" } else { "vlc" };
    target_dir.join("engines").join(folder).join(&pin.arch)
}

/// Whether `folder` holds a usable libVLC: both libraries and a `plugins` folder with something in it.
fn vlc_folder_complete(folder: &Path, libraries: &[&str]) -> bool {
    libraries.iter().all(|name| folder.join(name).is_file())
        && fs::read_dir(folder.join("plugins")).is_ok_and(|mut entries| entries.next().is_some())
}

/// Fetches, verifies and extracts the pinned libVLC, then places `vlc/` (the two DLLs and `plugins/`) next to every
/// development executable folder (D-028). The service finds it by those files and never loads it.
fn fetch_libvlc(pin: &Pin, from: Option<&Path>, target_dir: &Path, host: Host) -> Result<(), String> {
    if pin.os() == "macos" {
        return fetch_libvlc_dmg(pin, from, target_dir, host, &engines_mac::Hdiutil);
    }
    println!("{}: {}", pin.arch, pin.describe());
    let cache = vlc_cache_dir(pin, target_dir);
    fs::create_dir_all(&cache).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
    let dist = cache.join("dist");
    let marker = cache.join(MARKER);

    let current = fs::read_to_string(&marker).is_ok_and(|text| text.trim() == pin.sha256);
    if current && vlc_folder_complete(&dist, pin.vlc_libraries()) {
        println!("{}: up to date ({})", pin.arch, pin.sha256);
    } else {
        // A failed run must not leave a marker that vouches for a half-extracted dist.
        let _ = fs::remove_file(&marker);
        let archive = archive_path(pin, target_dir);
        obtain_archive(pin, from, &archive)?;
        extract_vlc(&archive, pin, &dist)?;
        fs::write(&marker, &pin.sha256).map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
    }

    // A libVLC of another version may lack the libvlccore functions the player calls (D-047): refuse it before anything is
    // placed, and check every placed copy too.
    check_vlc_core_exports(&dist.join("libvlccore.dll"), pin)?;
    for folder in destinations(target_dir, pin.os(), &pin.arch, host) {
        place_vlc(&dist, &folder, pin)?;
        check_vlc_core_exports(&folder.join("vlc").join("libvlccore.dll"), pin)?;
    }
    Ok(())
}

/// The macOS libVLC (06-CONTEXT D-54): the archive is verified on every machine and opened on a macOS host only, where
/// its dist is placed as `vlc/` next to the development executables. `tool` runs the image commands.
fn fetch_libvlc_dmg(
    pin: &Pin,
    from: Option<&Path>,
    target_dir: &Path,
    host: Host,
    tool: &dyn engines_mac::ImageTool,
) -> Result<(), String> {
    println!("{}: {}", pin.arch, pin.describe());
    let cache = vlc_cache_dir(pin, target_dir);
    fs::create_dir_all(&cache).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
    let dist = cache.join("dist");
    let marker = cache.join(MARKER);
    let archive = archive_path(pin, target_dir);

    if host.os != Some(pin.os()) {
        obtain_archive(pin, from, &archive)?;
        println!(
            "{}: {} is verified; a dmg is opened on macOS only, so nothing is taken out of it here",
            pin.arch,
            archive.display()
        );
        return Ok(());
    }

    let current = fs::read_to_string(&marker).is_ok_and(|text| text.trim() == pin.sha256);
    if current && vlc_folder_complete(&dist, pin.vlc_libraries()) {
        println!("{}: up to date ({})", pin.arch, pin.sha256);
    } else {
        // A failed run must not leave a marker that vouches for another dist.
        let _ = fs::remove_file(&marker);
        obtain_archive(pin, from, &archive)?;
        let plugins = engines_mac::open_dmg(&archive, tool, |mount| engines_mac::extract_libvlc(mount, &cache))?;
        println!(
            "{}: took libvlc, libvlccore and {plugins} plugins out of the image",
            pin.arch
        );
        fs::write(&marker, &pin.sha256).map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
    }

    // As on Windows: a core without the functions the player calls is refused before anything is placed.
    check_macos_core_exports(&dist.join("libvlccore.dylib"), pin)?;
    for folder in destinations(target_dir, pin.os(), &pin.arch, host) {
        place_vlc(&dist, &folder, pin)?;
        check_macos_core_exports(&folder.join("vlc").join("libvlccore.dylib"), pin)?;
    }
    Ok(())
}

/// Checks that the libVLC core library `core` of `pin` exports every libvlccore function the player calls to change Loop
/// Mode on the input that plays (D-047, `sucrose_engine_vlc::vlccore::SYMBOLS`). They are not libVLC's public API, so a
/// new pin may lack them; the player would then rebuild the media at every Loop Mode change, which shows black. The file
/// is read, never loaded.
fn check_vlc_core_exports(core: &Path, pin: &Pin) -> Result<(), String> {
    let image = fs::read(core).map_err(|e| format!("cannot read {}: {e}", core.display()))?;
    let exports = pe_export_names(&image).map_err(|e| format!("{}: {e}", core.display()))?;
    let missing = missing_exports(&exports, &VLC_CORE_SYMBOLS);
    if missing.is_empty() {
        println!(
            "{}: {} exports the {} libvlccore functions the player calls",
            pin.arch,
            core.display(),
            VLC_CORE_SYMBOLS.len()
        );
        return Ok(());
    }
    Err(missing_functions(core, pin, &missing))
}

/// The same check for a macOS libVLC core: every architecture the pin ships must export the functions, read from the
/// symbol table of its slice.
fn check_macos_core_exports(core: &Path, pin: &Pin) -> Result<(), String> {
    let image = fs::read(core).map_err(|e| format!("cannot read {}: {e}", core.display()))?;
    let slices: &[(Arch, &str)] = match pin.arch.as_str() {
        "aarch64" => &[(Arch::Arm64, "arm64")],
        "x86_64" => &[(Arch::X64, "x86_64")],
        _ => &[(Arch::X64, "x86_64"), (Arch::Arm64, "arm64")],
    };
    for &(arch, slice) in slices {
        let exports: Vec<String> = mach_o::exported_symbols(&image, arch)
            .map_err(|e| format!("{} ({slice}): {e}", core.display()))?
            .into_iter()
            .collect();
        let missing = missing_exports(&exports, &VLC_CORE_SYMBOLS);
        if !missing.is_empty() {
            return Err(format!(
                "{} (in its {slice} code)",
                missing_functions(core, pin, &missing)
            ));
        }
        println!(
            "{}: the {slice} code of {} exports the {} libvlccore functions the player calls",
            pin.arch,
            core.display(),
            VLC_CORE_SYMBOLS.len()
        );
    }
    Ok(())
}

/// The refusal of a libVLC core that lacks functions, naming them and the pin.
fn missing_functions(core: &Path, pin: &Pin, missing: &[&str]) -> String {
    format!(
        "the {} pin of {}: {} does not export {}, which the libVLC player calls to change Loop Mode on the playing \
         input (D-047, crates/sucrose-engine-vlc/src/vlccore.rs); check that version's libvlccore API before pinning it",
        pin.arch,
        pin.describe(),
        core.display(),
        missing.join(", ")
    )
}

/// The names of `required` that `exports` lacks, in the order of `required`.
fn missing_exports<'a>(exports: &[String], required: &[&'a str]) -> Vec<&'a str> {
    required
        .iter()
        .copied()
        .filter(|name| !exports.iter().any(|export| export == name))
        .collect()
}

/// The names a PE image (a Windows DLL of any of the pinned architectures) exports, read from its export directory.
fn pe_export_names(image: &[u8]) -> Result<Vec<String>, String> {
    let bad = |what: &str| format!("not a PE image whose export table can be read ({what})");
    let u16_at = |at: usize| {
        let bytes = image.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    };
    let u32_at = |at: usize| {
        let bytes = image.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let index = |value: u32| usize::try_from(value).ok();
    if image.get(..2) != Some(b"MZ".as_slice()) {
        return Err(bad("no MZ header"));
    }
    let pe = u32_at(0x3c).and_then(index).ok_or_else(|| bad("a cut DOS header"))?;
    if image.get(pe..pe.saturating_add(4)) != Some(b"PE\0\0".as_slice()) {
        return Err(bad("no PE signature"));
    }
    let coff = pe + 4;
    let sections = u16_at(coff + 2).ok_or_else(|| bad("a cut COFF header"))?;
    let optional_size = u16_at(coff + 16).ok_or_else(|| bad("a cut COFF header"))?;
    let optional = coff + 20;
    // PE32 (i686) and PE32+ (x86_64, aarch64) place the data directories at different offsets.
    let (count_at, directories) = match u16_at(optional) {
        Some(0x10b) => (optional + 92, optional + 96),
        Some(0x20b) => (optional + 108, optional + 112),
        _ => return Err(bad("an unknown optional header")),
    };
    let directory_count = u32_at(count_at).ok_or_else(|| bad("a cut optional header"))?;
    let export_rva = u32_at(directories).ok_or_else(|| bad("a cut optional header"))?;
    if directory_count == 0 || export_rva == 0 {
        return Ok(Vec::new());
    }
    let table = optional + usize::from(optional_size);
    // The file offset of an address of the loaded image, through the section that maps it.
    let offset_of = |rva: u32| {
        (0..usize::from(sections)).find_map(|section| {
            let header = table.checked_add(section.checked_mul(40)?)?;
            let virtual_size = u32_at(header + 8)?;
            let address = u32_at(header + 12)?;
            let raw_size = u32_at(header + 16)?;
            let raw = u32_at(header + 20)?;
            let into = rva.checked_sub(address)?;
            (into < virtual_size.max(raw_size)).then(|| index(raw.checked_add(into)?))?
        })
    };
    let export = offset_of(export_rva).ok_or_else(|| bad("an export directory outside every section"))?;
    let count = u32_at(export + 24).ok_or_else(|| bad("a cut export directory"))?;
    let names = u32_at(export + 32)
        .and_then(offset_of)
        .ok_or_else(|| bad("a name table outside every section"))?;
    (0..index(count).ok_or_else(|| bad("too many names"))?)
        .map(|at| {
            let start = u32_at(names.checked_add(at.checked_mul(4)?)?).and_then(offset_of)?;
            let rest = image.get(start..)?;
            let name = &rest[..rest.iter().position(|byte| *byte == 0)?];
            String::from_utf8(name.to_vec()).ok()
        })
        .collect::<Option<Vec<String>>>()
        .ok_or_else(|| bad("an export name outside the image"))
}

/// Copies the DLLs and `plugins/` of `dist` into `<folder>/vlc`, replacing what was there. The folder is built beside
/// the old one and swapped in only when complete; a folder that already holds this pin is left alone, so a running
/// Sucrose does not block a second fetch.
fn place_vlc(dist: &Path, folder: &Path, pin: &Pin) -> Result<(), String> {
    let target = folder.join("vlc");
    let stamp = target.join(MARKER);
    if fs::read_to_string(&stamp).is_ok_and(|text| text.trim() == pin.sha256)
        && vlc_folder_complete(&target, pin.vlc_libraries())
    {
        println!("{}: {} is up to date", pin.arch, target.display());
        return Ok(());
    }
    fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let staging = folder.join("vlc.new");
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("cannot clear {}: {e}", staging.display()))?;
    }
    let built = (|| -> io::Result<()> {
        fs::create_dir_all(&staging)?;
        for name in pin.vlc_libraries() {
            fs::copy(dist.join(name), staging.join(name))?;
        }
        copy_tree(&dist.join("plugins"), &staging.join("plugins"))?;
        fs::write(staging.join(MARKER), &pin.sha256)
    })();
    if let Err(e) = built {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("cannot build {}: {e}", staging.display()));
    }
    if target.exists() {
        fs::remove_dir_all(&target).map_err(|e| {
            let _ = fs::remove_dir_all(&staging);
            format!(
                "cannot replace {} (is a Sucrose process still running?): {e}",
                target.display()
            )
        })?;
    }
    fs::rename(&staging, &target).map_err(|e| format!("cannot move {} into place: {e}", staging.display()))?;
    println!("{}: placed {}", pin.arch, target.display());
    Ok(())
}

/// Copies a folder tree: files and folders only.
pub(crate) fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let destination = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), &destination)?;
        }
    }
    Ok(())
}

/// Where an entry of the libVLC archive goes inside the dist, as plain name parts, or `None` for an entry that is
/// dropped (`vlc.exe`, documentation, translations, `lua/`...). The name must live in the archive's single top folder
/// `top`; an absolute, `..`, `:` or backslash name is an error (T-04-155). The kept entries are the two DLLs,
/// everything under `plugins/`, the headers under `sdk/include/vlc/` and `COPYING.txt`.
fn vlc_destination(name: &str, top: &str) -> Result<Option<Vec<String>>, String> {
    // A backslash is a separator to Windows and a plain character elsewhere: refuse it on every host, so an archive means
    // the same thing everywhere.
    if name.contains('\\') {
        return Err(format!("entry '{name}' has an unsafe name"));
    }
    let parts = safe_parts(Path::new(name))?;
    let Some((first, rest)) = parts.split_first() else {
        return Ok(None);
    };
    if first != top {
        return Err(format!("entry '{name}' is outside the archive's top folder '{top}'"));
    }
    let kept = match rest {
        [file] => matches!(file.as_str(), "libvlc.dll" | "libvlccore.dll" | "COPYING.txt"),
        [folder, _, ..] if folder == "plugins" => true,
        [sdk, include, vlc, .., header] if sdk == "sdk" && include == "include" && vlc == "vlc" => Path::new(header)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("h")),
        _ => false,
    };
    Ok(kept.then(|| rest.to_vec()))
}

/// Extracts the verified libVLC archive into `dist`. Entries go to a staging folder that is renamed to `dist` only
/// when the whole archive is acceptable and holds a usable libVLC; an unsafe name, an entry outside the top folder or
/// two entries on one place refuses the archive and leaves nothing behind (T-04-155).
fn extract_vlc(archive: &Path, pin: &Pin, dist: &Path) -> Result<(), String> {
    let staging = dist.with_file_name("dist.extracting");
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("cannot clear {}: {e}", staging.display()))?;
    }
    fs::create_dir_all(&staging).map_err(|e| format!("cannot create {}: {e}", staging.display()))?;

    let checked = extract_vlc_entries(archive, &pin.vlc_top_folder(), &staging).and_then(|count| {
        if vlc_folder_complete(&staging, &VLC_REQUIRED_FILES) {
            Ok(count)
        } else {
            Err(format!(
                "{} has no complete libVLC (libvlc.dll, libvlccore.dll and plugins/)",
                archive.display()
            ))
        }
    });
    let count = match checked {
        Ok(count) => count,
        Err(message) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(message);
        }
    };
    if dist.exists() {
        fs::remove_dir_all(dist).map_err(|e| format!("cannot replace {}: {e}", dist.display()))?;
    }
    fs::rename(&staging, dist).map_err(|e| format!("cannot move {} into place: {e}", staging.display()))?;
    println!("{}: extracted {count} libVLC files into {}", pin.arch, dist.display());
    Ok(())
}

/// Writes the kept entries of the archive under `staging` and returns how many files that was.
fn extract_vlc_entries(archive: &Path, top: &str, staging: &Path) -> Result<usize, String> {
    let source = File::open(archive).map_err(|e| format!("cannot open {}: {e}", archive.display()))?;
    let mut reader = sevenz_rust2::ArchiveReader::new(source, sevenz_rust2::Password::empty())
        .map_err(|e| format!("cannot read {}: {e}", archive.display()))?;
    let mut written: HashSet<PathBuf> = HashSet::new();
    let mut problem: Option<String> = None;

    let walked = reader.for_each_entries(|entry, data| {
        // Every name is judged, directories and dropped entries included: a refused name refuses the archive.
        let destination = match vlc_destination(entry.name(), top) {
            Ok(destination) => destination,
            Err(message) => {
                problem = Some(format!("{}: {message}", archive.display()));
                return Ok(false);
            }
        };
        let Some(parts) = destination else {
            return Ok(true);
        };
        if entry.is_directory() || !entry.has_stream() {
            return Ok(true);
        }
        let path = parts.iter().fold(staging.to_path_buf(), |path, part| path.join(part));
        if !written.insert(path.clone()) {
            problem = Some(format!(
                "{} holds two entries that land on {}",
                archive.display(),
                path.display()
            ));
            return Ok(false);
        }
        let stored = (|| -> io::Result<()> {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut file = File::create(&path)?;
            io::copy(data, &mut file)?;
            file.flush()
        })();
        match stored {
            Ok(()) => Ok(true),
            Err(e) => {
                problem = Some(format!("cannot write {}: {e}", path.display()));
                Ok(false)
            }
        }
    });
    walked.map_err(|e| format!("cannot extract {}: {e}", archive.display()))?;
    match problem {
        Some(message) => Err(message),
        None => Ok(written.len()),
    }
}

/// The folder `cef-dll-sys` reads for a pin: `<CEF_PATH>/<cef_version>/<os_arch>`.
fn cef_dist_dir(pin: &Pin, target_dir: &Path) -> PathBuf {
    target_dir
        .join("engines")
        .join("cef")
        .join(pin.cef_version_folder())
        .join(pin.cef_os_arch())
}

/// Whether the pinned CEF dist of this host is in `target/engines/cef`. A host that does not build CEF counts as
/// fetched. `cargo xtask ci` asks it first, so the local gate never lets `cef-dll-sys` download CEF.
pub fn cef_fetched(target_dir: &Path) -> bool {
    cef_fetched_on(target_dir, host_os(), host_arch())
}

/// [`cef_fetched`] for the machine given: a Windows or a macOS host needs its own dist, any other none.
fn cef_fetched_on(target_dir: &Path, os: Option<&str>, arch: Option<&str>) -> bool {
    let Some(arch) = arch else {
        return true;
    };
    match os {
        Some("windows") => dist_fetched(target_dir, arch),
        Some("macos") => parse_manifest(MANIFEST).is_ok_and(|pins| {
            pins.iter()
                .filter(|pin| pin.is_cef() && pin.os() == "macos" && pin.arch == arch)
                .all(|pin| cef_dist_dir(pin, target_dir).join("archive.json").is_file())
        }),
        _ => true,
    }
}

pub(crate) fn dist_fetched(target_dir: &Path, arch: &str) -> bool {
    // The architectures the cef dependency is enabled for (crates/sucrose-engine-cef/Cargo.toml).
    if !matches!(arch, "i686" | "x86_64" | "aarch64") {
        return true;
    }
    parse_manifest(MANIFEST).is_ok_and(|pins| {
        pins.iter()
            .filter(|pin| pin.is_cef() && pin.os() == "windows" && pin.arch == arch)
            .all(|pin| cef_dist_dir(pin, target_dir).join("archive.json").is_file())
    })
}

/// The extracted macOS CEF dist of `arch` (a manifest name: `x86_64` or `aarch64`) below `target_dir`, which holds the
/// license texts Sucrose.app ships; nothing is read from disk.
///
/// # Errors
/// An architecture the manifest pins no macOS CEF for.
pub(crate) fn macos_cef_dist(arch: &str, target_dir: &Path) -> Result<PathBuf, String> {
    parse_manifest(MANIFEST)?
        .iter()
        .find(|pin| pin.is_cef() && pin.os() == "macos" && pin.arch == arch)
        .map(|pin| cef_dist_dir(pin, target_dir))
        .ok_or_else(|| format!("no macOS CEF is pinned for {arch}"))
}

/// Where `fetch-engines` keeps the files of one architecture, for the package (05-92): the libmpv DLL, the extracted CEF dist and
/// the extracted libVLC dist (`libvlc.dll`, `libvlccore.dll`, `plugins/` and the `COPYING.txt` of its archive).
pub(crate) struct EngineFolders {
    pub libmpv_dll: PathBuf,
    pub cef_dist: PathBuf,
    pub vlc_dist: PathBuf,
}

/// The Windows engine folders of `arch` (a manifest name: `x86_64`, `i686` or `aarch64`) below `target_dir`; nothing is
/// read from disk.
///
/// # Errors
/// An architecture the manifest pins no CEF for.
pub(crate) fn engine_folders(arch: &str, target_dir: &Path) -> Result<EngineFolders, String> {
    let mut pins = parse_manifest(MANIFEST)?;
    pins.retain(|pin| pin.os() == "windows");
    let cef = pins
        .iter()
        .find(|pin| pin.is_cef() && pin.arch == arch)
        .ok_or_else(|| format!("no CEF is pinned for {arch}"))?;
    let libmpv = pins
        .iter()
        .find(|pin| pin.name == "libmpv" && pin.arch == arch)
        .ok_or_else(|| format!("no libmpv is pinned for {arch}"))?;
    let vlc = pins
        .iter()
        .find(|pin| pin.is_libvlc() && pin.arch == arch)
        .ok_or_else(|| format!("no libVLC is pinned for {arch}"))?;
    Ok(EngineFolders {
        libmpv_dll: target_dir.join("engines").join(&libmpv.arch).join(libmpv.file()),
        cef_dist: cef_dist_dir(cef, target_dir),
        vlc_dist: vlc_cache_dir(vlc, target_dir).join("dist"),
    })
}

/// Fetches, verifies and extracts the pinned CEF dist, then places it next to the development executables, also when the
/// dist was already up to date: the runtime files of Windows ([`place_cef`]), the side bundle of macOS
/// ([`engines_mac::place_side_bundle`]).
fn fetch_cef(pin: &Pin, from: Option<&Path>, target_dir: &Path, host: Host) -> Result<(), String> {
    println!("{}: {}", pin.arch, pin.describe());
    let dist = cef_dist_dir(pin, target_dir);
    let parent = dist
        .parent()
        .ok_or_else(|| format!("{} has no parent folder", dist.display()))?;
    let marker = parent.join(format!("{}.verified", pin.cef_os_arch()));

    // Changing this check or the marker's content needs a new cef-dist-vN key in .github/workflows/rust.yml: CI never
    // re-saves an exact cache hit, so it would re-extract the dist on every run (see the note above CEF_REQUIRED).
    let current = fs::read_to_string(&marker).is_ok_and(|text| text.trim() == pin.sha256);
    if current && dist.join("archive.json").is_file() && dist.join(pin.cef_required()[0]).is_file() {
        println!("{}: up to date ({})", pin.arch, pin.sha256);
    } else {
        // A failed run must not leave a marker that vouches for a half-extracted dist.
        let _ = fs::remove_file(&marker);
        let archive = archive_path(pin, target_dir);
        if let Some(folder) = archive.parent() {
            fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
        }
        obtain_archive(pin, from, &archive)?;
        install_cef(&archive, pin, &dist)?;
        fs::write(&marker, &pin.sha256).map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
        println!(
            "{}: CEF {} is in {}",
            pin.arch,
            pin.cef_version_folder(),
            dist.display()
        );
    }

    let folders = destinations(target_dir, pin.os(), &pin.arch, host);
    if host.os != Some(pin.os()) {
        println!("{}: CEF for {} is not placed on this machine", pin.arch, pin.os());
    } else if folders.is_empty() {
        // The first build of this architecture makes the folder, but nothing places the runtime files in it: the
        // cef-dll-sys build script looks for it three folders above its own, which is `build` in today's Cargo layout.
        println!(
            "{}: no build folder of this architecture yet, so the CEF runtime is not placed: run this command again after \
             the first build",
            pin.arch
        );
    }
    for folder in folders {
        if pin.os() == "macos" {
            let placed = engines_mac::place_side_bundle(&dist, &folder, &pin.sha256)?;
            println!("{}: {}", pin.arch, placed.describe());
            continue;
        }
        let placed = place_cef(&dist, &folder)?;
        println!(
            "{}: CEF runtime in {} ({} copied, {} already there)",
            pin.arch,
            folder.display(),
            placed.copied,
            placed.kept
        );
    }
    Ok(())
}

/// What [`place_cef`] did with the runtime files of the dist.
#[derive(Debug, Default, PartialEq, Eq)]
struct Placed {
    /// Files copied because they were missing or differed.
    copied: usize,
    /// Files left alone because the same file was already there.
    kept: usize,
}

/// Copies the CEF runtime of `dist` into `folder`: every file at the top of the dist and every file of `locales/`,
/// the set the `cef-dll-sys` build script means to copy next to the executables. In today's Cargo layout
/// (`build/<package>/<hash>/out`) that script copies them into the profile's `build` folder instead, and it runs only when
/// `cef-dll-sys` is built, so `fetch-engines` places them itself. A file that is already there with the same length and modified time is left
/// alone, so a second run copies nothing and a running Sucrose that holds `libcef.dll` does not block it.
fn place_cef(dist: &Path, folder: &Path) -> Result<Placed, String> {
    let mut placed = Placed::default();
    for (from, to) in [
        (dist.to_path_buf(), folder.to_path_buf()),
        (dist.join("locales"), folder.join("locales")),
    ] {
        fs::create_dir_all(&to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
        let entries = fs::read_dir(&from).map_err(|e| format!("cannot read {}: {e}", from.display()))?;
        for entry in entries {
            let source = entry
                .map_err(|e| format!("cannot read {}: {e}", from.display()))?
                .path();
            let meta = fs::metadata(&source).map_err(|e| format!("cannot read {}: {e}", source.display()))?;
            if !meta.is_file() {
                continue;
            }
            let Some(name) = source.file_name() else {
                continue;
            };
            let target = to.join(name);
            if same_file(&meta, &target) {
                placed.kept += 1;
                continue;
            }
            copy_with_time(&source, &target, &meta)?;
            placed.copied += 1;
        }
    }
    Ok(placed)
}

/// Whether `target` is a file with the length and modified time of `source`: [`copy_with_time`] gives every placed
/// file the time of its source, so a match means it was placed from that source and not changed since.
pub(crate) fn same_file(source: &fs::Metadata, target: &Path) -> bool {
    let Ok(placed) = fs::metadata(target) else {
        return false;
    };
    placed.is_file()
        && placed.len() == source.len()
        && matches!((placed.modified(), source.modified()), (Ok(a), Ok(b)) if a == b)
}

/// Copies `source` to `target` and gives the copy the modified time of `source` (Windows' copy keeps it already;
/// other systems do not).
pub(crate) fn copy_with_time(source: &Path, target: &Path, meta: &fs::Metadata) -> Result<(), String> {
    fs::copy(source, target).map_err(|e| {
        format!(
            "cannot place {} (is a Sucrose process still running?): {e}",
            target.display()
        )
    })?;
    let modified = meta
        .modified()
        .map_err(|e| format!("cannot read the time of {}: {e}", source.display()))?;
    fs::OpenOptions::new()
        .write(true)
        .open(target)
        .and_then(|file| file.set_modified(modified))
        .map_err(|e| format!("cannot set the time of {}: {e}", target.display()))
}

/// Extracts the verified archive into `dist` and writes the `archive.json` `download-cef` expects there.
fn install_cef(archive: &Path, pin: &Pin, dist: &Path) -> Result<(), String> {
    extract_cef(archive, pin, dist)?;
    let name = pin.cef_archive_name();
    let json = serde_json::to_string_pretty(&ArchiveJson {
        file_type: "minimal",
        name: &name,
        sha1: text(&pin.upstream_sha1),
    })
    .map_err(|e| format!("cannot write archive.json: {e}"))?;
    let path = dist.join("archive.json");
    fs::write(&path, json).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Puts a verified archive at `archive`: reuses a verified one, copies `from`, or downloads it.
fn obtain_archive(pin: &Pin, from: Option<&Path>, archive: &Path) -> Result<(), String> {
    if let Some(source) = from {
        let same = matches!((source.canonicalize(), archive.canonicalize()), (Ok(a), Ok(b)) if a == b);
        if !same {
            fs::copy(source, archive).map_err(|e| format!("cannot copy {}: {e}", source.display()))?;
        }
    } else if archive.is_file() && verify_sha256(archive, &pin.sha256).is_ok() {
        println!("{}: reusing {}", pin.arch, archive.display());
        return Ok(());
    } else {
        download(&pin.url, pin.size, archive)?;
    }
    // The hash is checked before the archive is opened (T-02-01, T-04-01); a bad file is removed.
    verify_sha256(archive, &pin.sha256).inspect_err(|_| {
        let _ = fs::remove_file(archive);
    })?;
    println!("{}: sha256 ok", pin.arch);
    Ok(())
}

/// Downloads `url` through the shared client (validated TLS, https only, SEC-01, D-40); the cap is the pinned size and the
/// SHA256 check after it stays the authority (T-02-01).
pub(crate) fn download(url: &str, size: u64, dest: &Path) -> Result<(), String> {
    println!("downloading {url} ({} MiB)", size >> 20);
    let client = sucrose_http::Client::new(None);
    client
        .download_to(url, dest, size, &AtomicBool::new(false), &mut |_, _| {})
        .map_err(|e| format!("download of {url} failed: {e}"))?;
    let bytes = fs::metadata(dest)
        .map_err(|e| format!("cannot read {}: {e}", dest.display()))?
        .len();
    if bytes == size {
        Ok(())
    } else {
        let _ = fs::remove_file(dest);
        Err(format!("download of {url} ended after {bytes} of {size} bytes"))
    }
}

/// Extracts only the libmpv `file`, `header` and render API headers from the archive, to `<out>/<name>` for each.
/// Destinations never come from the archive (T-02-03).
fn extract_pinned(archive: &Path, pin: &Pin, out: &Path) -> Result<(), String> {
    let source = File::open(archive).map_err(|e| format!("cannot open {}: {e}", archive.display()))?;
    let mut reader = sevenz_rust2::ArchiveReader::new(source, sevenz_rust2::Password::empty())
        .map_err(|e| format!("cannot read {}: {e}", archive.display()))?;
    let [render, render_gl] = pin.render_headers();
    let wanted = [pin.file(), pin.header(), &render, &render_gl].map(|name| (name, out.join(name)));
    let mut written = [false; 4];
    let mut problem: Option<String> = None;

    let walked = reader.for_each_entries(|entry, data| {
        if entry.is_directory() || !entry.has_stream() {
            return Ok(true);
        }
        let name = entry.name().replace('\\', "/");
        let Some(index) = wanted
            .iter()
            .position(|(suffix, _)| name == *suffix || name.ends_with(&format!("/{suffix}")))
        else {
            return Ok(true);
        };
        if written[index] {
            problem = Some(format!(
                "{} holds more than one entry named {}",
                archive.display(),
                wanted[index].0
            ));
            return Ok(false);
        }
        let destination = &wanted[index].1;
        let temporary = destination.with_extension("tmp");
        let stored = (|| -> io::Result<()> {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut file = File::create(&temporary)?;
            io::copy(data, &mut file)?;
            file.flush()?;
            drop(file);
            fs::rename(&temporary, destination)
        })();
        match stored {
            Ok(()) => {
                written[index] = true;
                Ok(true)
            }
            Err(e) => {
                let _ = fs::remove_file(&temporary);
                problem = Some(format!("cannot write {}: {e}", destination.display()));
                Ok(false)
            }
        }
    });
    walked.map_err(|e| format!("cannot extract {}: {e}", archive.display()))?;
    if let Some(message) = problem {
        return Err(message);
    }
    for (index, (suffix, _)) in wanted.iter().enumerate() {
        if !written[index] {
            return Err(format!("{} has no entry named {suffix}", archive.display()));
        }
    }
    println!(
        "{}: extracted {}, {}, {render} and {render_gl}",
        pin.arch,
        pin.file(),
        pin.header()
    );
    Ok(())
}

/// A path from an archive as plain names: no root, drive, `..`, `:` or backslash in any part (T-04-02).
fn safe_parts(raw: &Path) -> Result<Vec<String>, String> {
    let mut parts = Vec::new();
    for component in raw.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => {
                let part = part
                    .to_str()
                    .ok_or_else(|| format!("entry '{}' is not valid text", raw.display()))?;
                if part.contains(':') || part.contains('\\') {
                    return Err(format!("entry '{}' has an unsafe name", raw.display()));
                }
                parts.push(part.to_owned());
            }
            _ => return Err(format!("entry '{}' is absolute or leaves the archive", raw.display())),
        }
    }
    Ok(parts)
}

/// Extracts the CEF tar.bz2 into the layout `cef-dll-sys` reads (what `download-cef` makes): `Release/` and
/// `Resources/` merged into the root, the CMake files, `include/` and `libcef_dll/` beside them. A macOS archive has no
/// `Resources/` at its top and only the framework folder in `Release/`, which so lands at the top with its tree. Entries are
/// written to a staging folder and the folder is renamed to `dist` only when the whole archive is acceptable; an
/// absolute or `..` name, a link, a device or an entry outside the archive's single top folder refuses the archive
/// and leaves nothing behind (T-04-02).
fn extract_cef(archive: &Path, pin: &Pin, dist: &Path) -> Result<(), String> {
    let top = pin.cef_top_folder();
    let file = File::open(archive).map_err(|e| format!("cannot open {}: {e}", archive.display()))?;
    let mut tar = tar::Archive::new(BzDecoder::new(BufReader::new(file)));

    let staging = dist.with_file_name(format!("extracting_{}", pin.cef_os_arch()));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("cannot clear {}: {e}", staging.display()))?;
    }
    fs::create_dir_all(&staging).map_err(|e| format!("cannot create {}: {e}", staging.display()))?;

    let outcome = extract_cef_entries(&mut tar, &top, &staging, archive);
    let checked = outcome.and_then(|()| {
        for required in pin.cef_required() {
            if !staging.join(required).is_file() {
                return Err(format!("{} has no {required}", archive.display()));
            }
        }
        if pin.os() == "macos" && !has_v8_snapshot(&staging) {
            return Err(format!("{} has no v8_context_snapshot file", archive.display()));
        }
        Ok(())
    });
    if let Err(message) = checked {
        let _ = fs::remove_dir_all(&staging);
        return Err(message);
    }
    if dist.exists() {
        fs::remove_dir_all(dist).map_err(|e| format!("cannot replace {}: {e}", dist.display()))?;
    }
    fs::rename(&staging, dist).map_err(|e| format!("cannot move {} into place: {e}", staging.display()))
}

/// Whether the framework of a macOS dist below `root` holds a V8 context snapshot.
fn has_v8_snapshot(root: &Path) -> bool {
    let resources = root.join(engines_mac::FRAMEWORK).join("Resources");
    fs::read_dir(resources).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("v8_context_snapshot") && name.ends_with(".bin") && entry.path().is_file()
        })
    })
}

/// The permissions an extracted CEF file gets on Unix: the archive says which files run.
#[cfg(any(unix, test))]
fn file_mode(archive_mode: u32) -> u32 {
    if archive_mode & 0o111 == 0 { 0o644 } else { 0o755 }
}

fn extract_cef_entries<R: Read>(
    tar: &mut tar::Archive<R>,
    top: &str,
    staging: &Path,
    archive: &Path,
) -> Result<(), String> {
    let mut written: HashSet<PathBuf> = HashSet::new();
    let entries = tar
        .entries()
        .map_err(|e| format!("cannot read {}: {e}", archive.display()))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("cannot read {}: {e}", archive.display()))?;
        let kind = entry.header().entry_type();
        let raw = entry
            .path()
            .map_err(|e| format!("{} has an unreadable entry name: {e}", archive.display()))?
            .into_owned();
        match kind {
            tar::EntryType::XGlobalHeader | tar::EntryType::XHeader => continue,
            tar::EntryType::Regular | tar::EntryType::Continuous | tar::EntryType::Directory => {}
            other => {
                return Err(format!(
                    "{} holds the entry '{}' of type {other:?}; links and devices are refused",
                    archive.display(),
                    raw.display()
                ));
            }
        }
        let parts = safe_parts(&raw).map_err(|e| format!("{}: {e}", archive.display()))?;
        let Some((first, rest)) = parts.split_first() else {
            continue;
        };
        if first != top {
            return Err(format!(
                "{}: entry '{}' is outside the archive's top folder '{top}'",
                archive.display(),
                raw.display()
            ));
        }
        let Some((root, inner)) = rest.split_first() else {
            if kind == tar::EntryType::Directory {
                continue;
            }
            return Err(format!("{}: the top folder name '{top}' is a file", archive.display()));
        };
        let relative: &[String] = match root.as_str() {
            "Release" | "Resources" => inner,
            name if CEF_TOP_ENTRIES.contains(&name) => rest,
            _ => continue,
        };
        if relative.is_empty() {
            continue;
        }
        let destination = relative
            .iter()
            .fold(staging.to_path_buf(), |path, part| path.join(part));
        if kind == tar::EntryType::Directory {
            fs::create_dir_all(&destination).map_err(|e| format!("cannot create {}: {e}", destination.display()))?;
            continue;
        }
        if !written.insert(destination.clone()) {
            return Err(format!(
                "{} holds two entries that land on {}",
                archive.display(),
                destination.display()
            ));
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        let mut out = File::create(&destination).map_err(|e| format!("cannot write {}: {e}", destination.display()))?;
        io::copy(&mut entry, &mut out)
            .and_then(|_| out.flush())
            .map_err(|e| format!("cannot write {}: {e}", destination.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = entry
                .header()
                .mode()
                .map_err(|e| format!("{} has an unreadable mode: {e}", archive.display()))?;
            out.set_permissions(fs::Permissions::from_mode(file_mode(mode)))
                .map_err(|e| format!("cannot set the mode of {}: {e}", destination.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            Self::below(&std::env::temp_dir(), name)
        }

        /// A scratch folder under `target/`.
        fn in_target(name: &str) -> Self {
            Self::below(&crate::target_dir(), name)
        }

        fn below(parent: &Path, name: &str) -> Self {
            let path = parent.join(format!("sucrose-xtask-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }
    }

    /// The machine of most tests: an x86_64 Windows.
    const WINDOWS_X64: Host = Host {
        os: Some("windows"),
        arch: Some("x86_64"),
    };

    /// An Apple Silicon Mac.
    const MAC_ARM: Host = Host {
        os: Some("macos"),
        arch: Some("aarch64"),
    };

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const HELLO_SHA256: &str = "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";

    fn test_pin(arch: &str) -> Pin {
        let mut pins = parse_manifest(MANIFEST).expect("manifest parses");
        let mut pin = pins.remove(0);
        pin.arch = arch.to_owned();
        pin
    }

    #[test]
    fn the_committed_manifest_pins_three_architectures() {
        let all = parse_manifest(MANIFEST).expect("manifest parses");
        let pins: Vec<&Pin> = all
            .iter()
            .filter(|p| p.name == "libmpv" && p.os() == "windows")
            .collect();
        let arches: Vec<&str> = pins.iter().map(|p| p.arch.as_str()).collect();
        assert_eq!(arches, ["x86_64", "i686", "aarch64"]);
        for pin in &pins {
            assert!(
                pin.url
                    .starts_with("https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261111/")
            );
            assert!(
                !pin.url.contains("x86_64-v3"),
                "the v3 build needs AVX2 and is never pinned"
            );
            assert_eq!(pin.file(), "libmpv-2.dll");
            assert_eq!(pin.header(), "include/mpv/client.h");
        }
        assert_eq!(
            pins[0].sha256,
            "273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452"
        );
    }

    #[test]
    fn the_committed_manifest_pins_libmpv_for_three_macos_flavors() {
        let all = parse_manifest(MANIFEST).expect("manifest parses");
        let pins: Vec<&Pin> = all.iter().filter(|p| p.name == "libmpv" && p.os() == "macos").collect();
        let rows: Vec<(&str, &str)> = pins.iter().map(|p| (p.name.as_str(), p.arch.as_str())).collect();
        assert_eq!(
            rows,
            [("libmpv", "universal"), ("libmpv", "aarch64"), ("libmpv", "x86_64")]
        );
        for (pin, flavor) in pins.iter().zip(["universal", "arm64", "x86_64"]) {
            assert_eq!(
                pin.url,
                format!(
                    "https://github.com/Taiizor/Sucrose/releases/download/engines-libmpv-macos-20261113/\
                     libmpv-macos-{}-20261113.7z",
                    pin.arch
                )
            );
            assert_eq!(
                text(&pin.source),
                format!("https://iina.io/dylibs/latest/{flavor}/filelist.txt")
            );
            assert!(pin.is_dylibs(), "{}", pin.arch);
            assert_eq!(pin.file(), "libmpv.2.dylib");
            assert_eq!(pin.files, Some(48));
            assert_eq!(text(&pin.snapshot), crate::mirror_libmpv::SNAPSHOT);
            assert_eq!(text(&pin.mpv_version), crate::mirror_libmpv::MPV_VERSION);
            assert_eq!(pin.license, "GPL-3.0-or-later");
        }
        // bindgen reads the Windows header: the summary of an architecture both systems pin is the Windows one.
        #[cfg(feature = "bindgen")]
        assert!(pin_summary("libmpv", "x86_64").is_ok_and(|summary| summary.contains("shinchiro")));
    }

    #[test]
    fn parse_manifest_rejects_bad_pins() {
        let good = MANIFEST;
        let bad_hash = good.replacen(
            "273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452",
            "abc",
            1,
        );
        assert!(parse_manifest(&bad_hash).is_err());
        let plain_http = good.replacen("https://", "http://", 1);
        assert!(parse_manifest(&plain_http).is_err());
        let unknown_arch = good.replacen("arch = \"x86_64\"", "arch = \"riscv\"", 1);
        assert!(parse_manifest(&unknown_arch).is_err());
        let duplicate = good.replacen("arch = \"i686\"", "arch = \"x86_64\"", 1);
        assert!(parse_manifest(&duplicate).is_err());
        let escaping = good.replacen("file = \"libmpv-2.dll\"", "file = \"../libmpv-2.dll\"", 1);
        assert!(parse_manifest(&escaping).is_err());
    }

    #[test]
    fn verify_sha256_accepts_the_right_hash() {
        let scratch = Scratch::new("hash-ok");
        let file = scratch.0.join("hello.bin");
        fs::write(&file, b"hello world").expect("write");
        assert_eq!(verify_sha256(&file, HELLO_SHA256), Ok(()));
    }

    #[test]
    fn verify_sha256_rejects_a_wrong_hash() {
        let scratch = Scratch::new("hash-bad");
        let file = scratch.0.join("hello.bin");
        fs::write(&file, b"hello world").expect("write");
        let wrong = "0".repeat(64);
        let error = verify_sha256(&file, &wrong).expect_err("a wrong hash must fail");
        assert!(error.starts_with("sha256 mismatch for hello.bin"), "{error}");
    }

    #[test]
    fn verify_sha256_rejects_a_missing_file() {
        let scratch = Scratch::new("hash-missing");
        assert!(verify_sha256(&scratch.0.join("absent.bin"), HELLO_SHA256).is_err());
    }

    #[test]
    fn a_mismatching_archive_is_deleted_and_never_extracted() {
        let scratch = Scratch::new("tampered");
        let archive = scratch.0.join("fake.7z");
        fs::write(&archive, b"not an archive").expect("write");
        let pin = test_pin("x86_64");
        let error = obtain_archive(&pin, Some(&archive), &scratch.0.join("cache.7z")).expect_err("hash must not match");
        assert!(error.starts_with("sha256 mismatch"), "{error}");
        assert!(archive.exists(), "the user's own --from file is never deleted");
        assert!(!scratch.0.join("cache.7z").exists(), "the copy in the cache is deleted");
    }

    #[test]
    fn arch_for_maps_rust_names_to_pin_names() {
        assert_eq!(arch_for("x86_64"), Some("x86_64"));
        assert_eq!(arch_for("x86"), Some("i686"));
        assert_eq!(arch_for("aarch64"), Some("aarch64"));
        assert_eq!(arch_for("riscv64"), None);
    }

    #[test]
    fn destinations_always_include_debug_for_the_host_only() {
        let scratch = Scratch::new("destinations");
        let target = &scratch.0;
        let folders = |arch| destinations(target, "windows", arch, WINDOWS_X64);
        assert_eq!(folders("x86_64"), [target.join("debug")]);
        assert!(folders("i686").is_empty());

        fs::create_dir_all(target.join("release")).expect("create");
        fs::create_dir_all(target.join("i686-pc-windows-msvc").join("debug")).expect("create");
        assert_eq!(folders("x86_64"), [target.join("debug"), target.join("release")]);
        assert_eq!(folders("i686"), [target.join("i686-pc-windows-msvc").join("debug")]);
    }

    #[test]
    fn parse_args_reads_arch_and_from() {
        let args: Vec<String> = ["--arch", "all", "--from", "a.7z"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let options = parse_args(&args).expect("valid");
        assert_eq!(options.arch.as_deref(), Some("all"));
        assert_eq!(options.from, Some(PathBuf::from("a.7z")));
        assert_eq!(options.engine, None);
        assert!(!options.print_sha256);
        assert!(parse_args(&["--arch".to_owned()]).is_err());
        assert!(parse_args(&["--bogus".to_owned()]).is_err());
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parse_args_reads_engine_and_print_sha256() {
        let options = parse_args(&strings(&["--engine", "cef", "--print-sha256"])).expect("valid");
        assert_eq!(options.engine.as_deref(), Some("cef"));
        assert!(options.print_sha256);
        let all = parse_args(&strings(&["--engine", "all"])).expect("valid");
        assert_eq!(all.engine, None);
        assert!(parse_args(&strings(&["--engine", "vlc"])).is_err());
        assert!(parse_args(&strings(&["--engine"])).is_err());
    }

    #[test]
    fn select_picks_the_engine_and_architecture_asked_for() {
        let pins = parse_manifest(MANIFEST).expect("manifest parses");
        let names = |args: &[&str], arch: Option<&str>| -> Vec<(String, String)> {
            let options = parse_args(&strings(args)).expect("valid");
            let host = Host {
                os: Some("windows"),
                arch,
            };
            select(&pins, &options, host)
                .expect("selects")
                .iter()
                .map(|p| (p.name.clone(), p.arch.clone()))
                .collect()
        };
        // No argument: every engine pinned for the host.
        assert_eq!(
            names(&[], Some("x86_64")),
            [
                ("libmpv".to_owned(), "x86_64".to_owned()),
                ("cef".to_owned(), "x86_64".to_owned()),
                ("libvlc".to_owned(), "x86_64".to_owned())
            ]
        );
        assert_eq!(
            names(&["--engine", "cef"], Some("aarch64")),
            [("cef".to_owned(), "aarch64".to_owned())]
        );
        assert_eq!(names(&["--engine", "libmpv", "--arch", "all"], None).len(), 3);
        assert_eq!(names(&["--arch", "all"], None).len(), 9);
        let nothing = parse_args(&strings(&["--arch", "riscv"])).expect("valid");
        assert!(select(&pins, &nothing, WINDOWS_X64).is_err());
        let no_host = parse_args(&strings(&[])).expect("valid");
        let unknown_arch = Host {
            os: Some("windows"),
            arch: None,
        };
        assert!(select(&pins, &no_host, unknown_arch).is_err());
        let unknown_os = Host {
            os: None,
            arch: Some("x86_64"),
        };
        assert_eq!(
            select(&pins, &no_host, unknown_os).map(|wanted| wanted.len()),
            Err("this machine's OS has no pins; pass --os".to_owned())
        );
    }

    fn cef_pin(arch: &str) -> Pin {
        parse_manifest(MANIFEST)
            .expect("manifest parses")
            .into_iter()
            .find(|p| p.name == "cef" && p.os() == "windows" && p.arch == arch)
            .expect("a cef pin")
    }

    /// The manifest with one key of the first cef row renamed away, so the row lacks it.
    fn without_cef_key(key: &str) -> String {
        let at = MANIFEST.find("name = \"cef\"").expect("cef rows exist");
        let (head, tail) = MANIFEST.split_at(at);
        let needle = format!("\n{key} = ");
        assert!(tail.contains(&needle), "the cef row has {key}");
        format!("{head}{}", tail.replacen(&needle, &format!("\nx_{key} = "), 1))
    }

    #[test]
    fn the_committed_manifest_pins_cef_for_three_architectures() {
        let all = parse_manifest(MANIFEST).expect("manifest parses");
        let pins: Vec<&Pin> = all.iter().filter(|p| p.is_cef() && p.os() == "windows").collect();
        let arches: Vec<&str> = pins.iter().map(|p| p.arch.as_str()).collect();
        assert_eq!(arches, ["x86_64", "i686", "aarch64"]);
        for pin in &pins {
            assert!(
                pin.url
                    .starts_with("https://cef-builds.spotifycdn.com/cef_binary_156.0.31%2B")
            );
            assert!(pin.url.ends_with("_minimal.tar.bz2"));
            assert_eq!(
                pin.version.as_deref(),
                Some("156.0.31+ge603d97+chromium-156.0.8078.100")
            );
            assert_eq!(pin.layout.as_deref(), Some("tree"));
            assert_eq!(pin.license, "BSD-3-Clause");
            assert_eq!(pin.cef_version_folder(), "156.0.31");
        }
        assert_eq!(
            pins[0].upstream_sha1.as_deref(),
            Some("d179fb251141d6c30992a1775db80a6a879852ba")
        );
        assert_eq!(
            all.iter().filter(|p| p.name == "libmpv" && p.os() == "windows").count(),
            3
        );
    }

    #[test]
    fn a_cef_row_without_its_required_fields_is_refused() {
        for key in ["sha256", "version", "upstream_sha1", "layout", "size"] {
            assert!(parse_manifest(&without_cef_key(key)).is_err(), "{key}");
        }
        assert!(parse_manifest(MANIFEST).is_ok());
    }

    #[test]
    fn a_second_cef_row_for_one_architecture_or_a_plain_http_url_is_refused() {
        let at = MANIFEST.find("name = \"cef\"").expect("cef rows exist");
        let (head, tail) = MANIFEST.split_at(at);
        let duplicate = format!("{head}{}", tail.replacen("arch = \"i686\"", "arch = \"x86_64\"", 1));
        assert!(parse_manifest(&duplicate).is_err());
        let plain_http = format!("{head}{}", tail.replacen("https://", "http://", 1));
        assert!(parse_manifest(&plain_http).is_err());
        let bad_sha1 = format!(
            "{head}{}",
            tail.replacen("d179fb251141d6c30992a1775db80a6a879852ba", "d179", 1)
        );
        assert!(parse_manifest(&bad_sha1).is_err());
        let wrong_layout = format!("{head}{}", tail.replacen("layout = \"tree\"", "layout = \"flat\"", 1));
        assert!(parse_manifest(&wrong_layout).is_err());
        // One libmpv and one cef row for the same architecture are fine.
        assert!(parse_manifest(MANIFEST).is_ok());
    }

    #[test]
    fn the_cef_layout_is_the_folder_cef_dll_sys_reads() {
        let target = Path::new("target");
        let x64 = cef_pin("x86_64");
        let dist = cef_dist_dir(&x64, target);
        assert!(
            dist.ends_with(Path::new("engines/cef/156.0.31/cef_windows_x86_64")),
            "{dist:?}"
        );
        assert!(cef_dist_dir(&cef_pin("i686"), target).ends_with("cef_windows_x86"));
        assert!(cef_dist_dir(&cef_pin("aarch64"), target).ends_with("cef_windows_aarch64"));
        assert_eq!(
            x64.cef_archive_name(),
            "cef_binary_156.0.31+ge603d97+chromium-156.0.8078.100_windows64_minimal.tar.bz2"
        );
        assert_eq!(
            x64.cef_top_folder(),
            "cef_binary_156.0.31+ge603d97+chromium-156.0.8078.100_windows64_minimal"
        );
        let archive = archive_path(&x64, target);
        assert!(
            archive.starts_with(Path::new("target/engines/cef/downloads")),
            "{archive:?}"
        );
        assert!(!archive.starts_with(dist.parent().expect("version folder")));
    }

    /// One tar entry written from raw header bytes, so unsafe names and types can be built.
    fn raw_entry(builder: &mut tar::Builder<Vec<u8>>, name: &str, kind: tar::EntryType, data: &[u8]) {
        moded_entry(builder, name, kind, 0o644, data);
    }

    /// An entry under exactly this name. A name that does not fit a header goes through the long-name form, which only
    /// takes safe names.
    fn moded_entry(builder: &mut tar::Builder<Vec<u8>>, name: &str, kind: tar::EntryType, mode: u32, data: &[u8]) {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(data.len() as u64);
        header.set_mode(mode);
        if name.len() > header.as_old().name.len() {
            builder.append_data(&mut header, name, data).expect("append long entry");
            return;
        }
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        builder.append(&header, data).expect("append entry");
    }

    /// A tar.bz2 named like the pin's archive, holding the given (name, type, bytes) entries.
    fn cef_archive(folder: &Path, pin: &Pin, entries: &[(&str, tar::EntryType, &[u8])]) -> PathBuf {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, kind, data) in entries {
            raw_entry(&mut builder, name, *kind, data);
        }
        let tarball = builder.into_inner().expect("finish tar");
        let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        encoder.write_all(&tarball).expect("compress");
        let path = folder.join(pin.cef_archive_name());
        fs::write(&path, encoder.finish().expect("finish bz2")).expect("write archive");
        path
    }

    fn good_entries(top: &str) -> Vec<(String, tar::EntryType, Vec<u8>)> {
        let file = tar::EntryType::Regular;
        vec![
            (format!("{top}/"), tar::EntryType::Directory, Vec::new()),
            (format!("{top}/Release/libcef.dll"), file, b"dll".to_vec()),
            (format!("{top}/Release/libcef.lib"), file, b"lib".to_vec()),
            (format!("{top}/Resources/icudtl.dat"), file, b"icu".to_vec()),
            (format!("{top}/Resources/locales/en-US.pak"), file, b"pak".to_vec()),
            (format!("{top}/CMakeLists.txt"), file, b"cmake".to_vec()),
            (format!("{top}/include/cef_api_versions.h"), file, b"header".to_vec()),
            (format!("{top}/libcef_dll/wrapper.cc"), file, b"wrapper".to_vec()),
            (format!("{top}/README.txt"), file, b"readme".to_vec()),
            (format!("{top}/tests/ceftests.exe"), file, b"dropped".to_vec()),
        ]
    }

    fn borrowed(entries: &[(String, tar::EntryType, Vec<u8>)]) -> Vec<(&str, tar::EntryType, &[u8])> {
        entries.iter().map(|(n, k, d)| (n.as_str(), *k, d.as_slice())).collect()
    }

    #[test]
    fn cef_extraction_builds_the_layout_download_cef_makes() {
        let scratch = Scratch::new("cef-layout");
        let pin = cef_pin("x86_64");
        let entries = good_entries(&pin.cef_top_folder());
        let archive = cef_archive(&scratch.0, &pin, &borrowed(&entries));
        let dist = scratch.0.join("cef").join("156.0.31").join("cef_windows_x86_64");

        install_cef(&archive, &pin, &dist).expect("extracts");
        assert_eq!(fs::read(dist.join("libcef.dll")).expect("dll"), b"dll");
        assert_eq!(fs::read(dist.join("libcef.lib")).expect("lib"), b"lib");
        assert_eq!(fs::read(dist.join("icudtl.dat")).expect("icu"), b"icu");
        assert_eq!(fs::read(dist.join("locales").join("en-US.pak")).expect("pak"), b"pak");
        assert_eq!(fs::read(dist.join("CMakeLists.txt")).expect("cmake"), b"cmake");
        assert_eq!(
            fs::read(dist.join("include").join("cef_api_versions.h")).expect("header"),
            b"header"
        );
        assert_eq!(
            fs::read(dist.join("libcef_dll").join("wrapper.cc")).expect("wrapper"),
            b"wrapper"
        );
        assert!(!dist.join("Release").exists() && !dist.join("Resources").exists());
        assert!(
            !dist.join("tests").exists(),
            "entries the build never reads are dropped"
        );
        assert!(!dist.with_file_name("extracting_cef_windows_x86_64").exists());

        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dist.join("archive.json")).expect("archive.json")).expect("json");
        assert_eq!(json["type"], "minimal");
        assert_eq!(json["name"], pin.cef_archive_name());
        assert_eq!(json["sha1"], text(&pin.upstream_sha1));
    }

    #[test]
    fn cef_extraction_refuses_unsafe_entries_and_writes_nothing() {
        let pin = cef_pin("x86_64");
        let top = pin.cef_top_folder();
        let cases: Vec<(&str, String, tar::EntryType)> = vec![
            ("absolute", "/etc/passwd".to_owned(), tar::EntryType::Regular),
            ("parent", format!("{top}/../escape.txt"), tar::EntryType::Regular),
            ("drive", format!("{top}/Release/C:evil.dll"), tar::EntryType::Regular),
            (
                "backslash",
                format!("{top}/Release/a\\..\\b.dll"),
                tar::EntryType::Regular,
            ),
            ("symlink", format!("{top}/Release/link"), tar::EntryType::Symlink),
            ("hardlink", format!("{top}/Release/hard"), tar::EntryType::Link),
            ("device", format!("{top}/Release/dev"), tar::EntryType::Char),
            ("block device", format!("{top}/Release/blk"), tar::EntryType::Block),
            ("fifo", format!("{top}/Release/fifo"), tar::EntryType::Fifo),
            (
                "other top folder",
                "other_top/Release/libcef.dll".to_owned(),
                tar::EntryType::Regular,
            ),
            (
                "link outside the used folders",
                format!("{top}/tests/link"),
                tar::EntryType::Symlink,
            ),
        ];
        for (label, name, kind) in cases {
            let scratch = Scratch::new(&format!("cef-unsafe-{}", label.replace(' ', "-")));
            let mut entries = good_entries(&top);
            entries.insert(3, (name, kind, Vec::new()));
            let archive = cef_archive(&scratch.0, &pin, &borrowed(&entries));
            let dist = scratch.0.join("cef").join("156.0.31").join("cef_windows_x86_64");

            let error = install_cef(&archive, &pin, &dist).expect_err(label);
            assert!(!error.is_empty(), "{label}");
            assert!(!dist.exists(), "{label}: the dist must not exist");
            assert!(
                !dist.with_file_name("extracting_cef_windows_x86_64").exists(),
                "{label}: no staging folder is left"
            );
            assert!(!scratch.0.join("escape.txt").exists(), "{label}");
        }
    }

    #[test]
    fn cef_extraction_refuses_an_archive_without_the_runtime_files() {
        let scratch = Scratch::new("cef-incomplete");
        let pin = cef_pin("x86_64");
        let top = pin.cef_top_folder();
        let archive = cef_archive(
            &scratch.0,
            &pin,
            &[(&format!("{top}/CMakeLists.txt"), tar::EntryType::Regular, b"cmake")],
        );
        let dist = scratch.0.join("cef").join("156.0.31").join("cef_windows_x86_64");
        let error = install_cef(&archive, &pin, &dist).expect_err("no libcef.dll inside");
        assert!(error.contains("libcef.dll"), "{error}");
        assert!(!dist.exists());
    }

    fn mac_cef_pin(arch: &str) -> Pin {
        parse_manifest(MANIFEST)
            .expect("manifest parses")
            .into_iter()
            .find(|p| p.name == "cef" && p.os() == "macos" && p.arch == arch)
            .expect("a macos cef pin")
    }

    #[test]
    fn the_committed_manifest_pins_cef_for_two_macos_architectures() {
        let all = parse_manifest(MANIFEST).expect("manifest parses");
        let pins: Vec<&Pin> = all.iter().filter(|p| p.is_cef() && p.os() == "macos").collect();
        let arches: Vec<&str> = pins.iter().map(|p| p.arch.as_str()).collect();
        assert_eq!(arches, ["aarch64", "x86_64"]);
        let windows = cef_pin("x86_64");
        for (pin, platform) in pins.iter().zip(["macosarm64", "macosx64"]) {
            assert_eq!(
                pin.url,
                format!(
                    "https://cef-builds.spotifycdn.com/cef_binary_156.0.31%2Bge603d97%2Bchromium-156.0.8078.100_\
                     {platform}_minimal.tar.bz2"
                )
            );
            assert_eq!(pin.version, windows.version, "one CEF version on every OS");
            assert_eq!(pin.layout.as_deref(), Some("tree"));
            assert_eq!(pin.license, "BSD-3-Clause");
        }
        assert_eq!(
            (pins[0].sha256.as_str(), pins[0].size, text(&pins[0].upstream_sha1)),
            (
                "1bd39ff38db20baa5b52768919d6599aafb4aacbc7fd192458496749a0630ee8",
                134_916_866,
                "7d1d513c779db3829f69a35567f3fd8e641ed5a9"
            )
        );
        assert_eq!(
            (pins[1].sha256.as_str(), pins[1].size, text(&pins[1].upstream_sha1)),
            (
                "58ffeec9beff9f0f57cca19fa950674f9756c1b28ba595129ba613806633b6fa",
                141_698_452,
                "e52c87e35b44b526268f79f5fe63e2519c0ec6a8"
            )
        );
        // The Windows rows come first, so the first row of the engine stays a Windows one.
        let first = all.iter().find(|p| p.is_cef()).expect("a cef row");
        assert_eq!(first.os(), "windows");
    }

    #[test]
    fn the_macos_cef_layout_is_the_folder_cef_dll_sys_reads() {
        let target = Path::new("target");
        for (arch, folder) in [("aarch64", "cef_macos_aarch64"), ("x86_64", "cef_macos_x86_64")] {
            let pin = mac_cef_pin(arch);
            assert_eq!(
                cef_dist_dir(&pin, target),
                target.join("engines").join("cef").join("156.0.31").join(folder)
            );
            assert_eq!(
                pin.cef_required()[0],
                format!("{}/Chromium Embedded Framework", engines_mac::FRAMEWORK)
            );
            assert!(
                pin.cef_required()
                    .iter()
                    .all(|name| !name.ends_with(".dll") && !name.ends_with(".lib"))
            );
            assert_eq!(
                archive_path(&pin, target).parent(),
                Some(target.join("engines").join("cef").join("downloads").as_path())
            );
        }
        assert_eq!(cef_pin("x86_64").cef_required()[0], "libcef.dll");
    }

    /// The entries of a small macOS CEF archive below `top`: (name, mode, bytes); a name ending in `/` is a folder.
    fn good_mac_entries(top: &str) -> Vec<(String, u32, &'static [u8])> {
        let framework = format!("{top}/Release/{}", engines_mac::FRAMEWORK);
        let entries: [(String, u32, &[u8]); 14] = [
            (format!("{top}/"), 0o755, b""),
            (format!("{framework}/"), 0o755, b""),
            (format!("{framework}/Chromium Embedded Framework"), 0o755, b"cef"),
            (format!("{framework}/Libraries/libEGL.dylib"), 0o755, b"egl"),
            (format!("{framework}/Resources/icudtl.dat"), 0o644, b"icu"),
            (format!("{framework}/Resources/resources.pak"), 0o644, b"pak"),
            (
                format!("{framework}/Resources/v8_context_snapshot.arm64.bin"),
                0o644,
                b"v8",
            ),
            (format!("{framework}/Resources/en.lproj/locale.pak"), 0o644, b"en"),
            (format!("{top}/CMakeLists.txt"), 0o644, b"cmake"),
            (format!("{top}/cmake/cef_variables.cmake"), 0o644, b"variables"),
            (format!("{top}/include/cef_api_versions.h"), 0o644, b"header"),
            (format!("{top}/libcef_dll/CMakeLists.txt"), 0o644, b"wrapper"),
            (format!("{top}/README.txt"), 0o644, b"readme"),
            (format!("{top}/bazel/mac/variables.bzl"), 0o644, b"dropped"),
        ];
        entries.to_vec()
    }

    fn mac_cef_archive(folder: &Path, pin: &Pin, entries: &[(String, u32, &[u8])], link: Option<&str>) -> PathBuf {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, mode, data) in entries {
            let kind = if name.ends_with('/') {
                tar::EntryType::Directory
            } else {
                tar::EntryType::Regular
            };
            moded_entry(&mut builder, name, kind, *mode, data);
        }
        if let Some(name) = link {
            moded_entry(&mut builder, name, tar::EntryType::Symlink, 0o755, b"");
        }
        let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        encoder
            .write_all(&builder.into_inner().expect("finish tar"))
            .expect("compress");
        let path = folder.join(pin.cef_archive_name());
        fs::write(&path, encoder.finish().expect("finish bz2")).expect("write archive");
        path
    }

    #[test]
    fn a_macos_cef_dist_keeps_its_framework_tree_and_its_executable_files() {
        let scratch = Scratch::new("cef-mac");
        let pin = mac_cef_pin("aarch64");
        let entries = good_mac_entries(&pin.cef_top_folder());
        let archive = mac_cef_archive(&scratch.0, &pin, &entries, None);
        let dist = scratch.0.join("cef").join("156.0.31").join("cef_macos_aarch64");

        install_cef(&archive, &pin, &dist).expect("extracts");

        let framework = dist.join(engines_mac::FRAMEWORK);
        for (file, content) in [
            ("Chromium Embedded Framework", "cef"),
            ("Libraries/libEGL.dylib", "egl"),
            ("Resources/icudtl.dat", "icu"),
            ("Resources/resources.pak", "pak"),
            ("Resources/v8_context_snapshot.arm64.bin", "v8"),
            ("Resources/en.lproj/locale.pak", "en"),
        ] {
            let path = file.split('/').fold(framework.clone(), |path, part| path.join(part));
            assert_eq!(fs::read_to_string(&path).expect(file), content);
        }
        assert!(dist.join("libcef_dll").join("CMakeLists.txt").is_file());
        assert!(dist.join("cmake").join("cef_variables.cmake").is_file());
        assert!(!dist.join("Release").exists() && !dist.join("Resources").exists());
        assert!(
            !dist.join("bazel").exists(),
            "entries the build never reads are dropped"
        );
        assert!(dist.join("archive.json").is_file());

        assert_eq!(file_mode(0o100_755), 0o755);
        assert_eq!(file_mode(0o744), 0o755);
        assert_eq!(file_mode(0o100_644), 0o644);
        assert_eq!(file_mode(0o4777), 0o755, "no special bit comes from an archive");
        assert_eq!(file_mode(0o600), 0o644);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| fs::metadata(path).expect("metadata").permissions().mode() & 0o7777;
            assert_eq!(mode(&framework.join("Chromium Embedded Framework")), 0o755);
            assert_eq!(mode(&framework.join("Resources").join("icudtl.dat")), 0o644);
        }

        // Without a snapshot the dist is not usable, and a link refuses the archive as before.
        let without: Vec<(String, u32, &[u8])> = entries
            .iter()
            .filter(|(name, ..)| !name.contains("v8_context_snapshot"))
            .cloned()
            .collect();
        let archive = mac_cef_archive(&scratch.0, &pin, &without, None);
        let other = scratch.0.join("cef").join("other");
        let error = install_cef(&archive, &pin, &other).expect_err("no snapshot");
        assert!(error.contains("v8_context_snapshot"), "{error}");
        assert!(!other.exists());
        let link = format!("{}/Release/link", pin.cef_top_folder());
        let archive = mac_cef_archive(&scratch.0, &pin, &entries, Some(&link));
        let error = install_cef(&archive, &pin, &other).expect_err("a link");
        assert!(error.contains("links and devices are refused"), "{error}");
        assert!(!other.exists());
    }

    #[test]
    fn ci_knows_whether_the_cef_dist_of_a_mac_is_fetched() {
        let scratch = Scratch::new("cef-fetched-mac");
        let fetched = |os, arch| cef_fetched_on(&scratch.0, Some(os), Some(arch));
        assert!(!fetched("macos", "aarch64"));
        assert!(!fetched("macos", "x86_64"));
        let dist = cef_dist_dir(&mac_cef_pin("aarch64"), &scratch.0);
        fs::create_dir_all(&dist).expect("create");
        assert!(
            !fetched("macos", "aarch64"),
            "a folder without archive.json is not a dist"
        );
        fs::write(dist.join("archive.json"), b"{}").expect("write");
        assert!(fetched("macos", "aarch64"));
        assert!(!fetched("macos", "x86_64"));
        // The dist of a Mac says nothing about Windows, and a host that builds no CEF needs none.
        assert!(!fetched("windows", "aarch64"));
        assert!(!dist_fetched(&scratch.0, "aarch64"));
        assert!(cef_fetched_on(&scratch.0, None, Some("x86_64")));
        assert!(cef_fetched_on(&scratch.0, Some("macos"), None));
    }

    #[test]
    fn ci_knows_whether_the_cef_dist_of_the_host_is_fetched() {
        let scratch = Scratch::new("cef-fetched");
        assert!(!dist_fetched(&scratch.0, "x86_64"));
        assert!(!dist_fetched(&scratch.0, "aarch64"));
        assert!(!dist_fetched(&scratch.0, "i686"));
        assert!(
            dist_fetched(&scratch.0, "arm64ec"),
            "a target without a CEF build counts as fetched"
        );
        let dist = cef_dist_dir(&cef_pin("x86_64"), &scratch.0);
        fs::create_dir_all(&dist).expect("create");
        assert!(
            !dist_fetched(&scratch.0, "x86_64"),
            "a folder without archive.json is not a dist"
        );
        fs::write(dist.join("archive.json"), b"{}").expect("write");
        assert!(dist_fetched(&scratch.0, "x86_64"));
        assert!(!dist_fetched(&scratch.0, "aarch64"));
        assert!(!dist_fetched(&scratch.0, "i686"));
        let x86 = cef_dist_dir(&cef_pin("i686"), &scratch.0);
        fs::create_dir_all(&x86).expect("create");
        fs::write(x86.join("archive.json"), b"{}").expect("write");
        assert!(dist_fetched(&scratch.0, "i686"));
    }

    #[test]
    fn cef_extraction_replaces_a_stale_dist() {
        let scratch = Scratch::new("cef-replace");
        let pin = cef_pin("x86_64");
        let entries = good_entries(&pin.cef_top_folder());
        let archive = cef_archive(&scratch.0, &pin, &borrowed(&entries));
        let dist = scratch.0.join("cef").join("156.0.31").join("cef_windows_x86_64");
        fs::create_dir_all(&dist).expect("create");
        fs::write(dist.join("stale.txt"), b"old").expect("write");
        install_cef(&archive, &pin, &dist).expect("extracts");
        assert!(!dist.join("stale.txt").exists());
        assert!(dist.join("libcef.dll").is_file());
    }

    /// A dist with two runtime files at its top, one file in `locales/` and a folder that is not part of the runtime.
    fn fake_cef_dist(dist: &Path) {
        fs::create_dir_all(dist.join("locales")).expect("create");
        fs::create_dir_all(dist.join("include")).expect("create");
        fs::write(dist.join("libcef.dll"), b"dll").expect("write");
        fs::write(dist.join("archive.json"), b"{}").expect("write");
        fs::write(dist.join("locales").join("en-US.pak"), b"pak").expect("write");
        fs::write(dist.join("include").join("cef_api_versions.h"), b"header").expect("write");
    }

    fn modified(path: &Path) -> std::time::SystemTime {
        fs::metadata(path)
            .and_then(|meta| meta.modified())
            .expect("modified time")
    }

    #[test]
    fn the_cef_runtime_is_placed_and_a_second_run_keeps_the_identical_files() {
        let scratch = Scratch::new("cef-place");
        let dist = scratch.0.join("dist");
        fake_cef_dist(&dist);
        let folder = scratch.0.join("debug");

        assert_eq!(
            place_cef(&dist, &folder).expect("places"),
            Placed { copied: 3, kept: 0 }
        );
        assert_eq!(fs::read(folder.join("libcef.dll")).expect("dll"), b"dll");
        assert_eq!(fs::read(folder.join("archive.json")).expect("json"), b"{}");
        assert_eq!(fs::read(folder.join("locales").join("en-US.pak")).expect("pak"), b"pak");
        assert!(!folder.join("include").exists(), "only files and locales/ are placed");
        assert_eq!(
            modified(&folder.join("libcef.dll")),
            modified(&dist.join("libcef.dll")),
            "a placed file keeps the time of its source"
        );

        assert_eq!(
            place_cef(&dist, &folder).expect("up to date"),
            Placed { copied: 0, kept: 3 }
        );

        // A changed or deleted file is placed again; the others are kept.
        fs::write(folder.join("libcef.dll"), b"old dll").expect("write");
        fs::remove_file(folder.join("locales").join("en-US.pak")).expect("remove");
        assert_eq!(
            place_cef(&dist, &folder).expect("repairs"),
            Placed { copied: 2, kept: 1 }
        );
        assert_eq!(fs::read(folder.join("libcef.dll")).expect("dll"), b"dll");
        assert!(folder.join("locales").join("en-US.pak").is_file());
    }

    #[test]
    fn a_dist_without_locales_is_refused() {
        let scratch = Scratch::new("cef-place-no-locales");
        let dist = scratch.0.join("dist");
        fake_cef_dist(&dist);
        fs::remove_dir_all(dist.join("locales")).expect("remove");
        let error = place_cef(&dist, &scratch.0.join("debug")).expect_err("no locales");
        assert!(error.contains("locales"), "{error}");
    }

    /// The CI case of debug session windows-ci-red-05-18-f2: the dist comes from a cache and is up to date, and a restored
    /// build cache has the profile folder without the runtime files, so the files must be placed without a download.
    #[test]
    fn an_up_to_date_cef_dist_is_still_placed_next_to_the_executables() {
        let scratch = Scratch::new("cef-fetch-place");
        let target = &scratch.0;
        let up_to_date = |pin: &Pin| {
            let dist = cef_dist_dir(pin, target);
            fake_cef_dist(&dist);
            fs::write(
                dist.with_file_name(format!("{}.verified", pin.cef_os_arch())),
                &pin.sha256,
            )
            .expect("write the marker");
        };

        let x86 = cef_pin("i686");
        up_to_date(&x86);
        fetch_cef(&x86, None, target, WINDOWS_X64).expect("up to date");
        assert!(
            !target.join("i686-pc-windows-msvc").exists(),
            "no build folder of i686 yet, so nothing is placed"
        );

        let profile = target.join("i686-pc-windows-msvc").join("debug");
        fs::create_dir_all(profile.join("deps")).expect("create");
        fetch_cef(&x86, None, target, WINDOWS_X64).expect("up to date");
        assert_eq!(fs::read(profile.join("libcef.dll")).expect("dll"), b"dll");
        assert!(profile.join("locales").join("en-US.pak").is_file());
        assert!(
            !target.join("debug").exists(),
            "the host folder gets only the host's CEF"
        );

        let x64 = cef_pin("x86_64");
        up_to_date(&x64);
        fetch_cef(&x64, None, target, WINDOWS_X64).expect("up to date");
        assert_eq!(fs::read(target.join("debug").join("libcef.dll")).expect("dll"), b"dll");
    }

    #[test]
    fn extraction_writes_only_the_named_entries_to_fixed_paths() {
        let scratch = Scratch::new("extract");
        let content = scratch.0.join("content");
        fs::create_dir_all(content.join("pkg").join("include").join("mpv")).expect("create");
        fs::write(content.join("pkg").join("libmpv-2.dll"), b"dll bytes").expect("write");
        fs::write(
            content.join("pkg").join("include").join("mpv").join("client.h"),
            b"header bytes",
        )
        .expect("write");
        for name in ["render.h", "render_gl.h"] {
            fs::write(content.join("pkg").join("include").join("mpv").join(name), name).expect("write");
        }
        fs::write(content.join("pkg").join("other.txt"), b"unrelated").expect("write");
        let archive = scratch.0.join("fixture.7z");
        sevenz_rust2::compress_to_path(&content, &archive).expect("build fixture archive");

        let out = scratch.0.join("out");
        let pin = test_pin("x86_64");
        extract_pinned(&archive, &pin, &out).expect("extracts");
        assert_eq!(fs::read(out.join("libmpv-2.dll")).expect("dll"), b"dll bytes");
        assert_eq!(
            fs::read(out.join("include").join("mpv").join("client.h")).expect("header"),
            b"header bytes"
        );
        assert!(!out.join("other.txt").exists());
        assert!(!out.join("pkg").exists(), "archive paths are never reproduced");
    }

    #[test]
    fn extraction_reports_a_missing_entry() {
        let scratch = Scratch::new("extract-missing");
        let content = scratch.0.join("content");
        fs::create_dir_all(&content).expect("create");
        fs::write(content.join("libmpv-2.dll"), b"dll bytes").expect("write");
        let archive = scratch.0.join("fixture.7z");
        sevenz_rust2::compress_to_path(&content, &archive).expect("build fixture archive");

        let error =
            extract_pinned(&archive, &test_pin("x86_64"), &scratch.0.join("out")).expect_err("no header inside");
        assert!(error.contains("include/mpv/client.h"), "{error}");
    }

    fn vlc_pin(arch: &str) -> Pin {
        parse_manifest(MANIFEST)
            .expect("manifest parses")
            .into_iter()
            .find(|p| p.is_libvlc() && p.os() == "windows" && p.arch == arch)
            .expect("a libvlc pin")
    }

    /// The manifest with one key of the first libvlc row renamed away, so the row lacks it.
    fn without_libvlc_key(key: &str) -> String {
        let at = MANIFEST.find("name = \"libvlc\"").expect("libvlc rows exist");
        let (head, tail) = MANIFEST.split_at(at);
        let needle = format!("\n{key} = ");
        assert!(tail.contains(&needle), "the libvlc row has {key}");
        format!("{head}{}", tail.replacen(&needle, &format!("\nx_{key} = "), 1))
    }

    #[test]
    fn the_committed_manifest_pins_libvlc_for_three_architectures() {
        let all = parse_manifest(MANIFEST).expect("manifest parses");
        let pins: Vec<&Pin> = all.iter().filter(|p| p.is_libvlc() && p.os() == "windows").collect();
        let arches: Vec<&str> = pins.iter().map(|p| p.arch.as_str()).collect();
        assert_eq!(arches, ["x86_64", "i686", "aarch64"]);
        for pin in &pins {
            assert!(
                pin.url.starts_with("https://download.videolan.org/vlc/3.0.24/"),
                "{}",
                pin.url
            );
            assert!(pin.url.ends_with(".7z"));
            assert_eq!(pin.version.as_deref(), Some("3.0.24"));
            assert_eq!(pin.layout.as_deref(), Some("vlc"));
            assert!(is_lower_hex(&pin.sha256, 64));
            assert!(pin.size > 0);
            assert_eq!(pin.vlc_top_folder(), "vlc-3.0.24");
        }
        assert_eq!(
            pins[0].sha256,
            "1ed59c09152e78aff84663fa76efab26057716576db74332858810e5ef54ae1f"
        );
        assert_eq!(
            all.iter().filter(|p| p.name == "libmpv" && p.os() == "windows").count(),
            3
        );
        assert_eq!(all.iter().filter(|p| p.is_cef() && p.os() == "windows").count(), 3);
    }

    #[test]
    fn a_libvlc_row_without_its_required_fields_is_refused() {
        for key in ["sha256", "version", "layout", "size"] {
            assert!(parse_manifest(&without_libvlc_key(key)).is_err(), "{key}");
        }
        assert!(parse_manifest(MANIFEST).is_ok());
    }

    #[test]
    fn a_second_libvlc_row_for_one_architecture_a_plain_http_url_or_another_layout_is_refused() {
        let at = MANIFEST.find("name = \"libvlc\"").expect("libvlc rows exist");
        let (head, tail) = MANIFEST.split_at(at);
        let duplicate = format!("{head}{}", tail.replacen("arch = \"i686\"", "arch = \"x86_64\"", 1));
        assert!(parse_manifest(&duplicate).is_err());
        let plain_http = format!("{head}{}", tail.replacen("https://", "http://", 1));
        assert!(parse_manifest(&plain_http).is_err());
        let bad_hash = format!("{head}{}", tail.replacen(&vlc_pin("x86_64").sha256, "abc", 1));
        assert!(parse_manifest(&bad_hash).is_err());
        let wrong_layout = format!("{head}{}", tail.replacen("layout = \"vlc\"", "layout = \"tree\"", 1));
        assert!(parse_manifest(&wrong_layout).is_err());
        let not_7z = format!("{head}{}", tail.replacen(".7z", ".zip", 1));
        assert!(parse_manifest(&not_7z).is_err());
        // One libmpv, one cef and one libvlc row for the same architecture are fine.
        assert!(parse_manifest(MANIFEST).is_ok());
    }

    #[test]
    fn the_libvlc_archive_and_dist_live_in_their_own_folder_per_architecture() {
        let target = Path::new("target");
        let pin = vlc_pin("i686");

        assert_eq!(vlc_cache_dir(&pin, target), Path::new("target/engines/vlc/i686"));
        assert_eq!(
            archive_path(&pin, target),
            Path::new("target/engines/vlc/i686/vlc-3.0.24-win32.7z")
        );
        assert_ne!(
            archive_path(&pin, target).parent(),
            archive_path(&test_pin("i686"), target).parent(),
            "libmpv and libVLC never share a cache folder"
        );
    }

    fn parts(list: &[&str]) -> Option<Vec<String>> {
        Some(list.iter().map(|part| (*part).to_owned()).collect())
    }

    #[test]
    fn the_libvlc_entry_filter_maps_the_kept_entries_to_fixed_places_and_drops_the_rest() {
        let top = "vlc-3.0.24";
        let kept = [
            ("vlc-3.0.24/libvlc.dll", &["libvlc.dll"][..]),
            ("vlc-3.0.24/libvlccore.dll", &["libvlccore.dll"]),
            ("vlc-3.0.24/COPYING.txt", &["COPYING.txt"]),
            ("vlc-3.0.24/plugins/codec/x.dll", &["plugins", "codec", "x.dll"]),
            ("vlc-3.0.24/plugins/plugins.dat", &["plugins", "plugins.dat"]),
            (
                "vlc-3.0.24/sdk/include/vlc/libvlc.h",
                &["sdk", "include", "vlc", "libvlc.h"],
            ),
            (
                "vlc-3.0.24/sdk/include/vlc/plugins/vlc_common.h",
                &["sdk", "include", "vlc", "plugins", "vlc_common.h"],
            ),
        ];
        for (name, expected) in kept {
            assert_eq!(vlc_destination(name, top), Ok(parts(expected)), "{name}");
        }
        for dropped in [
            "vlc-3.0.24/vlc.exe",
            "vlc-3.0.24/lua/playlist/youtube.luac",
            "vlc-3.0.24/locale/de/LC_MESSAGES/vlc.mo",
            "vlc-3.0.24/sdk/lib/libvlc.lib",
            "vlc-3.0.24/sdk/include/vlc/readme.txt",
            "vlc-3.0.24/plugins",
            "vlc-3.0.24/sub/libvlc.dll",
            "vlc-3.0.24",
        ] {
            assert_eq!(vlc_destination(dropped, top), Ok(None), "{dropped}");
        }
    }

    #[test]
    fn an_unsafe_or_foreign_libvlc_entry_name_refuses_the_archive() {
        let top = "vlc-3.0.24";
        for name in [
            "/vlc-3.0.24/libvlc.dll",
            "vlc-3.0.24/../escape.dll",
            "vlc-3.0.24/plugins/../../escape.dll",
            "vlc-3.0.24/plugins/C:evil.dll",
            "vlc-3.0.24\\plugins\\a.dll",
            "C:/vlc-3.0.24/libvlc.dll",
            "other/libvlc.dll",
            "libvlc.dll",
        ] {
            assert!(vlc_destination(name, top).is_err(), "{name}");
        }
    }

    /// A 7z named like the pin's archive that holds the given (name, bytes) files.
    fn vlc_archive(folder: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let content = folder.join("content");
        for (name, data) in files {
            let path = content.join(name);
            fs::create_dir_all(path.parent().expect("parent")).expect("create");
            fs::write(&path, data).expect("write");
        }
        let archive = folder.join("vlc.7z");
        sevenz_rust2::compress_to_path(&content, &archive).expect("build fixture archive");
        archive
    }

    fn good_vlc_files() -> Vec<(&'static str, &'static [u8])> {
        vec![
            ("vlc-3.0.24/libvlc.dll", b"lib"),
            ("vlc-3.0.24/libvlccore.dll", b"core"),
            ("vlc-3.0.24/vlc.exe", b"dropped"),
            ("vlc-3.0.24/COPYING.txt", b"license"),
            ("vlc-3.0.24/plugins/codec/libavcodec_plugin.dll", b"plugin"),
            ("vlc-3.0.24/lua/extensions/x.luac", b"dropped"),
            ("vlc-3.0.24/sdk/include/vlc/libvlc.h", b"header"),
        ]
    }

    #[test]
    fn libvlc_extraction_writes_only_the_kept_entries_to_fixed_paths() {
        let scratch = Scratch::new("vlc-extract");
        let archive = vlc_archive(&scratch.0, &good_vlc_files());
        let dist = scratch.0.join("vlc").join("x86_64").join("dist");

        extract_vlc(&archive, &vlc_pin("x86_64"), &dist).expect("extracts");

        assert_eq!(fs::read(dist.join("libvlc.dll")).expect("dll"), b"lib");
        assert_eq!(fs::read(dist.join("libvlccore.dll")).expect("core"), b"core");
        assert_eq!(fs::read(dist.join("COPYING.txt")).expect("license"), b"license");
        assert_eq!(
            fs::read(dist.join("plugins").join("codec").join("libavcodec_plugin.dll")).expect("plugin"),
            b"plugin"
        );
        assert_eq!(
            fs::read(dist.join("sdk").join("include").join("vlc").join("libvlc.h")).expect("header"),
            b"header"
        );
        assert!(!dist.join("vlc.exe").exists() && !dist.join("lua").exists());
        assert!(!dist.join("vlc-3.0.24").exists(), "archive paths are never reproduced");
        assert!(!dist.with_file_name("dist.extracting").exists());
        assert!(vlc_folder_complete(&dist, &VLC_REQUIRED_FILES));
    }

    #[test]
    fn libvlc_extraction_refuses_an_archive_outside_its_top_folder_and_writes_nothing() {
        let scratch = Scratch::new("vlc-foreign");
        let mut files = good_vlc_files();
        files.push(("elsewhere/libvlc.dll", b"planted"));
        let archive = vlc_archive(&scratch.0, &files);
        let dist = scratch.0.join("vlc").join("x86_64").join("dist");

        let error = extract_vlc(&archive, &vlc_pin("x86_64"), &dist).expect_err("a foreign top folder");

        assert!(error.contains("outside the archive's top folder"), "{error}");
        assert!(!dist.exists(), "the dist must not exist");
        assert!(
            !dist.with_file_name("dist.extracting").exists(),
            "no staging folder is left"
        );
    }

    #[test]
    fn libvlc_extraction_refuses_an_archive_without_a_complete_libvlc() {
        for (label, missing) in [
            ("dll", "vlc-3.0.24/libvlc.dll"),
            ("core", "vlc-3.0.24/libvlccore.dll"),
            ("plugins", "vlc-3.0.24/plugins/codec/libavcodec_plugin.dll"),
        ] {
            let scratch = Scratch::new(&format!("vlc-incomplete-{label}"));
            let files: Vec<_> = good_vlc_files()
                .into_iter()
                .filter(|(name, _)| *name != missing)
                .collect();
            let archive = vlc_archive(&scratch.0, &files);
            let dist = scratch.0.join("vlc").join("x86_64").join("dist");

            let error = extract_vlc(&archive, &vlc_pin("x86_64"), &dist).expect_err(label);

            assert!(error.contains("no complete libVLC"), "{label}: {error}");
            assert!(!dist.exists(), "{label}");
            assert!(!dist.with_file_name("dist.extracting").exists(), "{label}");
        }
    }

    #[test]
    fn libvlc_extraction_replaces_a_stale_dist_only_when_the_new_one_is_complete() {
        let scratch = Scratch::new("vlc-replace");
        let dist = scratch.0.join("vlc").join("x86_64").join("dist");
        fs::create_dir_all(&dist).expect("create");
        fs::write(dist.join("stale.txt"), b"old").expect("write");

        let incomplete = vlc_archive(&scratch.0, &[("vlc-3.0.24/libvlc.dll", b"lib")]);
        assert!(extract_vlc(&incomplete, &vlc_pin("x86_64"), &dist).is_err());
        assert!(
            dist.join("stale.txt").is_file(),
            "a refused archive leaves the old dist"
        );

        let _ = fs::remove_dir_all(scratch.0.join("content"));
        let whole = vlc_archive(&scratch.0, &good_vlc_files());
        extract_vlc(&whole, &vlc_pin("x86_64"), &dist).expect("extracts");
        assert!(!dist.join("stale.txt").exists());
        assert!(dist.join("libvlc.dll").is_file());
    }

    #[test]
    fn the_vlc_folder_is_placed_whole_replaced_and_left_alone_when_current() {
        let scratch = Scratch::new("vlc-place");
        let pin = vlc_pin("x86_64");
        let dist = scratch.0.join("dist");
        fs::create_dir_all(dist.join("plugins").join("codec")).expect("create");
        fs::write(dist.join("libvlc.dll"), b"lib").expect("write");
        fs::write(dist.join("libvlccore.dll"), b"core").expect("write");
        fs::write(dist.join("plugins").join("codec").join("p.dll"), b"plugin").expect("write");
        fs::write(dist.join("COPYING.txt"), b"license").expect("write");
        let folder = scratch.0.join("debug");

        place_vlc(&dist, &folder, &pin).expect("places");
        let placed = folder.join("vlc");
        assert_eq!(fs::read(placed.join("libvlc.dll")).expect("dll"), b"lib");
        assert_eq!(fs::read(placed.join("libvlccore.dll")).expect("core"), b"core");
        assert_eq!(
            fs::read(placed.join("plugins").join("codec").join("p.dll")).expect("plugin"),
            b"plugin"
        );
        assert!(
            !placed.join("COPYING.txt").exists(),
            "only the DLLs and plugins are placed"
        );
        assert!(!folder.join("vlc.new").exists());
        assert!(vlc_folder_complete(&placed, &VLC_REQUIRED_FILES));

        // The same pin again changes nothing, even though the source is gone.
        fs::remove_dir_all(&dist).expect("remove the dist");
        place_vlc(&dist, &folder, &pin).expect("up to date");
        assert!(placed.join("libvlc.dll").is_file());

        // A folder of another pin, or a torn one, is replaced.
        fs::write(placed.join(MARKER), b"another pin").expect("write");
        fs::create_dir_all(dist.join("plugins")).expect("create");
        fs::write(dist.join("libvlc.dll"), b"new lib").expect("write");
        fs::write(dist.join("libvlccore.dll"), b"new core").expect("write");
        fs::write(dist.join("plugins").join("q.dll"), b"new plugin").expect("write");
        fs::write(placed.join("stale.txt"), b"old").expect("write");
        place_vlc(&dist, &folder, &pin).expect("replaces");
        assert_eq!(fs::read(placed.join("libvlc.dll")).expect("dll"), b"new lib");
        assert!(!placed.join("stale.txt").exists());
        assert!(!placed.join("plugins").join("codec").exists());
    }

    /// A minimal PE image (PE32+ when `wide`, else PE32) with one section at file offset 0x200 that holds an export
    /// directory naming `names`.
    fn pe_image(names: &[&str], wide: bool) -> Vec<u8> {
        fn put(image: &mut [u8], at: usize, bytes: &[u8]) {
            image[at..at + bytes.len()].copy_from_slice(bytes);
        }
        const RAW: usize = 0x200;
        const RVA: u32 = 0x1000;
        let mut image = vec![0_u8; RAW];
        put(&mut image, 0, b"MZ");
        let pe = 0x80_usize;
        put(&mut image, 0x3c, &u32::try_from(pe).expect("small").to_le_bytes());
        put(&mut image, pe, b"PE\0\0");
        let coff = pe + 4;
        put(&mut image, coff + 2, &1_u16.to_le_bytes());
        let optional_size: u16 = if wide { 240 } else { 224 };
        put(&mut image, coff + 16, &optional_size.to_le_bytes());
        let optional = coff + 20;
        let (magic, count_at, directories) = if wide {
            (0x20b_u16, optional + 108, optional + 112)
        } else {
            (0x10b_u16, optional + 92, optional + 96)
        };
        put(&mut image, optional, &magic.to_le_bytes());
        put(&mut image, count_at, &16_u32.to_le_bytes());

        // The export directory (40 bytes), the name table, then the names.
        let rva_of = |offset: usize| RVA + u32::try_from(offset).expect("small");
        let table = 40;
        let mut strings = Vec::new();
        let mut name_rvas = Vec::new();
        for name in names {
            name_rvas.extend_from_slice(&rva_of(table + 4 * names.len() + strings.len()).to_le_bytes());
            strings.extend_from_slice(name.as_bytes());
            strings.push(0);
        }
        let mut data = vec![0_u8; table];
        put(&mut data, 24, &u32::try_from(names.len()).expect("small").to_le_bytes());
        put(&mut data, 32, &rva_of(table).to_le_bytes());
        data.extend_from_slice(&name_rvas);
        data.extend_from_slice(&strings);
        let size = u32::try_from(data.len()).expect("small");

        put(&mut image, directories, &RVA.to_le_bytes());
        put(&mut image, directories + 4, &size.to_le_bytes());
        let section = optional + usize::from(optional_size);
        put(&mut image, section, b".edata");
        put(&mut image, section + 8, &size.to_le_bytes());
        put(&mut image, section + 12, &RVA.to_le_bytes());
        put(&mut image, section + 16, &size.to_le_bytes());
        put(
            &mut image,
            section + 20,
            &u32::try_from(RAW).expect("small").to_le_bytes(),
        );
        image.extend_from_slice(&data);
        image
    }

    #[test]
    fn the_export_names_of_a_pe32_and_a_pe32_plus_image_are_read_without_loading_it() {
        for wide in [true, false] {
            let image = pe_image(&["var_Type", "libvlc_new"], wide);

            assert_eq!(
                pe_export_names(&image).expect("a PE image"),
                ["var_Type", "libvlc_new"],
                "wide={wide}"
            );
        }
    }

    #[test]
    fn a_file_that_is_not_a_pe_image_or_is_cut_is_refused() {
        assert!(
            pe_export_names(b"core").is_err(),
            "the placeholder of the extraction tests"
        );
        let image = pe_image(&VLC_CORE_SYMBOLS, true);
        assert!(pe_export_names(&image[..0x210]).is_err(), "a name table cut off");
    }

    #[test]
    fn missing_exports_lists_every_required_name_the_image_lacks_in_order() {
        let exports = vec!["var_Type".to_owned(), "vlc_list_release".to_owned()];

        assert_eq!(
            missing_exports(&exports, &VLC_CORE_SYMBOLS),
            ["var_SetChecked", "var_GetChecked", "vlc_list_children"]
        );
        assert_eq!(missing_exports(&[], &["a"]), ["a"]);
        assert!(missing_exports(&exports, &[]).is_empty());
    }

    #[test]
    fn a_libvlc_pin_whose_core_lacks_a_player_function_is_refused_with_the_names_and_the_pin() {
        let scratch = Scratch::new("vlc-core-exports");
        let pin = vlc_pin("x86_64");
        let core = scratch.0.join("libvlccore.dll");
        let mut names: Vec<&str> = VLC_CORE_SYMBOLS.to_vec();
        names.retain(|name| *name != "var_GetChecked" && *name != "vlc_list_children");
        names.push("libvlc_InternalInit");
        fs::write(&core, pe_image(&names, true)).expect("write");

        let error = check_vlc_core_exports(&core, &pin).expect_err("two functions are missing");

        assert!(error.contains("var_GetChecked, vlc_list_children"), "{error}");
        assert!(
            error.contains("x86_64") && error.contains("3.0.24"),
            "names the pin: {error}"
        );
        assert!(error.contains("D-047"), "{error}");

        // Every function exported: accepted. One short of that: refused.
        fs::write(&core, pe_image(&VLC_CORE_SYMBOLS, false)).expect("write");
        check_vlc_core_exports(&core, &pin).expect("all of them are there");
        fs::write(&core, pe_image(&VLC_CORE_SYMBOLS[..VLC_CORE_SYMBOLS.len() - 1], false)).expect("write");
        let error = check_vlc_core_exports(&core, &pin).expect_err("the last one is missing");
        assert!(error.contains("vlc_list_release"), "{error}");
    }

    #[test]
    #[ignore = "reads the libVLC fetched with cargo xtask fetch-engines --engine libvlc --arch all"]
    fn every_fetched_libvlccore_exports_the_functions_the_player_calls() {
        let pins = parse_manifest(MANIFEST).expect("manifest parses");
        let mut checked = 0;
        for pin in pins.iter().filter(|pin| pin.is_libvlc() && pin.os() == "windows") {
            let core = vlc_cache_dir(pin, &crate::target_dir())
                .join("dist")
                .join("libvlccore.dll");
            if core.is_file() {
                check_vlc_core_exports(&core, pin).expect("the pinned libvlccore exports them");
                checked += 1;
            }
        }
        assert!(checked > 0, "no libVLC was fetched");
    }

    fn mac_vlc_pin(arch: &str) -> Pin {
        parse_manifest(MANIFEST)
            .expect("manifest parses")
            .into_iter()
            .find(|p| p.is_libvlc() && p.os() == "macos" && p.arch == arch)
            .expect("a macos libvlc pin")
    }

    #[test]
    fn the_committed_manifest_pins_libvlc_for_three_macos_flavors() {
        let all = parse_manifest(MANIFEST).expect("manifest parses");
        let pins: Vec<&Pin> = all.iter().filter(|p| p.is_libvlc() && p.os() == "macos").collect();
        let rows: Vec<(&str, &str, u64)> = pins
            .iter()
            .map(|p| (p.arch.as_str(), p.sha256.as_str(), p.size))
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "universal",
                    "2c8e89f7f42e53c2fb0e87b6dfa39b49f1364b25080aaa2e476ac74c0d7beb3c",
                    99_312_422
                ),
                (
                    "aarch64",
                    "64a89d93cdd30b0e97131743e246373db82d6826ea882d265d46d74b136da2b7",
                    56_960_605
                ),
                (
                    "x86_64",
                    "1ef6c903e2dc026d4e58ddf7b2a9ed0eb6f8caf80a9a9f46f96490340b962707",
                    63_465_193
                ),
            ]
        );
        for (pin, flavor) in pins.iter().zip(["universal", "arm64", "intel64"]) {
            assert_eq!(
                pin.url,
                format!("https://download.videolan.org/vlc/3.0.24/macosx/vlc-3.0.24-{flavor}.dmg")
            );
            assert_eq!(pin.version.as_deref(), Some("3.0.24"));
            assert_eq!(pin.layout.as_deref(), Some("dmg"));
            assert_eq!(pin.license, "GPL-2.0-or-later");
            assert_eq!(pin.vlc_libraries(), &["libvlc.dylib", "libvlccore.dylib"]);
            // A folder of its own: both systems name an architecture alike.
            let target = Path::new("target");
            assert_eq!(
                archive_path(pin, target),
                target
                    .join("engines")
                    .join("vlc-macos")
                    .join(&pin.arch)
                    .join(format!("vlc-3.0.24-{flavor}.dmg"))
            );
        }
        let first = all.iter().find(|p| p.is_libvlc()).expect("a libvlc row");
        assert_eq!(first.os(), "windows");
        // A Mac takes its own architecture by default; the universal one is asked for.
        assert_eq!(
            selected(&all, &["--engine", "libvlc"], MAC_ARM),
            Ok(vec![row("libvlc", "macos", "aarch64")])
        );
        assert_eq!(
            selected(&all, &["--engine", "libvlc", "--arch", "universal"], MAC_ARM),
            Ok(vec![row("libvlc", "macos", "universal")])
        );
    }

    /// An image tool whose "mounted image" is a small `VLC.app` with the core library given; it records the verbs.
    struct FakeImage {
        core: Vec<u8>,
        verbs: std::cell::RefCell<Vec<String>>,
    }

    impl FakeImage {
        fn new(core: Vec<u8>) -> Self {
            Self {
                core,
                verbs: std::cell::RefCell::default(),
            }
        }
    }

    impl engines_mac::ImageTool for FakeImage {
        fn run(&self, args: &[std::ffi::OsString]) -> Result<(), String> {
            let verb = args[0].to_string_lossy().into_owned();
            self.verbs.borrow_mut().push(verb.clone());
            if verb == "attach" {
                let mount = PathBuf::from(&args[args.len() - 2]);
                let app = mount.join("VLC.app").join("Contents").join("MacOS");
                for (file, content) in [
                    ("lib/libvlc.dylib", b"libvlc".as_slice()),
                    ("lib/libvlccore.dylib", &self.core),
                    ("plugins/libmp4_plugin.dylib", b"mp4"),
                    ("include/vlc/vlc.h", b"header"),
                ] {
                    let path = file.split('/').fold(app.clone(), |path, part| path.join(part));
                    fs::create_dir_all(path.parent().expect("a parent")).expect("create");
                    fs::write(path, content).expect("write");
                }
            } else {
                let mount = PathBuf::from(args.last().expect("the mount point"));
                fs::remove_dir_all(mount.join("VLC.app")).expect("unmount");
            }
            Ok(())
        }

        fn pause(&self, _: std::time::Duration) {
            panic!("nothing is busy here");
        }
    }

    /// A little-endian 64-bit library of `arch` that exports these names.
    fn mach_o_library(arch: Arch, exports: &[&str]) -> Vec<u8> {
        let cpu: u32 = if arch == Arch::Arm64 { 0x0100_000c } else { 0x0100_0007 };
        let mut strings = vec![0_u8];
        let mut entries = Vec::new();
        for name in exports {
            entries.extend((strings.len() as u32).to_le_bytes());
            entries.extend([0x0f, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            strings.extend(format!("_{name}\0").into_bytes());
        }
        let symbols_at = 32 + 24;
        let strings_at = symbols_at + entries.len() as u32;
        let header = [0xfeed_facf, cpu, 0, 6, 1, 24, 0, 0];
        let command = [
            2,
            24,
            symbols_at,
            exports.len() as u32,
            strings_at,
            strings.len() as u32,
        ];
        let mut image: Vec<u8> = header.into_iter().chain(command).flat_map(u32::to_le_bytes).collect();
        image.extend(entries);
        image.extend(strings);
        image
    }

    /// A fat file of an x86_64 and an arm64 slice.
    fn universal_library(intel: &[u8], arm: &[u8]) -> Vec<u8> {
        let intel_at = 4096_u32;
        let arm_at = intel_at + 4096;
        let header = [
            0xcafe_babe,
            2,
            0x0100_0007,
            3,
            intel_at,
            intel.len() as u32,
            12,
            0x0100_000c,
            0,
            arm_at,
            arm.len() as u32,
            14,
        ];
        let mut image: Vec<u8> = header.into_iter().flat_map(u32::to_be_bytes).collect();
        image.resize(intel_at as usize, 0);
        image.extend(intel);
        image.resize(arm_at as usize, 0);
        image.extend(arm);
        image
    }

    /// A stand-in for a dmg and the pin that names its bytes.
    fn fake_dmg(folder: &Path, arch: &str) -> (PathBuf, Pin) {
        let path = folder.join("download.dmg");
        fs::write(&path, b"a disk image").expect("write");
        let mut pin = mac_vlc_pin(arch);
        pin.sha256 = sha_hex(b"a disk image");
        pin.size = 12;
        (path, pin)
    }

    #[test]
    fn a_dmg_is_verified_and_not_opened_off_macos() {
        let scratch = Scratch::new("dmg-elsewhere");
        let target = scratch.0.join("target");
        let (from, pin) = fake_dmg(&scratch.0, "aarch64");
        let tool = FakeImage::new(Vec::new());

        fetch_libvlc_dmg(&pin, Some(&from), &target, WINDOWS_X64, &tool).expect("verified");
        // A second run takes the cached archive: there is nothing to download from.
        fetch_libvlc_dmg(&pin, None, &target, WINDOWS_X64, &tool).expect("still verified");

        assert!(tool.verbs.borrow().is_empty(), "no image command off macOS");
        let cache = target.join("engines").join("vlc-macos").join("aarch64");
        assert!(cache.join("vlc-3.0.24-arm64.dmg").is_file());
        assert!(!cache.join("dist").exists() && !cache.join(MARKER).exists());
        assert!(!target.join("debug").exists(), "nothing is placed");

        let mut other = pin.clone();
        other.sha256 = "0".repeat(64);
        let error = fetch_libvlc_dmg(&other, Some(&from), &target, WINDOWS_X64, &tool).expect_err("another hash");
        assert!(error.contains("sha256 mismatch"), "{error}");
        assert!(!cache.join("vlc-3.0.24-arm64.dmg").exists(), "the bad file is deleted");
        assert!(tool.verbs.borrow().is_empty());
    }

    #[test]
    fn a_macos_core_without_a_player_function_is_refused_with_its_name() {
        let scratch = Scratch::new("dmg-core");
        let target = scratch.0.join("target");
        let (from, pin) = fake_dmg(&scratch.0, "aarch64");
        let mut short: Vec<&str> = VLC_CORE_SYMBOLS.to_vec();
        short.retain(|name| *name != "var_GetChecked");
        let cache = vlc_cache_dir(&pin, &target);
        let placed = target.join("debug").join("vlc");

        let tool = FakeImage::new(mach_o_library(Arch::Arm64, &short));
        let error = fetch_libvlc_dmg(&pin, Some(&from), &target, MAC_ARM, &tool).expect_err("one is missing");
        assert!(error.contains("var_GetChecked"), "{error}");
        assert!(
            error.contains("aarch64") && error.contains("3.0.24") && error.contains("in its arm64 code"),
            "names the pin and the slice: {error}"
        );
        assert!(error.contains("D-047"), "{error}");
        assert!(!placed.exists(), "nothing is placed");
        assert_eq!(*tool.verbs.borrow(), ["attach", "detach"]);

        // Each slice of a universal core is asked, not only the first.
        let (_, universal) = fake_dmg(&scratch.0, "universal");
        let core = scratch.0.join("universal.dylib");
        let whole = mach_o_library(Arch::X64, &VLC_CORE_SYMBOLS);
        fs::write(&core, universal_library(&whole, &mach_o_library(Arch::Arm64, &short))).expect("write");
        let error = check_macos_core_exports(&core, &universal).expect_err("the arm64 slice lacks one");
        assert!(error.contains("in its arm64 code"), "{error}");
        fs::write(
            &core,
            universal_library(&whole, &mach_o_library(Arch::Arm64, &VLC_CORE_SYMBOLS)),
        )
        .expect("write");
        check_macos_core_exports(&core, &universal).expect("both slices export all of them");

        // With every function the image is taken, placed as `vlc/` and not opened a second time.
        let tool = FakeImage::new(mach_o_library(Arch::Arm64, &VLC_CORE_SYMBOLS));
        fs::remove_file(cache.join(MARKER)).expect("the refused dist left its marker");
        fetch_libvlc_dmg(&pin, Some(&from), &target, MAC_ARM, &tool).expect("accepted");
        assert!(vlc_folder_complete(&cache.join("dist"), pin.vlc_libraries()));
        assert!(vlc_folder_complete(&placed, pin.vlc_libraries()));
        assert!(placed.join("plugins").join("libmp4_plugin.dylib").is_file());
        assert!(!placed.join("include").exists(), "headers are not placed");
        assert!(cache.join("include").join("vlc").join("vlc.h").is_file());
        fetch_libvlc_dmg(&pin, Some(&from), &target, MAC_ARM, &tool).expect("up to date");
        assert_eq!(*tool.verbs.borrow(), ["attach", "detach"]);
    }

    /// A macOS libmpv row of two dylibs, as one `[[engine]]` table.
    const MACOS_ROW: &str = r#"
[[engine]]
name = "libmpv"
os = "macos"
arch = "universal"
url = "https://example.invalid/libmpv-macos-universal.7z"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
size = 1
layout = "dylibs"
file = "libmpv.2.dylib"
files = 2
mpv_version = "v0.42.0"
snapshot = "2026-11-13"
source = "https://example.invalid/filelist.txt"
license = "GPL-3.0-or-later"
"#;

    fn macos_pin(arch: &str) -> Pin {
        let row = MACOS_ROW.replacen("arch = \"universal\"", &format!("arch = \"{arch}\""), 1);
        parse_manifest(&row).expect("a macos row").remove(0)
    }

    /// The commit mediaremote-adapter v0.9.1 is pinned by (06-CONTEXT D-43).
    const READER_COMMIT: &str = "ca788dc4375c50433e64c7891a8002eda2018a3d";

    /// The manifest with `from` replaced once inside the row of the now playing reader.
    fn reader_row_with(from: &str, to: &str) -> String {
        let at = MANIFEST
            .find("name = \"mediaremote-adapter\"")
            .expect("the reader is pinned");
        let (head, tail) = MANIFEST.split_at(at);
        assert!(tail.contains(from), "the row has {from}");
        format!("{head}{}", tail.replacen(from, to, 1))
    }

    #[test]
    fn the_media_reader_is_pinned_by_commit_and_hash() {
        let all = parse_manifest(MANIFEST).expect("manifest parses");
        let rows: Vec<&Pin> = all.iter().filter(|p| p.name == "mediaremote-adapter").collect();
        let [pin] = rows[..] else {
            panic!("one row for the reader, not {}", rows.len())
        };
        assert_eq!((pin.os(), pin.arch.as_str()), ("macos", "universal"));
        assert_eq!(
            pin.url,
            format!("https://codeload.github.com/ungive/mediaremote-adapter/tar.gz/{READER_COMMIT}")
        );
        assert_eq!(
            pin.sha256,
            "bccf5d8b06592c55385f804e9a55b36d45feffdc801f7e4733f40a9e571d3e26"
        );
        assert_eq!(pin.size, 39_560);
        assert_eq!(pin.layout.as_deref(), Some("source"));
        assert_eq!(text(&pin.upstream_repo), "ungive/mediaremote-adapter");
        assert_eq!(text(&pin.upstream_tag), "v0.9.1");
        assert_eq!(text(&pin.upstream_commit), READER_COMMIT);
        assert_eq!(pin.license, "BSD-3-Clause");

        for (from, to, refusal) in [
            ("\nupstream_commit = ", "\nx_upstream_commit = ", "upstream_commit"),
            ("\nupstream_tag = ", "\nx_upstream_tag = ", "upstream_tag"),
            ("layout = \"source\"", "layout = \"tree\"", "layout must be \"source\""),
            ("arch = \"universal\"", "arch = \"aarch64\"", "arch must be universal"),
            ("os = \"macos\"", "os = \"windows\"", "os must be \"macos\""),
            ("https://", "http://", "https URL"),
            (
                "upstream_commit = \"ca788dc4",
                "upstream_commit = \"0000dead",
                "url must end in the commit",
            ),
        ] {
            let error = parse_manifest(&reader_row_with(from, to))
                .map(|pins| pins.len())
                .expect_err(to);
            assert!(error.contains(refusal), "{to}: {error}");
        }

        // The address ends in the commit alone, so the file is given its ending here.
        assert_eq!(
            archive_path(pin, Path::new("target")),
            Path::new("target")
                .join("engines")
                .join("mediaremote-adapter")
                .join(format!("{READER_COMMIT}.tar.gz"))
        );
    }

    #[test]
    fn every_mac_gets_the_one_universal_reader() {
        let pins = parse_manifest(MANIFEST).expect("manifest parses");
        let intel = Host {
            os: Some("macos"),
            arch: Some("x86_64"),
        };
        let reader = row("mediaremote-adapter", "macos", "universal");
        for (host, arch) in [(MAC_ARM, "aarch64"), (intel, "x86_64")] {
            // Without --arch: the other engines as before, the reader with them.
            assert_eq!(
                selected(&pins, &[], host),
                Ok(vec![
                    row("libmpv", "macos", arch),
                    row("cef", "macos", arch),
                    row("libvlc", "macos", arch),
                    reader.clone(),
                ])
            );
            assert_eq!(
                selected(&pins, &["--engine", "mediaremote-adapter"], host),
                Ok(vec![reader.clone()])
            );
        }
        for arch in ["all", "universal", "aarch64", "x86_64"] {
            assert_eq!(
                selected(&pins, &["--engine", "mediaremote-adapter", "--arch", arch], MAC_ARM),
                Ok(vec![reader.clone()]),
                "{arch}"
            );
        }
        // A Windows host asks for it only by naming macOS.
        let windows = selected(&pins, &[], WINDOWS_X64).expect("the Windows engines");
        assert!(!windows.contains(&reader), "{windows:?}");
        assert!(
            selected(&pins, &["--os", "macos"], WINDOWS_X64)
                .expect("the macOS rows of this processor")
                .contains(&reader)
        );
        assert_eq!(
            selected(&pins, &["--engine", "mediaremote-adapter"], WINDOWS_X64),
            Err("no windows pin for engine 'mediaremote-adapter' and arch 'x86_64'".to_owned())
        );
        // A processor no Mac has picks nothing.
        assert!(selected(&pins, &["--os", "macos", "--arch", "riscv"], WINDOWS_X64).is_err());
    }

    /// The Windows rows of the committed manifest and one macOS libmpv row per flavor.
    fn pins_of_both_systems() -> Vec<Pin> {
        let mut pins = parse_manifest(MANIFEST).expect("manifest parses");
        pins.retain(|pin| pin.os() == "windows");
        pins.extend(MACOS_ARCHES.map(macos_pin));
        pins
    }

    fn selected(pins: &[Pin], args: &[&str], host: Host) -> Result<Vec<(String, String, String)>, String> {
        let options = parse_args(&strings(args))?;
        Ok(select(pins, &options, host)?
            .iter()
            .map(|pin| (pin.name.clone(), pin.os().to_owned(), pin.arch.clone()))
            .collect())
    }

    fn row(name: &str, os: &str, arch: &str) -> (String, String, String) {
        (name.to_owned(), os.to_owned(), arch.to_owned())
    }

    #[test]
    fn a_macos_host_never_picks_a_windows_row() {
        let pins = pins_of_both_systems();
        // aarch64 and x86_64 have Windows rows too: none of them is chosen.
        assert_eq!(
            selected(&pins, &[], MAC_ARM),
            Ok(vec![row("libmpv", "macos", "aarch64")])
        );
        let intel = Host {
            os: Some("macos"),
            arch: Some("x86_64"),
        };
        assert_eq!(selected(&pins, &[], intel), Ok(vec![row("libmpv", "macos", "x86_64")]));
        assert_eq!(
            selected(&pins, &["--arch", "all"], MAC_ARM),
            Ok(MACOS_ARCHES.map(|arch| row("libmpv", "macos", arch)).to_vec())
        );
        assert_eq!(
            selected(&pins, &["--engine", "cef"], MAC_ARM),
            Err("no macos pin for engine 'cef' and arch 'aarch64'".to_owned())
        );

        // A Windows pin asked for by name on a Mac is never placed, not even into a folder of its target triple.
        let scratch = Scratch::new("mac-places-no-windows");
        fs::create_dir_all(scratch.0.join("aarch64-pc-windows-msvc").join("debug")).expect("create");
        assert!(destinations(&scratch.0, "windows", "aarch64", MAC_ARM).is_empty());
    }

    #[test]
    fn a_windows_host_defaults_to_windows_rows() {
        let pins = pins_of_both_systems();
        assert_eq!(
            selected(&pins, &[], WINDOWS_X64),
            Ok(["libmpv", "cef", "libvlc"]
                .map(|name| row(name, "windows", "x86_64"))
                .to_vec())
        );
        assert_eq!(
            selected(&pins, &["--os", "macos", "--arch", "universal"], WINDOWS_X64),
            Ok(vec![row("libmpv", "macos", "universal")])
        );
        assert_eq!(
            selected(&pins, &["--os", "linux"], WINDOWS_X64),
            Err("unknown os 'linux'; use windows or macos".to_owned())
        );

        // Asked for with --os, a macOS pin is only fetched: nothing is placed on a Windows machine.
        let scratch = Scratch::new("windows-places-no-macos");
        fs::create_dir_all(scratch.0.join("x86_64-apple-darwin").join("debug")).expect("create");
        for arch in MACOS_ARCHES {
            assert!(
                destinations(&scratch.0, "macos", arch, WINDOWS_X64).is_empty(),
                "{arch}"
            );
        }
        assert_eq!(os_for("windows"), Some("windows"));
        assert_eq!(os_for("macos"), Some("macos"));
        assert_eq!(os_for("linux"), None);
    }

    #[test]
    fn a_macos_row_needs_its_dylibs_fields() {
        let refusal = |row: &str| parse_manifest(row).map(|pins| pins.len());
        let libmpv = |what: &str| Err(format!("engines.toml: libmpv macos universal: {what}"));
        let without = |key: &str| {
            let needle = format!("\n{key} = ");
            assert!(MACOS_ROW.contains(&needle), "the row has {key}");
            MACOS_ROW.replacen(&needle, &format!("\nx_{key} = "), 1)
        };
        let with = |from: &str, to: &str| {
            assert!(MACOS_ROW.contains(from), "the row has {from}");
            MACOS_ROW.replacen(from, to, 1)
        };

        assert_eq!(refusal(MACOS_ROW), Ok(1));
        assert_eq!(refusal(&without("layout")), libmpv("layout must be \"dylibs\""));
        assert_eq!(
            refusal(&without("file")),
            libmpv("file must be a plain name ending in .dylib")
        );
        assert_eq!(refusal(&without("mpv_version")), libmpv("mpv_version is required"));
        assert_eq!(
            refusal(&without("snapshot")),
            libmpv("snapshot must be a date (YYYY-MM-DD)")
        );
        assert_eq!(refusal(&without("source")), libmpv("source must be an https URL"));
        assert_eq!(refusal(&without("files")), libmpv("files must be the number of dylibs"));
        assert_eq!(
            refusal(&with("files = 2", "files = 0")),
            libmpv("files must be the number of dylibs")
        );
        assert_eq!(
            refusal(&with("universal.7z\"", "universal.zip\"")),
            libmpv("url must name a .7z archive")
        );
        assert_eq!(
            refusal(&with("\"libmpv.2.dylib\"", "\"../libmpv.2.dylib\"")),
            libmpv("file must be a plain name ending in .dylib")
        );
        assert_eq!(
            refusal(&with("\"2026-11-13\"", "\"13.11.2026\"")),
            libmpv("snapshot must be a date (YYYY-MM-DD)")
        );
        assert_eq!(
            refusal(&with("source = \"https://", "source = \"http://")),
            libmpv("source must be an https URL")
        );
        assert_eq!(
            refusal(&with("name = \"libmpv\"", "name = \"cef\"")),
            Err("engines.toml: cef macos universal: arch must be aarch64 or x86_64".to_owned())
        );
        let cef = with("name = \"libmpv\"", "name = \"cef\"").replacen("arch = \"universal\"", "arch = \"aarch64\"", 1);
        assert_eq!(
            refusal(&cef),
            Err("engines.toml: cef macos aarch64: version is required".to_owned())
        );
        assert_eq!(
            refusal(&with("name = \"libmpv\"", "name = \"libvlc\"")),
            Err("engines.toml: libvlc macos universal: version is required".to_owned())
        );
        let libvlc =
            with("name = \"libmpv\"", "name = \"libvlc\"").replacen("size = 1", "size = 1\nversion = \"3.0.24\"", 1);
        assert_eq!(
            refusal(&libvlc),
            Err("engines.toml: libvlc macos universal: layout must be \"dmg\"".to_owned())
        );
        let libvlc = libvlc.replacen("layout = \"dylibs\"", "layout = \"dmg\"", 1);
        assert_eq!(
            refusal(&libvlc),
            Err("engines.toml: libvlc macos universal: url must name a .dmg archive".to_owned())
        );
        assert_eq!(
            refusal(&with("os = \"macos\"", "os = \"linux\"")),
            Err("engines.toml: unknown os 'linux'".to_owned())
        );
        // universal is a macOS flavor only, and i686 a Windows one.
        assert_eq!(
            refusal(&with("os = \"macos\"", "os = \"windows\"")),
            Err("engines.toml: unknown arch 'universal'".to_owned())
        );
        assert_eq!(
            refusal(&with("arch = \"universal\"", "arch = \"i686\"")),
            Err("engines.toml: unknown arch 'i686'".to_owned())
        );
        assert_eq!(
            refusal(&format!("{MACOS_ROW}{MACOS_ROW}")),
            Err("engines.toml: libmpv macos arch 'universal' is pinned twice".to_owned())
        );
        // One row per OS for one architecture is fine.
        let both = [macos_pin("x86_64"), test_pin("x86_64")].map(|pin| pin.os().to_owned());
        assert_eq!(both, ["macos", "windows"]);
    }

    fn sha_hex(data: &[u8]) -> String {
        Sha256::digest(data).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// A `MANIFEST.sha256` of the given (name, bytes) dylibs.
    fn dylib_list(dylibs: &[(&str, &[u8])]) -> String {
        dylibs
            .iter()
            .map(|(name, data)| format!("{}  {name}\n", sha_hex(data)))
            .collect()
    }

    const DYLIBS: [(&str, &[u8]); 2] = [("libass.9.dylib", b"ass"), ("libmpv.2.dylib", b"mpv")];

    /// A 7z of the given flat files, built from a folder.
    fn dylibs_archive(folder: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let content = folder.join("content");
        let _ = fs::remove_dir_all(&content);
        fs::create_dir_all(&content).expect("create");
        for (name, data) in files {
            let path = content.join(name);
            fs::create_dir_all(path.parent().expect("parent")).expect("create");
            fs::write(&path, data).expect("write");
        }
        let archive = folder.join("dylibs.7z");
        sevenz_rust2::compress_to_path(&content, &archive).expect("build fixture archive");
        archive
    }

    /// A 7z whose entries are written one by one, for names and kinds no folder can hold.
    fn written_archive(folder: &Path, entries: Vec<(sevenz_rust2::ArchiveEntry, &[u8])>) -> PathBuf {
        let archive = folder.join("written.7z");
        let mut writer = sevenz_rust2::ArchiveWriter::create(&archive).expect("create archive");
        for (entry, data) in entries {
            let data = (!entry.is_directory).then_some(data);
            writer.push_archive_entry(entry, data).expect("add entry");
        }
        writer.finish().expect("finish archive");
        archive
    }

    /// The good archive's files: two dylibs, their manifest and the two texts.
    fn good_dylib_files(list: &str) -> Vec<(&str, &[u8])> {
        let mut files = DYLIBS.to_vec();
        files.extend([
            (DYLIB_MANIFEST, list.as_bytes()),
            ("LICENSES.md", b"licenses".as_slice()),
            ("SOURCE.txt", b"source".as_slice()),
        ]);
        files
    }

    #[test]
    fn a_dylibs_archive_is_extracted_and_every_file_is_checked_against_its_manifest() {
        let scratch = Scratch::in_target("dylibs-good");
        let list = dylib_list(&DYLIBS);
        let archive = dylibs_archive(&scratch.0, &good_dylib_files(&list));
        let dist = scratch.0.join("dist");
        fs::create_dir_all(&dist).expect("an older dist");
        fs::write(dist.join("libold.dylib"), b"old").expect("write");

        extract_dylibs(&archive, &macos_pin("universal"), &dist).expect("extracts");

        for (name, data) in DYLIBS {
            assert_eq!(fs::read(dist.join(name)).expect("dylib"), data, "{name}");
        }
        assert_eq!(fs::read_to_string(dist.join(DYLIB_MANIFEST)).expect("manifest"), list);
        assert!(dist.join("LICENSES.md").is_file() && dist.join("SOURCE.txt").is_file());
        assert!(!dist.join("libold.dylib").exists(), "the older set is replaced whole");
        assert!(!dist.with_file_name("dist.new").exists());
    }

    #[test]
    fn a_dylibs_archive_with_a_changed_file_or_an_unsafe_name_is_refused() {
        let scratch = Scratch::in_target("dylibs-refused");
        let dist = scratch.0.join("dist");
        fs::create_dir_all(&dist).expect("an older dist");
        fs::write(dist.join("keep"), b"kept").expect("write");
        let pin = macos_pin("universal");
        let refused = |archive: &Path, expected: &str| {
            let error = extract_dylibs(archive, &pin, &dist).expect_err(expected);
            assert_eq!(error, format!("{}{expected}", archive.display()));
            assert_eq!(fs::read(dist.join("keep")).expect("untouched"), b"kept", "{expected}");
            assert_eq!(fs::read_dir(&dist).expect("dist").count(), 1, "{expected}");
            assert!(!dist.with_file_name("dist.new").exists(), "{expected}");
        };
        let good = dylib_list(&DYLIBS);

        // One byte of one dylib.
        let mut files = good_dylib_files(&good);
        files[0].1 = b"asT";
        refused(
            &dylibs_archive(&scratch.0, &files),
            &format!(
                ": sha256 mismatch for libass.9.dylib: expected {}, got {}",
                sha_hex(b"ass"),
                sha_hex(b"asT")
            ),
        );
        // A dylib the manifest lists is absent; one it does not list is there.
        let mut files = good_dylib_files(&good);
        files.remove(0);
        refused(
            &dylibs_archive(&scratch.0, &files),
            ": libass.9.dylib is listed in MANIFEST.sha256 but not in the archive",
        );
        let mut files = good_dylib_files(&good);
        files.push(("libextra.dylib", b"extra"));
        refused(
            &dylibs_archive(&scratch.0, &files),
            ": libextra.dylib is in the archive but not listed in MANIFEST.sha256",
        );
        // The manifest itself: too short for the pin, without the pin's file, a bad line, a name twice.
        for (list, expected) in [
            (
                dylib_list(&DYLIBS[1..]),
                ": MANIFEST.sha256 lists 1 dylibs, the pin says 2".to_owned(),
            ),
            (
                dylib_list(&[DYLIBS[0], ("libz.dylib", b"z")]),
                ": MANIFEST.sha256 does not list libmpv.2.dylib".to_owned(),
            ),
            (
                format!("{good}{}  ../libx.dylib\n", sha_hex(b"x")),
                ": MANIFEST.sha256 line 3 is not '<sha256>  <name>.dylib'".to_owned(),
            ),
            (
                format!("{good}{good}"),
                ": MANIFEST.sha256 lists libass.9.dylib twice".to_owned(),
            ),
        ] {
            refused(&dylibs_archive(&scratch.0, &good_dylib_files(&list)), &expected);
        }

        // A folder in the archive.
        let mut files = good_dylib_files(&good);
        files.push(("plugins/libx.dylib", b"x"));
        let other = "is not a dylib, the manifest or a license text with a plain name";
        refused(
            &dylibs_archive(&scratch.0, &files),
            &format!(": entry 'plugins/libx.dylib' {other}"),
        );

        // Names and kinds no folder can hold.
        let file = sevenz_rust2::ArchiveEntry::new_file;
        for name in [
            "plugins/libx.dylib",
            "../libx.dylib",
            "..\\libx.dylib",
            "/libx.dylib",
            "C:libx.dylib",
            "..",
            "readme.txt",
        ] {
            refused(
                &written_archive(&scratch.0, vec![(file(name), b"x")]),
                &format!(": entry '{name}' {other}"),
            );
        }
        // A Unix symbolic link: the mode in the upper bits of the attributes.
        let mut link = file("libx.dylib");
        link.has_windows_attributes = true;
        link.windows_attributes = 0x8000 | (0o120_777 << 16);
        refused(
            &written_archive(&scratch.0, vec![(link, b"libmpv.2.dylib")]),
            ": entry 'libx.dylib' is a link or a special file",
        );
        refused(
            &written_archive(
                &scratch.0,
                vec![(sevenz_rust2::ArchiveEntry::new_directory("libx.dylib"), b"")],
            ),
            ": entry 'libx.dylib' is not a file with content",
        );
        refused(
            &written_archive(&scratch.0, vec![(file("libx.dylib"), b"x"), (file("LIBX.dylib"), b"y")]),
            " holds two entries named LIBX.dylib",
        );
    }

    #[test]
    fn the_macos_dylibs_are_placed_whole_in_an_mpv_folder_beside_the_executables() {
        let scratch = Scratch::in_target("dylibs-placed");
        let target = scratch.0.join("target");
        let list = dylib_list(&DYLIBS);
        let archive = dylibs_archive(&scratch.0, &good_dylib_files(&list));
        let pinned = |arch: &str| {
            let mut pin = macos_pin(arch);
            pin.sha256 = file_sha256(&archive).expect("hash");
            pin.size = fs::metadata(&archive).expect("size").len();
            pin
        };
        for folder in ["release", "aarch64-apple-darwin/debug", "x86_64-apple-darwin/debug"] {
            fs::create_dir_all(target.join(folder)).expect("create");
        }
        let placed = |folder: &str| -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(target.join(folder).join("mpv"))
                .map(|entries| {
                    entries
                        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        };
        let both = ["libass.9.dylib", "libmpv.2.dylib"];

        // On Windows the set is fetched and checked, and placed nowhere.
        fetch_libmpv_dylibs(&pinned("aarch64"), Some(&archive), &target, WINDOWS_X64).expect("fetches");
        let dist = target.join("engines").join("mpv-macos").join("aarch64").join("dist");
        assert!(dist.join("libmpv.2.dylib").is_file());
        assert!(!target.join("debug").exists() && placed("release").is_empty());

        fetch_libmpv_dylibs(&pinned("aarch64"), None, &target, MAC_ARM).expect("places");
        for folder in ["debug", "release", "aarch64-apple-darwin/debug"] {
            assert_eq!(placed(folder), both, "{folder}");
            assert!(!target.join(folder).join("mpv.new").exists(), "{folder}");
        }
        assert!(placed("x86_64-apple-darwin/debug").is_empty());

        // A folder with the same dylibs is left alone; one that differs is replaced whole.
        let debug = target.join("debug").join("mpv");
        fs::write(debug.join("note"), b"survives a run that changes nothing").expect("write");
        fetch_libmpv_dylibs(&pinned("aarch64"), None, &target, MAC_ARM).expect("up to date");
        assert!(debug.join("note").is_file());
        fs::write(debug.join("libass.9.dylib"), b"changed").expect("write");
        fs::write(debug.join("libstale.dylib"), b"stale").expect("write");
        fetch_libmpv_dylibs(&pinned("aarch64"), None, &target, MAC_ARM).expect("replaces");
        assert_eq!(placed("debug"), both);
        assert_eq!(fs::read(debug.join("libass.9.dylib")).expect("dylib"), b"ass");

        // The universal set serves either architecture of a Mac; it has no target triple of its own.
        let universal = Scratch::in_target("dylibs-universal");
        fs::create_dir_all(universal.0.join("aarch64-apple-darwin").join("debug")).expect("create");
        assert_eq!(
            destinations(&universal.0, "macos", "universal", MAC_ARM),
            [universal.0.join("debug")]
        );
    }

    #[test]
    fn the_windows_libmpv_rows_also_extract_the_render_headers() {
        let pins = parse_manifest(MANIFEST).expect("manifest parses");
        for pin in pins.iter().filter(|p| p.name == "libmpv" && p.os() == "windows") {
            assert_eq!(
                pin.render_headers(),
                ["include/mpv/render.h", "include/mpv/render_gl.h"],
                "{}",
                pin.arch
            );
        }

        let scratch = Scratch::in_target("render-headers");
        let files: [(&str, &[u8]); 4] = [
            ("libmpv-2.dll", b"dll"),
            ("include/mpv/client.h", b"client"),
            ("include/mpv/render.h", b"render"),
            ("include/mpv/render_gl.h", b"render gl"),
        ];
        let archive = dylibs_archive(&scratch.0, &files);
        let mut pin = test_pin("x86_64");
        pin.sha256 = file_sha256(&archive).expect("hash");
        pin.size = fs::metadata(&archive).expect("size").len();

        // A cache of an older run: verified, with the DLL and client.h only.
        let target = scratch.0.join("target");
        let cache = target.join("engines").join("x86_64");
        fs::create_dir_all(cache.join("include").join("mpv")).expect("create");
        fs::write(cache.join(MARKER), &pin.sha256).expect("write");
        fs::write(cache.join("libmpv-2.dll"), b"dll").expect("write");
        fs::write(cache.join("include").join("mpv").join("client.h"), b"client").expect("write");
        let no_placement = Host {
            os: Some("windows"),
            arch: None,
        };

        fetch_libmpv(&pin, Some(&archive), &target, no_placement).expect("extracted again");

        for (name, data) in files {
            assert_eq!(fs::read(cache.join(name)).expect("extracted"), data, "{name}");
        }

        let short = dylibs_archive(&scratch.0, &files[..3]);
        let error = extract_pinned(&short, &pin, &scratch.0.join("out")).expect_err("no render_gl.h");
        assert_eq!(
            error,
            format!("{} has no entry named include/mpv/render_gl.h", short.display())
        );
    }
}

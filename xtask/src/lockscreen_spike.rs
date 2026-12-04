//! `cargo xtask lockscreen-spike package`: builds the DESK-10 lock screen spike and lays out the folder the maintainer
//! copies into a virtual machine (05-19, D-16).
//!
//! The spike crate (`exp/LockScreen/Sucrose.LockScreenSpike`) is outside the workspace and has its own
//! `.cargo/config.toml` with the static C runtime. Cargo reads that file from the working directory and its parents, not
//! from the manifest's folder, so the build runs with the spike folder as the working directory; started from the
//! repository root with `--manifest-path` the setting would be ignored and the DLL would need the VC++ runtime inside
//! LogonUI. The package is written to `target/lockscreen-spike/package/`: the DLL, `spike.exe`, the runbook, a test PNG
//! (the theme template image converted with the workspace `image` crate) and `SHA256SUMS.txt`. Nothing is installed or
//! registered here.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sha2::{Digest, Sha256};

/// Result of a step; the error is the message printed to the user.
type Outcome<T> = Result<T, String>;

/// The spike crate, relative to the workspace root.
const SPIKE_DIR: &str = "exp/LockScreen/Sucrose.LockScreenSpike";

/// The runbook, relative to the workspace root.
const RUNBOOK: &str = ".planning/phases/05-m4-product-features/05-19-LOCKSCREEN-RUNBOOK.md";

/// The picture the test PNG is converted from: the committed 1920x1080 theme template image. (The `Thumbnail.jpg` files
/// under `crates/sucrose-core/tests/fixtures/library` are empty placeholders, so they cannot serve.)
const THUMBNAIL: &str = ".images/Template.jpg";

/// The DLL and the installer binary the build produces.
const BUILT_FILES: [&str; 2] = ["sucrose_lockscreen_spike.dll", "spike.exe"];

/// The name of the test picture in the package.
const TEST_PNG: &str = "test-lockscreen.png";

/// Runs the `lockscreen-spike` task.
pub fn run(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("package") => match package() {
            Ok(folder) => {
                println!("lockscreen spike package: {}", folder.display());
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("lockscreen-spike package: {message}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: cargo xtask lockscreen-spike package");
            ExitCode::FAILURE
        }
    }
}

/// The absolute folder of the release build of the spike.
fn build_dir() -> PathBuf {
    crate::target_dir().join("lockscreen-spike-build")
}

/// The absolute folder of the finished package.
fn package_dir() -> PathBuf {
    crate::target_dir().join("lockscreen-spike").join("package")
}

/// Builds the spike and writes the package; returns the package folder.
fn package() -> Outcome<PathBuf> {
    let root = crate::workspace_root();
    let spike = root.join(SPIKE_DIR);
    let out = package_dir();
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|error| format!("cannot empty {}: {error}", out.display()))?;
    }
    fs::create_dir_all(&out).map_err(|error| format!("cannot create {}: {error}", out.display()))?;

    let build = build_dir();
    println!(
        "$ cargo build --release --locked --target-dir {} (in {SPIKE_DIR})",
        build.display()
    );
    let status = Command::new(crate::cargo())
        .args(["build", "--release", "--locked", "--target-dir"])
        .arg(&build)
        .current_dir(&spike)
        .status()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if !status.success() {
        return Err("the spike build failed".to_owned());
    }

    for name in BUILT_FILES {
        copy(&build.join("release").join(name), &out.join(name))?;
    }
    copy(&root.join(RUNBOOK), &out.join(file_name(RUNBOOK)))?;
    write_test_png(&root.join(THUMBNAIL), &out.join(TEST_PNG))?;
    write_sums(&out)?;
    Ok(out)
}

/// The last path segment of a relative path written with slashes.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn copy(from: &Path, to: &Path) -> Outcome<()> {
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|error| format!("cannot copy {} to {}: {error}", from.display(), to.display()))
}

/// Converts the fixture thumbnail to a PNG.
fn write_test_png(from: &Path, to: &Path) -> Outcome<()> {
    let picture = image::open(from).map_err(|error| format!("cannot read {}: {error}", from.display()))?;
    picture
        .save_with_format(to, image::ImageFormat::Png)
        .map_err(|error| format!("cannot write {}: {error}", to.display()))
}

/// The `SHA256SUMS.txt` text for the named files: `<hex>  <name>` per line, sorted by name.
fn sums_text(files: &[(String, Vec<u8>)]) -> String {
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut text = String::new();
    for (name, bytes) in sorted {
        let digest = Sha256::digest(bytes);
        let mut hex = String::with_capacity(64);
        for byte in digest {
            let _ = write!(hex, "{byte:02x}");
        }
        let _ = writeln!(text, "{hex}  {name}");
    }
    text
}

/// Writes `SHA256SUMS.txt` for every file of the package folder.
fn write_sums(folder: &Path) -> Outcome<()> {
    let mut files = Vec::new();
    let entries = fs::read_dir(folder).map_err(|error| format!("cannot read {}: {error}", folder.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        if entry.path().is_file() {
            let bytes =
                fs::read(entry.path()).map_err(|error| format!("cannot read {}: {error}", entry.path().display()))?;
            files.push((entry.file_name().to_string_lossy().into_owned(), bytes));
        }
    }
    let sums = folder.join("SHA256SUMS.txt");
    fs::write(&sums, sums_text(&files)).map_err(|error| format!("cannot write {}: {error}", sums.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sums_are_sorted_and_use_the_sha256sum_layout() {
        let files = vec![("b.txt".to_owned(), b"abc".to_vec()), ("a.txt".to_owned(), Vec::new())];
        let text = sums_text(&files);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  a.txt"
        );
        assert_eq!(
            lines[1],
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  b.txt"
        );
    }

    #[test]
    fn the_build_runs_in_the_spike_folder_so_its_cargo_config_applies() {
        // The package step uses current_dir on the spike crate folder; this guards the constants it relies on.
        assert!(
            crate::workspace_root()
                .join(SPIKE_DIR)
                .join(".cargo")
                .join("config.toml")
                .is_file()
        );
        assert!(crate::workspace_root().join(THUMBNAIL).is_file());
        assert_eq!(file_name(RUNBOOK), "05-19-LOCKSCREEN-RUNBOOK.md");
    }
}

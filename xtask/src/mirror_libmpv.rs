//! `cargo xtask mirror-libmpv-macos --out <dir>`: build the three archives of the macOS libmpv mirror (06-CONTEXT D-39).
//!
//! IINA serves its dylib set from an unversioned `latest` path with no checksum. This task downloads the three flavors,
//! refuses anything that is not the snapshot of [`SNAPSHOT`] (the file names of the committed license inventory, and the
//! SHA256 of the universal `libmpv.2.dylib`), and packs each flavor with a per-file `MANIFEST.sha256`, the inventory and
//! the source offer. The SHA256 of each archive it prints is the pin in `engines.toml`. Nothing is uploaded here.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use crate::fetch_engines::{file_sha256, is_plain_dylib_name};

/// The date of the IINA files this mirror holds (06-CONTEXT D-39).
pub const SNAPSHOT: &str = "2026-11-13";
/// The mpv of that snapshot.
pub const MPV_VERSION: &str = "v0.42.0";
/// The SHA256 of the universal `libmpv.2.dylib` of that snapshot.
pub const UNIVERSAL_LIBMPV_SHA256: &str = "b57204fe0fe0a8c3d0b7da703c5000753023a7896f986f4d9e337abc10c1716a";

/// Where IINA serves the set.
const BASE_URL: &str = "https://iina.io/dylibs/latest";
/// IINA's flavor names and the architecture names of the pins.
const FLAVORS: [(&str, &str); 3] = [("universal", "universal"), ("arm64", "aarch64"), ("x86_64", "x86_64")];
/// The number of files of the set.
const DYLIBS: usize = 48;
/// The most bytes read for a `filelist.txt` and for one dylib.
const FILELIST_CAP: u64 = 64 * 1024;
const DYLIB_CAP: u64 = 64 * 1024 * 1024;
/// The license inventory, which also names the files of the set.
const INVENTORY: &str = include_str!("../licenses/libmpv-macos-licenses.md");
/// The source offer that goes with the set.
const SOURCE_OFFER: &str = include_str!("../licenses/libmpv-macos-source-offer.txt");

/// One finished archive.
struct Archive {
    arch: &'static str,
    name: String,
    sha256: String,
    size: u64,
}

/// `cargo xtask mirror-libmpv-macos --out <dir>`.
pub fn run(args: &[String]) -> ExitCode {
    let result = match args {
        [flag, out] if flag == "--out" => mirror(Path::new(out)),
        _ => Err("usage: cargo xtask mirror-libmpv-macos --out <dir>".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("failed: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Downloads the three flavors into `<out>/download/`, checks them against the snapshot and packs one archive each.
fn mirror(out: &Path) -> Result<(), String> {
    let expected = inventory_names(INVENTORY)?;
    // Every list is checked before the first library is downloaded.
    for (flavor, _) in FLAVORS {
        let folder = create_dir(&out.join("download").join(flavor))?;
        let list = folder.join("filelist.txt");
        download_capped(&format!("{BASE_URL}/{flavor}/filelist.txt"), FILELIST_CAP, &list)?;
        let text = fs::read_to_string(&list).map_err(|e| format!("cannot read {}: {e}", list.display()))?;
        let names = parse_filelist(&text).map_err(|message| format!("{flavor} filelist.txt: {message}"))?;
        check_names(flavor, &names, &expected)?;
    }

    let mut archives = Vec::new();
    for (flavor, arch) in FLAVORS {
        let folder = out.join("download").join(flavor);
        for name in &expected {
            let file = folder.join(name);
            // A finished download is renamed into place, so a file that is there is whole.
            if !file.is_file() {
                download_capped(&format!("{BASE_URL}/{flavor}/{name}"), DYLIB_CAP, &file)?;
            }
        }
        if flavor == "universal" {
            check_universal_libmpv(&file_sha256(&folder.join("libmpv.2.dylib"))?)?;
        }
        let name = format!("libmpv-macos-{arch}-{}.7z", SNAPSHOT.replace('-', ""));
        let path = out.join(&name);
        if pack(&folder, &expected, &path)? {
            println!("{arch}: packed {}", path.display());
        } else {
            println!("{arch}: {} exists and is kept as it is", path.display());
        }
        let size = fs::metadata(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?
            .len();
        let sha256 = file_sha256(&path)?;
        println!("{arch} sha256 {sha256} size {size}");
        archives.push(Archive {
            arch,
            name,
            sha256,
            size,
        });
    }

    let notes = out.join("RELEASE-NOTES.md");
    fs::write(&notes, release_notes(&archives)).map_err(|e| format!("cannot write {}: {e}", notes.display()))?;
    println!("release notes: {}", notes.display());
    Ok(())
}

fn create_dir(path: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    Ok(path.to_path_buf())
}

/// Downloads `url` through the shared client, reading at most `cap` bytes. These files have no pinned size: the archive
/// made of them gets the pin.
fn download_capped(url: &str, cap: u64, dest: &Path) -> Result<(), String> {
    println!("downloading {url}");
    sucrose_http::Client::new(None)
        .download_to(url, dest, cap, &AtomicBool::new(false), &mut |_, _| {})
        .map_err(|e| format!("download of {url} failed: {e}"))?;
    Ok(())
}

/// The file names of the inventory's table: the rows whose first cell is a dylib name.
fn inventory_names(inventory: &str) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    let cells = inventory
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.split_once("` |"));
    for (name, _) in cells {
        if !is_plain_dylib_name(name) {
            return Err(format!("the license inventory names '{name}', which is no dylib name"));
        }
        if !names.insert(name.to_owned()) {
            return Err(format!("the license inventory names {name} twice"));
        }
    }
    if names.len() != DYLIBS {
        return Err(format!(
            "the license inventory names {} dylibs, the set has {DYLIBS}",
            names.len()
        ));
    }
    Ok(names)
}

/// A `filelist.txt`: one plain dylib name per line, each once. Anything else refuses the list.
fn parse_filelist(list: &str) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for line in list.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if !is_plain_dylib_name(line) {
            return Err(format!("'{line}' is not a plain dylib name"));
        }
        if !names.insert(line.to_owned()) {
            return Err(format!("{line} is listed twice"));
        }
    }
    Ok(names)
}

/// Refuses a flavor whose names are not those of the inventory, so the three flavors also hold the same set.
fn check_names(flavor: &str, names: &BTreeSet<String>, expected: &BTreeSet<String>) -> Result<(), String> {
    if names == expected {
        return Ok(());
    }
    let list = |set: Vec<&String>| set.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(", ");
    Err(format!(
        "the {flavor} list holds {} files, the {SNAPSHOT} set has {}; missing: [{}], new: [{}]",
        names.len(),
        expected.len(),
        list(expected.difference(names).collect()),
        list(names.difference(expected).collect())
    ))
}

fn check_universal_libmpv(sha256: &str) -> Result<(), String> {
    if sha256 == UNIVERSAL_LIBMPV_SHA256 {
        return Ok(());
    }
    Err(format!(
        "the IINA snapshot at latest is not the {SNAPSHOT} one (universal libmpv.2.dylib has sha256 {sha256}); D-39 \
         names that snapshot: ask the maintainer"
    ))
}

/// The `MANIFEST.sha256` of the files `names` of `folder`: `<sha256>  <name>` per line, in name order.
fn manifest_text(folder: &Path, names: &BTreeSet<String>) -> Result<String, String> {
    names.iter().try_fold(String::new(), |mut manifest, name| {
        manifest.push_str(&file_sha256(&folder.join(name))?);
        manifest.push_str("  ");
        manifest.push_str(name);
        manifest.push('\n');
        Ok(manifest)
    })
}

/// Packs the dylibs of `folder`, their manifest, the inventory and the source offer into `archive`, flat and in name
/// order. An archive that exists is never written again (its SHA256 may be pinned): returns `false`.
fn pack(folder: &Path, names: &BTreeSet<String>, archive: &Path) -> Result<bool, String> {
    if archive.exists() {
        return Ok(false);
    }
    let manifest = folder.join("MANIFEST.sha256");
    let licenses = folder.join("LICENSES.md");
    let source = folder.join("SOURCE.txt");
    for (path, content) in [
        (&manifest, manifest_text(folder, names)?.as_str()),
        (&licenses, INVENTORY),
        (&source, SOURCE_OFFER),
    ] {
        fs::write(path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }

    let mut files: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    files.extend(["LICENSES.md", "MANIFEST.sha256", "SOURCE.txt"]);
    let mut entries = Vec::new();
    let mut readers = Vec::new();
    for name in files {
        let path = folder.join(name);
        let file = File::open(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        entries.push(sevenz_rust2::ArchiveEntry::new_file(name));
        readers.push(sevenz_rust2::SourceReader::new(file));
    }
    // Written beside its place and renamed, so a broken run leaves no archive that a later run would keep.
    let part = archive.with_extension("7z.part");
    let failed = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", part.display());
    let mut writer = sevenz_rust2::ArchiveWriter::create(&part).map_err(|e| failed(&e))?;
    writer.push_archive_entries(entries, readers).map_err(|e| failed(&e))?;
    writer.finish().map_err(|e| failed(&e))?;
    fs::rename(&part, archive).map_err(|e| format!("cannot move {} into place: {e}", part.display()))?;
    Ok(true)
}

/// The text of the mirror release.
fn release_notes(archives: &[Archive]) -> String {
    let rows: String = archives
        .iter()
        .map(|a| format!("| `{}` | {} | {} | `{}` |\n", a.name, a.arch, a.size, a.sha256))
        .collect();
    format!(
        "This is **not a Sucrose release**. It is a mirror of an engine that Sucrose's build tools download: libmpv for \
         macOS.\n\
         \n\
         The files are the dylib set the [IINA](https://iina.io/) project serves from \
         <{BASE_URL}/>, snapshot of {SNAPSHOT} (mpv {MPV_VERSION} and the libraries it needs, {DYLIBS} files), for the \
         universal, arm64 and x86_64 flavors. They are unchanged. IINA publishes no version or checksum for them, so this \
         release keeps the exact files that `xtask/engines.toml` pins (Sucrose decision D-39, recorded as D-071 in \
         `docs/DECISIONS.md`).\n\
         \n\
         | Archive | Flavor | Bytes | SHA256 |\n\
         |---|---|---|---|\n\
         {rows}\
         \n\
         Each archive holds the {DYLIBS} dylibs, `MANIFEST.sha256` (the SHA256 of every dylib), `LICENSES.md` (the license \
         of every library) and `SOURCE.txt` (the source offer).\n\
         \n\
         ## License and source code\n\
         \n\
         The set includes GPL code and is distributed under the GNU General Public License, version 3 or later. The source \
         is built by IINA's recipes, <https://github.com/iina/deps-buildscripts> at commit \
         `f158f0b43daee2f90e825373b9cef12a0c84b9dd`, which pin every component by version and URL. A copy of the \
         corresponding source can be requested through <https://github.com/Taiizor/Sucrose/issues>; see `SOURCE.txt`.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder of this process, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-mirror-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("a scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_filelist_is_read_into_plain_dylib_names() {
        assert_eq!(
            parse_filelist("libmpv.2.dylib\r\nlibass.9.dylib\n\n"),
            Ok(set(&["libass.9.dylib", "libmpv.2.dylib"]))
        );
        for line in [
            "../libmpv.2.dylib",
            "sub/libmpv.2.dylib",
            "libmpv.2.so",
            "https://example.invalid/libmpv.2.dylib",
            "<html>",
            ".dylib",
        ] {
            assert_eq!(
                parse_filelist(line),
                Err(format!("'{line}' is not a plain dylib name")),
                "{line}"
            );
        }
        assert_eq!(
            parse_filelist("liba.dylib\nliba.dylib\n"),
            Err("liba.dylib is listed twice".to_owned())
        );
    }

    #[test]
    fn a_snapshot_with_another_count_or_other_names_is_refused() {
        let expected = inventory_names(INVENTORY).expect("the committed inventory");
        assert_eq!(check_names("universal", &expected, &expected), Ok(()));

        let mut fewer = expected.clone();
        fewer.remove("libzstd.1.dylib");
        assert_eq!(
            check_names("arm64", &fewer, &expected),
            Err(
                "the arm64 list holds 47 files, the 2026-11-13 set has 48; missing: [libzstd.1.dylib], new: []"
                    .to_owned()
            )
        );
        let mut renamed = fewer;
        renamed.insert("libzstd.2.dylib".to_owned());
        assert_eq!(
            check_names("x86_64", &renamed, &expected),
            Err(
                "the x86_64 list holds 48 files, the 2026-11-13 set has 48; missing: [libzstd.1.dylib], new: \
                 [libzstd.2.dylib]"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_universal_libmpv_with_another_hash_is_not_the_2026_11_13_snapshot() {
        assert_eq!(check_universal_libmpv(UNIVERSAL_LIBMPV_SHA256), Ok(()));
        let other = "0".repeat(64);
        assert_eq!(
            check_universal_libmpv(&other),
            Err(format!(
                "the IINA snapshot at latest is not the 2026-11-13 one (universal libmpv.2.dylib has sha256 {other}); \
                 D-39 names that snapshot: ask the maintainer"
            ))
        );
    }

    #[test]
    fn the_manifest_lists_every_file_in_name_order_with_its_sha256() {
        let scratch = Scratch::new("manifest");
        for (name, data) in [("libb.dylib", "hello world"), ("liba.dylib", "")] {
            fs::write(scratch.0.join(name), data).expect("write");
        }
        let manifest = manifest_text(&scratch.0, &set(&["libb.dylib", "liba.dylib"])).expect("hashes");
        assert_eq!(
            manifest,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  liba.dylib\n\
             b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9  libb.dylib\n"
        );
        // fetch-engines reads what is written here.
        let read = crate::fetch_engines::parse_dylib_manifest(&manifest).expect("fetch-engines reads it");
        assert_eq!(
            read.keys().cloned().collect::<BTreeSet<_>>(),
            set(&["liba.dylib", "libb.dylib"])
        );
    }

    #[test]
    fn the_license_inventory_names_48_unique_dylibs_with_libmpv() {
        let names = inventory_names(INVENTORY).expect("the committed inventory");
        assert_eq!(names.len(), 48);
        assert!(names.contains("libmpv.2.dylib"));
        // A row twice, or a table that lost one, is refused.
        let row = INVENTORY
            .lines()
            .find(|line| line.starts_with("| `libmpv.2.dylib` |"))
            .expect("the libmpv row");
        assert_eq!(
            inventory_names(&format!("{INVENTORY}\n{row}\n")),
            Err("the license inventory names libmpv.2.dylib twice".to_owned())
        );
        assert_eq!(
            inventory_names(&INVENTORY.replacen(row, "", 1)),
            Err("the license inventory names 47 dylibs, the set has 48".to_owned())
        );
    }

    #[test]
    fn an_existing_archive_is_kept() {
        let scratch = Scratch::new("kept");
        let folder = create_dir(&scratch.0.join("download")).expect("folder");
        fs::write(folder.join("libmpv.2.dylib"), b"mpv").expect("write");
        let names = set(&["libmpv.2.dylib"]);
        let archive = scratch.0.join("set.7z");

        assert_eq!(pack(&folder, &names, &archive), Ok(true));
        let first = fs::read(&archive).expect("archive");
        fs::write(folder.join("libmpv.2.dylib"), b"another").expect("write");
        assert_eq!(pack(&folder, &names, &archive), Ok(false));
        assert_eq!(fs::read(&archive).expect("archive"), first);
        assert!(!archive.with_extension("7z.part").exists());

        // Flat, in name order.
        let source = File::open(&archive).expect("open");
        let mut reader = sevenz_rust2::ArchiveReader::new(source, sevenz_rust2::Password::empty()).expect("a 7z");
        let mut entries = Vec::new();
        reader
            .for_each_entries(|entry, data| {
                let mut bytes = Vec::new();
                data.read_to_end(&mut bytes)?;
                entries.push((entry.name().to_owned(), bytes));
                Ok(true)
            })
            .expect("entries");
        let listed: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            listed,
            ["LICENSES.md", "MANIFEST.sha256", "SOURCE.txt", "libmpv.2.dylib"]
        );
        assert_eq!(entries[3].1, b"mpv");
    }
}

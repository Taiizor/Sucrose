//! Archives written by the .NET writer the C# app uses (D-007, FMT-04): `ZipFile.CreateFromDirectory` with
//! `CompressionLevel.SmallestSize` and no base folder, as `Sucrose.Shared.Zip.Extension.Zip.Compress` calls it. Each passes the
//! legacy archive check, extracts to exactly its entries and gives a folder the library accepts. How they were made is in
//! `tests/fixtures/archive-csharp/README.md`.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::{Path, PathBuf},
};

use sucrose_core::{
    archive::{CompatibilityType, ExtractCaps, extract_theme, validate_archive},
    library::check_theme,
    version::app_version,
};
use zip::ZipArchive;

/// The two archives and the title each theme has.
const FIXTURES: [(&str, &str); 2] = [
    ("showcase-sliding-clock.zip", "Sliding Clock Black & White"),
    ("store-smallest.zip", "Fenerbahçe Bayrağı"),
];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/archive-csharp")
        .join(name)
}

/// A folder under the system temp folder that belongs to this test process and is removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sucrose-archive-csharp-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a scratch folder");
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The names of the file entries of an archive (folder entries end with a slash and are left out).
fn entry_files(archive: &Path) -> BTreeSet<String> {
    let mut zip = ZipArchive::new(File::open(archive).expect("the fixture opens")).expect("the fixture is a zip");
    (0..zip.len())
        .map(|index| {
            let entry = zip.by_index(index).expect("an entry reads");
            entry.name().expect("an entry has a plain name").into_owned()
        })
        .filter(|name| !name.ends_with('/'))
        .collect()
}

/// The files below `dir` as the relative names an archive entry would have (forward slashes).
fn files_below(dir: &Path, prefix: &str, into: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).expect("a folder reads") {
        let entry = entry.expect("an entry reads");
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type().expect("a type").is_dir() {
            files_below(&entry.path(), &format!("{name}/"), into);
        } else {
            into.insert(name);
        }
    }
}

#[test]
fn csharp_written_archives_pass_and_extract_to_their_entries() {
    let scratch = Scratch::new("pass");
    for (name, title) in FIXTURES {
        let archive = fixture(name);
        let code = validate_archive(&archive, &app_version(), &|_| false);
        assert_eq!(code, CompatibilityType::Pass, "{name} passes the legacy archive check");

        // The writer puts the theme's files at the root: SucroseInfo.json is an entry of its own, not below a folder.
        let entries = entry_files(&archive);
        assert!(entries.contains("SucroseInfo.json"), "{name}: {entries:?}");
        assert!(
            entries.iter().all(|entry| !entry.contains('\\')),
            "{name}: entries use forward slashes"
        );

        let into = scratch.0.join(name.trim_end_matches(".zip"));
        extract_theme(&archive, &into, &ExtractCaps::DEFAULT).expect("the archive extracts");
        let mut extracted = BTreeSet::new();
        files_below(&into, "", &mut extracted);
        assert_eq!(
            extracted, entries,
            "{name}: the folder holds exactly the entries of the archive"
        );

        let theme = check_theme(&into, &app_version()).expect("the extracted folder is a library theme");
        assert_eq!(theme.info.title, title, "{name}");
    }
}

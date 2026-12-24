//! The macOS side of `cargo xtask fetch-engines`: where CEF's files are placed on a Mac (06-CONTEXT D-54, D-57).
//!
//! CEF needs a bundle with an identifier around its helper processes, and a development program has none. So the
//! framework is laid out in a small bundle beside the programs, `target/<profile>/cef/Sucrose CEF.app`, with one helper
//! app for every kind of child process. The helper's program is a copy of `sucrose` (a link cannot work: CEF resolves it
//! and starts the program outside the helper app, 06-PROBE.md `c_cef_layout`), and every run of the task renews it when
//! the program changed.
//!
//! The layout and both property lists are plain functions and file operations, tested on every OS.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use sucrose_core::version::LegacyVersion;

use crate::app_bundle::MINIMUM_SYSTEM;
use crate::fetch_engines::{copy_tree, copy_with_time, same_file};

/// The development bundle CEF is placed in, below the `cef` folder of a build folder.
pub(crate) const SIDE_BUNDLE: &str = "Sucrose CEF.app";
/// The framework folder of a CEF dist, and of `Contents/Frameworks` in a bundle.
pub(crate) const FRAMEWORK: &str = "Chromium Embedded Framework.framework";
/// The one helper app, beside the framework.
pub(crate) const HELPER_APP: &str = "Sucrose Helper.app";
/// The program inside [`HELPER_APP`].
pub(crate) const HELPER_NAME: &str = "Sucrose Helper";

/// The identifiers of the development bundle and its helper. They are not Sucrose's own, so LaunchServices never sees two
/// bundles with one identifier (docs/DECISIONS.md D-078).
const SIDE_IDENTIFIER: &str = "dev.sucrose.cef";
const SIDE_HELPER_IDENTIFIER: &str = "dev.sucrose.cef.helper";
/// The program of a build folder the helper is a copy of.
const PROGRAM: &str = "sucrose";
/// Inside the bundle's `Contents`: the pin and the helper form the bundle was made from.
const MARKER: &str = ".verified";
/// The form of the helper, part of the marker.
const HELPER_FORM: &str = "copy";
/// What a placed framework must still hold to be kept.
const FRAMEWORK_FILES: [&str; 3] = [
    "Chromium Embedded Framework",
    "Resources/icudtl.dat",
    "Resources/resources.pak",
];

/// A value of a property list.
enum Value<'a> {
    Text(&'a str),
    True,
}

/// A property list of these keys, in this order. No text given here holds a character XML would read as markup.
fn plist(entries: &[(&str, Value)]) -> String {
    let body: String = entries
        .iter()
        .map(|(key, value)| match value {
            Value::Text(text) => format!("\t<key>{key}</key>\n\t<string>{text}</string>\n"),
            Value::True => format!("\t<key>{key}</key>\n\t<true/>\n"),
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
{body}</dict>\n\
</plist>\n"
    )
}

/// `Info.plist` of the development bundle. It holds no program of its own: it only gives the framework and the helper a
/// bundle with an identifier.
pub(crate) fn side_plist() -> String {
    plist(&[
        ("CFBundleInfoDictionaryVersion", Value::Text("6.0")),
        ("CFBundleIdentifier", Value::Text(SIDE_IDENTIFIER)),
        ("CFBundleName", Value::Text("Sucrose CEF")),
        ("CFBundlePackageType", Value::Text("APPL")),
        ("LSMinimumSystemVersion", Value::Text(MINIMUM_SYSTEM)),
        ("LSUIElement", Value::True),
    ])
}

/// `Info.plist` of the helper app: an agent without a Dock icon. It asks for no permission and does not opt in to automatic
/// graphics switching (06-CONTEXT D-16).
pub(crate) fn helper_plist(identifier: &str, version: &str, build: &str) -> String {
    plist(&[
        ("CFBundleInfoDictionaryVersion", Value::Text("6.0")),
        ("CFBundleIdentifier", Value::Text(identifier)),
        ("CFBundleName", Value::Text(HELPER_NAME)),
        ("CFBundleExecutable", Value::Text(HELPER_NAME)),
        ("CFBundlePackageType", Value::Text("APPL")),
        ("CFBundleShortVersionString", Value::Text(version)),
        ("CFBundleVersion", Value::Text(build)),
        ("LSMinimumSystemVersion", Value::Text(MINIMUM_SYSTEM)),
        ("LSUIElement", Value::True),
    ])
}

/// What a run did with the helper's program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Helper {
    /// Copied from the program of the build folder, which is new or changed.
    Copied,
    /// The copy of the program that is there already.
    Current,
    /// The build folder has no program yet.
    NotBuilt,
}

/// What [`place_side_bundle`] did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SideBundle {
    pub bundle: PathBuf,
    /// Whether the framework that was there was left alone.
    pub framework_kept: bool,
    pub helper: Helper,
}

impl SideBundle {
    /// One line for the console.
    pub(crate) fn describe(&self) -> String {
        let framework = if self.framework_kept {
            "framework kept"
        } else {
            "framework copied"
        };
        let helper = match self.helper {
            Helper::Copied => "helper copied from the program",
            Helper::Current => "helper is the current program",
            Helper::NotBuilt => "no helper yet: build the workspace, then run this command again",
        };
        format!("CEF bundle in {} ({framework}; {helper})", self.bundle.display())
    }
}

/// Places the framework of `dist` into `<profile_dir>/cef/Sucrose CEF.app` with its helper app. `sha256` is the pin's: a
/// bundle made from the same pin keeps its framework, and the helper follows the program of `profile_dir` on every run.
/// A new bundle is made in a sibling folder and renamed into place.
pub(crate) fn place_side_bundle(dist: &Path, profile_dir: &Path, sha256: &str) -> Result<SideBundle, String> {
    let folder = profile_dir.join("cef");
    let bundle = folder.join(SIDE_BUNDLE);
    let stamp = format!("{sha256} {HELPER_FORM}");
    let program = profile_dir.join(PROGRAM);
    if is_kept(&bundle, &stamp) {
        write_plists(&bundle)?;
        let helper = renew_helper(&program, &bundle)?;
        return Ok(SideBundle {
            bundle,
            framework_kept: true,
            helper,
        });
    }

    fs::create_dir_all(&folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let staging = folder.join(format!(".{SIDE_BUNDLE}.new-{}", std::process::id()));
    remove_folder(&staging)?;
    let built = (|| {
        let framework = staging.join("Contents").join("Frameworks").join(FRAMEWORK);
        copy_tree(&dist.join(FRAMEWORK), &framework)
            .map_err(|e| format!("cannot copy the framework to {}: {e}", framework.display()))?;
        write_plists(&staging)?;
        write_text(&staging.join("Contents").join(MARKER), &stamp)?;
        let helper = renew_helper(&program, &staging)?;
        replace_folder(&staging, &bundle)?;
        Ok(helper)
    })();
    let helper = built.inspect_err(|_: &String| {
        let _ = fs::remove_dir_all(&staging);
    })?;
    Ok(SideBundle {
        bundle,
        framework_kept: false,
        helper,
    })
}

/// Whether `bundle` was made from `stamp` and still holds its framework.
fn is_kept(bundle: &Path, stamp: &str) -> bool {
    let framework = bundle.join("Contents").join("Frameworks").join(FRAMEWORK);
    fs::read_to_string(bundle.join("Contents").join(MARKER)).is_ok_and(|text| text == stamp)
        && FRAMEWORK_FILES.iter().all(|name| framework.join(name).is_file())
}

/// Writes both property lists of `bundle`; a text that is there already is not written again.
fn write_plists(bundle: &Path) -> Result<(), String> {
    let version = LegacyVersion::from_cargo(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    let short = format!("{}.{}.{}", version.major, version.minor, version.build);
    let build = format!("{short}.{}", version.revision);
    let contents = bundle.join("Contents");
    write_text(&contents.join("Info.plist"), &side_plist())?;
    write_text(
        &contents
            .join("Frameworks")
            .join(HELPER_APP)
            .join("Contents")
            .join("Info.plist"),
        &helper_plist(SIDE_HELPER_IDENTIFIER, &short, &build),
    )
}

/// Makes the helper's program the program built last. A program that ran is never written in place (macOS would end its
/// next start): the copy gets a new name beside the old one and is renamed over it, with the time of its source, by which
/// a later run knows it.
fn renew_helper(program: &Path, bundle: &Path) -> Result<Helper, String> {
    let meta = match fs::metadata(program) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Err(format!("{} is not a file", program.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Helper::NotBuilt),
        Err(e) => return Err(format!("cannot read {}: {e}", program.display())),
    };
    let folder = bundle
        .join("Contents")
        .join("Frameworks")
        .join(HELPER_APP)
        .join("Contents")
        .join("MacOS");
    let helper = folder.join(HELPER_NAME);
    if same_file(&meta, &helper) {
        return Ok(Helper::Current);
    }
    fs::create_dir_all(&folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let new = folder.join(format!("{HELPER_NAME}.new"));
    match fs::remove_file(&new) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(format!("cannot remove {}: {e}", new.display()));
        }
        _ => {}
    }
    let placed = copy_with_time(program, &new, &meta).and_then(|()| {
        fs::rename(&new, &helper).map_err(|e| {
            format!(
                "cannot replace {} (is a Sucrose process still running?): {e}",
                helper.display()
            )
        })
    });
    if placed.is_err() {
        let _ = fs::remove_file(&new);
    }
    placed.map(|()| Helper::Copied)
}

/// Writes `text` to `path` unless it is what the file holds.
fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if fs::read_to_string(path).is_ok_and(|current| current == text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Removes a folder tree that may not be there.
fn remove_folder(folder: &Path) -> Result<(), String> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("cannot clear {}: {e}", folder.display())),
        _ => Ok(()),
    }
}

/// Renames the finished folder `staged` to `target`. What is at `target` moves aside first and comes back when the rename
/// fails.
fn replace_folder(staged: &Path, target: &Path) -> Result<(), String> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let previous = target.with_file_name(format!(".{name}.old-{}", std::process::id()));
    remove_folder(&previous)?;
    let replaces = target.exists();
    if replaces {
        fs::rename(target, &previous).map_err(|e| {
            format!(
                "cannot replace {} (is a Sucrose process still running?): {e}",
                target.display()
            )
        })?;
    }
    if let Err(e) = fs::rename(staged, target) {
        if replaces && let Err(back) = fs::rename(&previous, target) {
            eprintln!("cannot put {} back: {back}", target.display());
        }
        return Err(format!("cannot move {} into place: {e}", staged.display()));
    }
    // The new folder is in place: an old one that cannot go is only left behind.
    if replaces && let Err(e) = fs::remove_dir_all(&previous) {
        eprintln!("cannot remove {}: {e}", previous.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    /// A scratch folder of this process, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-xtask-mac-{}-{name}", std::process::id()));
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

    fn put(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().expect("a parent")).expect("create");
        fs::write(path, content).expect("write");
    }

    /// A CEF dist with a small framework.
    fn fake_dist(dist: &Path, library: &[u8]) {
        let framework = dist.join(FRAMEWORK);
        put(&framework.join("Chromium Embedded Framework"), library);
        put(&framework.join("Libraries").join("libEGL.dylib"), b"egl");
        put(&framework.join("Resources").join("icudtl.dat"), b"icu");
        put(&framework.join("Resources").join("resources.pak"), b"pak");
        put(&framework.join("Resources").join("en.lproj").join("locale.pak"), b"en");
        put(&dist.join("include").join("cef_api_versions.h"), b"header");
    }

    /// A program of a build folder, with a time of its own.
    fn build_program(profile: &Path, content: &[u8], seconds: u64) {
        let program = profile.join("sucrose");
        put(&program, content);
        fs::OpenOptions::new()
            .write(true)
            .open(&program)
            .and_then(|file| file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)))
            .expect("set the time");
    }

    /// The names of the entries of a folder, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("read the folder")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_side_bundle_holds_the_framework_and_one_helper_that_is_an_agent() {
        let scratch = Scratch::new("side-bundle");
        let (dist, profile) = (scratch.0.join("dist"), scratch.0.join("debug"));
        fake_dist(&dist, b"cef one");
        build_program(&profile, b"program", 1_000);

        let placed = place_side_bundle(&dist, &profile, "aa").expect("places");

        let bundle = profile.join("cef").join("Sucrose CEF.app");
        assert_eq!(
            placed,
            SideBundle {
                bundle: bundle.clone(),
                framework_kept: false,
                helper: Helper::Copied,
            }
        );
        assert_eq!(
            names(&profile.join("cef")),
            ["Sucrose CEF.app"],
            "no staging folder is left"
        );
        let frameworks = bundle.join("Contents").join("Frameworks");
        assert_eq!(
            names(&frameworks),
            ["Chromium Embedded Framework.framework", "Sucrose Helper.app"]
        );
        let framework = frameworks.join(FRAMEWORK);
        assert_eq!(
            names(&framework),
            ["Chromium Embedded Framework", "Libraries", "Resources"]
        );
        assert_eq!(
            fs::read(framework.join("Resources").join("en.lproj").join("locale.pak")).expect("locale"),
            b"en"
        );
        let helper = frameworks.join("Sucrose Helper.app").join("Contents");
        assert_eq!(names(&helper.join("MacOS")), ["Sucrose Helper"]);
        assert_eq!(
            fs::read(helper.join("MacOS").join("Sucrose Helper")).expect("helper"),
            b"program"
        );

        let side = fs::read_to_string(bundle.join("Contents").join("Info.plist")).expect("plist");
        let child = fs::read_to_string(helper.join("Info.plist")).expect("plist");
        assert_eq!(side, side_plist());
        assert!(
            side.contains("<key>CFBundleIdentifier</key>\n\t<string>dev.sucrose.cef</string>"),
            "{side}"
        );
        for (key, value) in [
            ("CFBundleIdentifier", "dev.sucrose.cef.helper"),
            ("CFBundleExecutable", "Sucrose Helper"),
            ("LSMinimumSystemVersion", "14.2"),
        ] {
            let entry = format!("<key>{key}</key>\n\t<string>{value}</string>");
            assert!(child.contains(&entry), "{key}: {child}");
        }
        for text in [&side, &child] {
            assert!(text.contains("<key>LSUIElement</key>\n\t<true/>"), "{text}");
            assert!(text.contains("<string>14.2</string>"), "{text}");
            assert!(!text.contains("UsageDescription"), "{text}");
            assert!(!text.contains("NSSupportsAutomaticGraphicsSwitching"), "{text}");
        }

        // Another pin replaces the framework; one that lost a file is made again.
        fake_dist(&dist, b"cef two!");
        let library = framework.join("Chromium Embedded Framework");
        assert!(
            place_side_bundle(&dist, &profile, "aa")
                .expect("same pin")
                .framework_kept
        );
        assert_eq!(fs::read(&library).expect("library"), b"cef one");
        assert!(
            !place_side_bundle(&dist, &profile, "bb")
                .expect("new pin")
                .framework_kept
        );
        assert_eq!(fs::read(&library).expect("library"), b"cef two!");
        fs::remove_file(framework.join("Resources").join("icudtl.dat")).expect("remove");
        assert!(
            !place_side_bundle(&dist, &profile, "bb")
                .expect("damaged")
                .framework_kept
        );
        assert!(framework.join("Resources").join("icudtl.dat").is_file());
        assert_eq!(names(&profile.join("cef")), ["Sucrose CEF.app"]);
    }

    #[test]
    fn the_helper_is_the_program_that_was_built_last() {
        let scratch = Scratch::new("helper");
        let (dist, profile) = (scratch.0.join("dist"), scratch.0.join("debug"));
        fake_dist(&dist, b"cef");
        fs::create_dir_all(&profile).expect("create");
        let contents = profile.join("cef").join("Sucrose CEF.app").join("Contents");
        let helper = contents
            .join("Frameworks")
            .join("Sucrose Helper.app")
            .join("Contents")
            .join("MacOS")
            .join("Sucrose Helper");
        let place = || place_side_bundle(&dist, &profile, "aa").expect("places").helper;

        assert_eq!(place(), Helper::NotBuilt);
        assert!(!helper.exists());
        assert!(contents.join("Info.plist").is_file(), "the bundle is placed without it");
        let extra = contents.join("Frameworks").join(FRAMEWORK).join("extra");
        put(&extra, b"left alone");

        build_program(&profile, b"first", 1_000);
        assert_eq!(place(), Helper::Copied);
        assert_eq!(fs::read(&helper).expect("helper"), b"first");
        assert_eq!(place(), Helper::Current);

        build_program(&profile, b"second build", 2_000);
        assert_eq!(place(), Helper::Copied);
        assert_eq!(fs::read(&helper).expect("helper"), b"second build");
        // The same length, built later.
        build_program(&profile, b"third build!", 3_000);
        assert_eq!(place(), Helper::Copied);
        assert_eq!(fs::read(&helper).expect("helper"), b"third build!");
        assert_eq!(names(helper.parent().expect("a folder")), ["Sucrose Helper"]);

        assert_eq!(fs::read(&extra).expect("the framework was left alone"), b"left alone");
    }
}

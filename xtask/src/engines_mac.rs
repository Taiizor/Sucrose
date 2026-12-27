//! The macOS side of `cargo xtask fetch-engines`: where CEF's files are placed on a Mac, and how libVLC is taken out of
//! VideoLAN's disk image (06-CONTEXT D-54, D-57).
//!
//! CEF needs a bundle with an identifier around its helper processes, and a development program has none. So the
//! framework is laid out in a small bundle beside the programs, `target/<profile>/cef/Sucrose CEF.app`, with one helper
//! app for every kind of child process. The helper's program is a copy of `sucrose` (a link cannot work: CEF resolves it
//! and starts the program outside the helper app, 06-PROBE.md `c_cef_layout`), and every run of the task renews it when
//! the program changed.
//!
//! libVLC: the image is mounted read-only on a folder of this run and detached on every way out. From `VLC.app` come the
//! two libraries under the names they are loaded by, every plugin and the headers; an installed VLC is never looked at.
//!
//! The image commands are handed in, and the layout, both property lists and the file rules are plain functions and file
//! operations, so all of it is tested on every OS; only `hdiutil` itself needs a Mac.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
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
pub(crate) enum Value<'a> {
    Text(&'a str),
    True,
}

/// A property list of these keys, in this order. No text given here holds a character XML would read as markup.
pub(crate) fn plist(entries: &[(&str, Value)]) -> String {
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
pub(crate) fn remove_folder(folder: &Path) -> Result<(), String> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("cannot clear {}: {e}", folder.display())),
        _ => Ok(()),
    }
}

/// Renames the finished folder `staged` to `target`. What is at `target` moves aside first and comes back when the rename
/// fails.
pub(crate) fn replace_folder(staged: &Path, target: &Path) -> Result<(), String> {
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

const HDIUTIL: &str = "/usr/bin/hdiutil";
/// How often an image is asked to attach: macOS answers "Resource busy" now and then.
const ATTACH_TRIES: u32 = 3;
/// The wait before an image that is busy is asked again.
const BUSY_WAIT: Duration = Duration::from_secs(5);
/// Where the programs, libraries and plugins of VideoLAN's image are, below the mount point.
const VLC_APP: [&str; 3] = ["VLC.app", "Contents", "MacOS"];
/// The two libraries, by the names they are loaded by; in the image both are links to versioned files.
const VLC_LIBRARIES: [&str; 2] = ["libvlc.dylib", "libvlccore.dylib"];

/// What runs the image commands: `hdiutil`, or a test's own answers.
pub(crate) trait ImageTool {
    /// Runs `hdiutil` with these arguments.
    fn run(&self, args: &[OsString]) -> Result<(), String>;
    /// Waits before an image that is busy is asked again.
    fn pause(&self, time: Duration);
}

/// macOS's own `hdiutil`, by its absolute path.
pub(crate) struct Hdiutil;

impl ImageTool for Hdiutil {
    fn run(&self, args: &[OsString]) -> Result<(), String> {
        // Nothing to read: an image that asks a question fails instead of waiting for an answer.
        let output = Command::new(HDIUTIL)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run {HDIUTIL}: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "{HDIUTIL} failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    fn pause(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// The new folder an image is mounted on. Dropping it removes the folder when it is empty, so never the content of an image
/// that would not detach.
struct MountPoint(PathBuf);

impl Drop for MountPoint {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

/// A mounted image; dropping it detaches the image, also while a panic unwinds.
struct Mounted<'a> {
    tool: &'a dyn ImageTool,
    mount: &'a Path,
}

impl Drop for Mounted<'_> {
    fn drop(&mut self) {
        let detach = |force: bool| {
            let mut args = vec![OsString::from("detach")];
            if force {
                args.push("-force".into());
            }
            args.push(self.mount.into());
            self.tool.run(&args)
        };
        if detach(false).is_ok() {
            return;
        }
        self.tool.pause(BUSY_WAIT);
        if let Err(message) = detach(true) {
            eprintln!("the image at {} is still mounted: {message}", self.mount.display());
        }
    }
}

/// Attaches the image `archive` read-only to a new folder of this run, gives `copy` that folder and detaches the image,
/// whatever `copy` answered.
pub(crate) fn open_dmg<T>(
    archive: &Path,
    tool: &dyn ImageTool,
    copy: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    static MOUNTS: AtomicUsize = AtomicUsize::new(0);
    let mount = std::env::temp_dir().join(format!(
        "sucrose-dmg-{}-{}",
        std::process::id(),
        MOUNTS.fetch_add(1, Ordering::Relaxed)
    ));
    // `create_dir`: a folder that is there already is not this run's.
    fs::create_dir(&mount).map_err(|e| format!("cannot create {}: {e}", mount.display()))?;
    // Dropped in reverse order, on every way out: the image is detached, then its folder removed.
    let folder = MountPoint(mount);
    attach(archive, &folder.0, tool)?;
    let _mounted = Mounted { tool, mount: &folder.0 };
    copy(&folder.0)
}

fn attach(archive: &Path, mount: &Path, tool: &dyn ImageTool) -> Result<(), String> {
    let mut args: Vec<OsString> = ["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]
        .map(OsString::from)
        .to_vec();
    args.push(mount.into());
    args.push(archive.into());
    let mut tries = 1;
    loop {
        match tool.run(&args) {
            Ok(()) => return Ok(()),
            Err(message) if tries >= ATTACH_TRIES => {
                return Err(format!("cannot open {}: {message}", archive.display()));
            }
            Err(_) => {
                tries += 1;
                tool.pause(BUSY_WAIT);
            }
        }
    }
}

/// Copies what Sucrose ships of the VLC image mounted at `mount` into `<cache>/dist` (the two libraries and
/// `plugins/`) and `<cache>/include/vlc` (the headers), and returns the number of plugins. Everything is named: a file
/// name outside [`is_plain_name`], a link that leaves the image or a missing library refuses the image, and a refused one
/// leaves neither folder half-made.
pub(crate) fn extract_libvlc(mount: &Path, cache: &Path) -> Result<usize, String> {
    let pid = std::process::id();
    let dist = cache.join(format!(".dist.new-{pid}"));
    let include = cache.join(format!(".include.new-{pid}"));
    remove_folder(&dist)?;
    remove_folder(&include)?;
    let built = copy_libvlc(mount, &dist, &include).and_then(|plugins| {
        replace_folder(&include, &cache.join("include"))?;
        replace_folder(&dist, &cache.join("dist"))?;
        Ok(plugins)
    });
    if built.is_err() {
        let _ = fs::remove_dir_all(&dist);
        let _ = fs::remove_dir_all(&include);
    }
    built
}

fn copy_libvlc(mount: &Path, dist: &Path, include: &Path) -> Result<usize, String> {
    let app = VLC_APP.iter().fold(mount.to_path_buf(), |path, part| path.join(part));
    let create =
        |folder: &Path| fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()));
    let copy = |from: &Path, to: &Path| {
        let file = inside(mount, from)?;
        fs::copy(&file, to)
            .map(drop)
            .map_err(|e| format!("cannot copy {}: {e}", from.display()))
    };
    create(&dist.join("plugins"))?;
    create(&include.join("vlc"))?;
    for name in VLC_LIBRARIES {
        copy(&app.join("lib").join(name), &dist.join(name))?;
    }
    // `plugins.dat`, VLC's cache of the plugins, is left out (libVLC writes its own or scans), and so are the Java
    // archives of the Blu-ray menus.
    let plugins = files_ending(&app.join("plugins"), ".dylib")?;
    if plugins.is_empty() {
        return Err(format!("{} holds no plugin", app.join("plugins").display()));
    }
    for name in &plugins {
        copy(&app.join("plugins").join(name), &dist.join("plugins").join(name))?;
    }
    let headers = app.join("include").join("vlc");
    for name in files_ending(&headers, ".h")? {
        copy(&headers.join(&name), &include.join("vlc").join(&name))?;
    }
    Ok(plugins.len())
}

/// Whether a file name of the image may become a file name here: letters, digits and `._+-`.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
}

/// The names in `folder` that end in `ending`, sorted; one that is not a plain name refuses the folder.
fn files_ending(folder: &Path, ending: &str) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(folder).map_err(|e| format!("cannot read {}: {e}", folder.display()))?;
    let mut names = Vec::new();
    for entry in entries {
        let name = entry
            .map_err(|e| format!("cannot read {}: {e}", folder.display()))?
            .file_name();
        if !name.as_encoded_bytes().ends_with(ending.as_bytes()) {
            continue;
        }
        let Some(name) = name.to_str().filter(|name| is_plain_name(name)) else {
            return Err(format!("{} holds a file with an unsafe name", folder.display()));
        };
        names.push(name.to_owned());
    }
    names.sort();
    Ok(names)
}

/// The file `path` names with every link followed, which has to lie inside the image mounted at `mount`.
fn inside(mount: &Path, path: &Path) -> Result<PathBuf, String> {
    let resolve =
        |path: &Path| fs::canonicalize(path).map_err(|e| format!("the image has no usable {}: {e}", path.display()));
    let (root, file) = (resolve(mount)?, resolve(path)?);
    if file.starts_with(&root) && file.is_file() {
        Ok(file)
    } else {
        Err(format!("{} does not lead to a file inside the image", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, time::SystemTime};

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

    /// Records the image commands; the first `busy` commands of a verb fail.
    struct FakeTool {
        calls: RefCell<Vec<String>>,
        busy_attaches: RefCell<u32>,
        busy_detaches: RefCell<u32>,
    }

    impl FakeTool {
        fn new(busy_attaches: u32, busy_detaches: u32) -> Self {
            Self {
                calls: RefCell::default(),
                busy_attaches: RefCell::new(busy_attaches),
                busy_detaches: RefCell::new(busy_detaches),
            }
        }

        /// The verbs and flags, without the paths of the run.
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl ImageTool for FakeTool {
        fn run(&self, args: &[OsString]) -> Result<(), String> {
            let words: Vec<String> = args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .filter(|arg| !arg.contains("sucrose-"))
                .collect();
            let busy = if words.first().is_some_and(|word| word == "attach") {
                &self.busy_attaches
            } else {
                &self.busy_detaches
            };
            self.calls.borrow_mut().push(words.join(" "));
            let mut left = busy.borrow_mut();
            if *left == 0 {
                Ok(())
            } else {
                *left -= 1;
                Err("Resource busy".to_owned())
            }
        }

        fn pause(&self, time: Duration) {
            self.calls.borrow_mut().push(format!("wait {}", time.as_secs()));
        }
    }

    const ATTACH: &str = "attach -nobrowse -readonly -noautoopen -mountpoint";

    #[test]
    fn the_image_is_detached_after_a_copy_that_failed() {
        let scratch = Scratch::new("detach");
        let archive = scratch.0.join("vlc.dmg");
        let mounts = RefCell::new(Vec::new());
        let open = |tool: &FakeTool, answer: Result<(), String>| {
            open_dmg(&archive, tool, |mount| {
                assert!(mount.is_dir(), "the mount point is there");
                assert_eq!(fs::read_dir(mount).expect("read").count(), 0, "and new");
                mounts.borrow_mut().push(mount.to_path_buf());
                tool.calls.borrow_mut().push("copy".to_owned());
                answer
            })
        };

        let tool = FakeTool::new(0, 0);
        assert_eq!(open(&tool, Err("no library".to_owned())), Err("no library".to_owned()));
        assert_eq!(tool.calls(), [ATTACH, "copy", "detach"]);

        let tool = FakeTool::new(0, 0);
        assert_eq!(open(&tool, Ok(())), Ok(()));
        assert_eq!(tool.calls(), [ATTACH, "copy", "detach"]);

        // A busy image is forced off after 5 s, and attaching is tried again.
        let tool = FakeTool::new(1, 1);
        assert_eq!(open(&tool, Ok(())), Ok(()));
        assert_eq!(
            tool.calls(),
            [ATTACH, "wait 5", ATTACH, "copy", "detach", "wait 5", "detach -force"]
        );

        // An image that does not attach is not copied from and not detached.
        let tool = FakeTool::new(3, 0);
        let error = open(&tool, Ok(())).expect_err("busy");
        assert!(error.contains("Resource busy"), "{error}");
        assert_eq!(tool.calls(), [ATTACH, "wait 5", ATTACH, "wait 5", ATTACH]);

        // A panic in the copy detaches too.
        let tool = FakeTool::new(0, 0);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            open_dmg::<()>(&archive, &tool, |mount| {
                mounts.borrow_mut().push(mount.to_path_buf());
                panic!("the copy broke")
            })
        }));
        assert!(panicked.is_err());
        assert_eq!(tool.calls(), [ATTACH, "detach"]);

        let mounts = mounts.into_inner();
        assert_eq!(mounts.len(), 4);
        assert!(mounts.iter().all(|mount| !mount.exists()), "no mount folder is left");
        assert_ne!(mounts[0], mounts[1], "each run has a folder of its own");
    }

    /// The parts of a VLC image that are read, below `mount`, as plain files.
    fn fake_vlc_image(mount: &Path) {
        let app = VLC_APP.iter().fold(mount.to_path_buf(), |path, part| path.join(part));
        for name in VLC_LIBRARIES {
            put(&app.join("lib").join(name), name.as_bytes());
        }
        put(&app.join("plugins").join("libmp4_plugin.dylib"), b"mp4");
        put(&app.join("plugins").join("libavcodec_plugin.dylib"), b"avcodec");
        put(&app.join("plugins").join("plugins.dat"), b"cache");
        put(&app.join("plugins").join("libbluray-j2se-1.4.1.jar"), b"java");
        put(&app.join("include").join("vlc").join("vlc.h"), b"header");
        put(&app.join("VLC"), b"the player is not taken");
    }

    #[test]
    fn only_the_named_files_of_the_image_are_taken() {
        let scratch = Scratch::new("vlc-image");
        let (mount, cache) = (scratch.0.join("mount"), scratch.0.join("cache"));
        fake_vlc_image(&mount);
        put(&cache.join("dist").join("plugins").join("libold_plugin.dylib"), b"old");

        assert_eq!(extract_libvlc(&mount, &cache), Ok(2));

        assert_eq!(names(&cache), ["dist", "include"], "no staging folder is left");
        assert_eq!(
            names(&cache.join("dist")),
            ["libvlc.dylib", "libvlccore.dylib", "plugins"]
        );
        assert_eq!(
            names(&cache.join("dist").join("plugins")),
            ["libavcodec_plugin.dylib", "libmp4_plugin.dylib"]
        );
        assert_eq!(names(&cache.join("include").join("vlc")), ["vlc.h"]);

        // A refused image leaves the dist that was there and no half of a new one.
        let app = VLC_APP.iter().fold(mount.clone(), |path, part| path.join(part));
        let refused = |what: &str| {
            let error = extract_libvlc(&mount, &cache).expect_err(what);
            assert_eq!(names(&cache), ["dist", "include"], "{what}: {error}");
            assert_eq!(names(&cache.join("dist").join("plugins")).len(), 2, "{what}");
            error
        };
        let odd = app.join("plugins").join("lib odd;plugin.dylib");
        put(&odd, b"odd");
        assert!(refused("an odd name").contains("unsafe name"));
        fs::remove_file(&odd).expect("remove");
        fs::remove_file(app.join("lib").join("libvlccore.dylib")).expect("remove");
        assert!(refused("a missing library").contains("libvlccore.dylib"));

        for name in ["libvlc_plugin.dylib", "a+b-c_1.2.h"] {
            assert!(is_plain_name(name), "{name}");
        }
        for name in ["", ".", "..", "a/b", "a\\b", "a b", "a:b", "\u{e9}.dylib"] {
            assert!(!is_plain_name(name), "{name}");
        }
    }

    #[test]
    fn a_file_outside_the_image_is_never_taken() {
        let scratch = Scratch::new("vlc-outside");
        let (mount, outside) = (scratch.0.join("mount"), scratch.0.join("outside"));
        put(&mount.join("lib").join("real"), b"inside");
        put(&outside, b"not of the image");

        assert!(inside(&mount, &mount.join("lib").join("real")).is_ok());
        assert!(inside(&mount, &mount.join("..").join("outside")).is_err());
        assert!(inside(&mount, &mount.join("lib")).is_err(), "a folder");
        assert!(inside(&mount, &mount.join("absent")).is_err());
        // The image's own links: one that stays inside is followed, one that leaves is refused. Making one needs a
        // privilege on Windows.
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink("real", mount.join("lib").join("near")).expect("link");
            symlink(&outside, mount.join("lib").join("far")).expect("link");
            symlink("../../outside", mount.join("lib").join("up")).expect("link");
            let near = inside(&mount, &mount.join("lib").join("near")).expect("stays inside");
            assert_eq!(fs::read(near).expect("read"), b"inside");
            assert!(inside(&mount, &mount.join("lib").join("far")).is_err());
            assert!(inside(&mount, &mount.join("lib").join("up")).is_err());
        }
    }
}

//! `cargo xtask app-bundle`: the development `Sucrose.app` of macOS (06-CONTEXT D-31, D-33, D-35).
//!
//! The task builds nothing. It takes the two programs of `target/<profile>` and the libmpv set `fetch-engines` placed beside
//! them, lays out the bundle in a fresh folder, signs it inside out and moves it into place. The layout, both property
//! lists and the signing order come from pure functions that are tested on every OS; only the signing needs a Mac.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use sucrose_core::version::LegacyVersion;
use sucrose_platform::autostart::{BUNDLED_AGENT_FILE, BUNDLED_AGENT_LABEL, bundled_agent_plist};

use crate::fetch_engines::is_plain_dylib_name;

const USAGE: &str = "usage: cargo xtask app-bundle [--profile debug|release] [--out <folder>] [--sign adhoc|identity]";

/// The name of the bundle.
const BUNDLE_NAME: &str = "Sucrose.app";
/// The bundle identifier (D-35): macOS keys privacy grants and the login item by it, so it never changes.
const IDENTIFIER: &str = "dev.sucrose.Sucrose";
/// The oldest macOS Sucrose runs on (D-09).
pub(crate) const MINIMUM_SYSTEM: &str = "14.2";
/// The service, which is the program the bundle starts, and the Portal.
const SERVICE: &str = "sucrose";
const PORTAL: &str = "sucrose-portal";
/// The library the renderer loads; the other dylibs of the set are its dependencies.
const LIBMPV: &str = "libmpv.2.dylib";
/// The SHA-1 of the certificate `--sign identity` signs with. Nothing else about a certificate is read.
const IDENTITY_ENV: &str = "SUCROSE_MAC_SIGN_IDENTITY";
const CODESIGN: &str = "/usr/bin/codesign";

/// What the bundle is made of; every `to` is relative to the bundle and uses `/`.
#[derive(Debug, PartialEq, Eq)]
struct BundlePlan {
    /// Files copied as they are, with their permissions.
    files: Vec<(PathBuf, String)>,
    /// Files written from a text.
    texts: Vec<(String, String)>,
}

/// The layout of `Sucrose.app` from the programs and the `mpv` folder of `profile_dir`. Every file is named one by one, so
/// nothing else of a build folder (debug symbols, `.d` files) can come along.
fn plan(
    profile_dir: &Path,
    icon: &Path,
    dylibs: &[String],
    licenses: &[(PathBuf, String)],
    version: LegacyVersion,
) -> BundlePlan {
    let mut files: Vec<(PathBuf, String)> = [SERVICE, PORTAL]
        .iter()
        .map(|name| (profile_dir.join(name), format!("Contents/MacOS/{name}")))
        .collect();
    files.extend(dylibs.iter().map(|name| {
        (
            profile_dir.join("mpv").join(name),
            format!("Contents/Frameworks/mpv/{name}"),
        )
    }));
    files.push((icon.to_path_buf(), "Contents/Resources/sucrose.icns".to_owned()));
    files.extend(
        licenses
            .iter()
            .map(|(from, name)| (from.clone(), format!("Contents/Resources/licenses/{name}"))),
    );
    let short = format!("{}.{}.{}", version.major, version.minor, version.build);
    let build = format!("{short}.{}", version.revision);
    BundlePlan {
        files,
        texts: vec![
            ("Contents/Info.plist".to_owned(), info_plist(&short, &build)),
            (
                format!("Contents/Library/LaunchAgents/{BUNDLED_AGENT_FILE}"),
                bundled_agent_plist(BUNDLED_AGENT_LABEL),
            ),
        ],
    }
}

/// The license texts of the bundle: Sucrose's GPL-3.0, which is also the text the libmpv set is distributed under
/// (GPL-3.0-or-later), the source offer of that set and the license of each of its libraries.
fn license_files(root: &Path) -> Vec<(PathBuf, String)> {
    let of_xtask = |name: &str| (root.join("xtask").join("licenses").join(name), name.to_owned());
    vec![
        (root.join("LICENSE"), "Sucrose-GPL-3.0.txt".to_owned()),
        of_xtask("libmpv-macos-source-offer.txt"),
        of_xtask("libmpv-macos-licenses.md"),
    ]
}

/// `Info.plist` of the bundle: `version` is `YY.M.D`, `build` the same with the revision, both plain numbers. The process is
/// an agent with no Dock icon of its own (D-31). There is no `NSSupportsAutomaticGraphicsSwitching` (D-16), and no
/// permission text before the features that ask for a permission exist.
fn info_plist(version: &str, build: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>CFBundleInfoDictionaryVersion</key>\n\
\t<string>6.0</string>\n\
\t<key>CFBundleIdentifier</key>\n\
\t<string>{IDENTIFIER}</string>\n\
\t<key>CFBundleName</key>\n\
\t<string>Sucrose</string>\n\
\t<key>CFBundleDisplayName</key>\n\
\t<string>Sucrose</string>\n\
\t<key>CFBundleExecutable</key>\n\
\t<string>{SERVICE}</string>\n\
\t<key>CFBundlePackageType</key>\n\
\t<string>APPL</string>\n\
\t<key>CFBundleShortVersionString</key>\n\
\t<string>{version}</string>\n\
\t<key>CFBundleVersion</key>\n\
\t<string>{build}</string>\n\
\t<key>CFBundleIconFile</key>\n\
\t<string>sucrose</string>\n\
\t<key>LSMinimumSystemVersion</key>\n\
\t<string>{MINIMUM_SYSTEM}</string>\n\
\t<key>LSApplicationCategoryType</key>\n\
\t<string>public.app-category.utilities</string>\n\
\t<key>LSUIElement</key>\n\
\t<true/>\n\
\t<key>NSHighResolutionCapable</key>\n\
\t<true/>\n\
</dict>\n\
</plist>\n"
    )
}

/// What `codesign` signs, in order, relative to the folder that holds the bundle: each library, then the Portal, then the
/// service, then the bundle, which seals what is inside it. Code is signed before what contains it.
fn sign_order(plan: &BundlePlan) -> Vec<String> {
    let inside = |to: &str| format!("{BUNDLE_NAME}/{to}");
    let mut order: Vec<String> = plan
        .files
        .iter()
        .filter(|(_, to)| to.starts_with("Contents/Frameworks/"))
        .map(|(_, to)| inside(to))
        .collect();
    for program in [PORTAL, SERVICE] {
        order.push(inside(&format!("Contents/MacOS/{program}")));
    }
    order.push(BUNDLE_NAME.to_owned());
    order
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    AdHoc,
    Identity,
}

/// What `codesign --sign` gets: `-` for an ad hoc signature, else the SHA-1 of [`IDENTITY_ENV`]. The error never repeats
/// the value.
fn signing_identity(sign: Sign, value: Option<&str>) -> Result<String, String> {
    if sign == Sign::AdHoc {
        return Ok("-".to_owned());
    }
    let value = value
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{IDENTITY_ENV} is not set"))?;
    if value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "{IDENTITY_ENV} must be the SHA-1 of the certificate, 40 hexadecimal digits"
        ))
    }
}

/// `text` of another program with the identity replaced, in either letter case. The ad hoc `-` is not a secret.
fn redact(text: &str, identity: &str) -> String {
    if identity == "-" {
        return text.to_owned();
    }
    text.replace(&identity.to_ascii_uppercase(), "<hidden>")
        .replace(&identity.to_ascii_lowercase(), "<hidden>")
        .replace(identity, "<hidden>")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Options {
    /// The build folder below `target/`: `debug` or `release`.
    profile: &'static str,
    /// The folder the bundle is made in; `target/app` when not given.
    out: Option<PathBuf>,
    sign: Sign,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        profile: "debug",
        out: None,
        sign: Sign::AdHoc,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--profile" => {
                options.profile = match value?.as_str() {
                    "debug" => "debug",
                    "release" => "release",
                    other => return Err(format!("unknown profile '{other}'; use debug or release")),
                };
            }
            "--out" => options.out = Some(PathBuf::from(value?)),
            "--sign" => {
                options.sign = match value?.as_str() {
                    "adhoc" => Sign::AdHoc,
                    "identity" => Sign::Identity,
                    other => return Err(format!("unknown signature '{other}'; use adhoc or identity")),
                };
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(options)
}

/// `cargo xtask app-bundle`.
pub fn run(args: &[String]) -> ExitCode {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    // Not a `#[cfg]`: the whole task is type-checked and linted on every OS.
    if !cfg!(target_os = "macos") {
        eprintln!("app-bundle builds on macOS only: Sucrose.app holds macOS programs and is signed with codesign.");
        return ExitCode::FAILURE;
    }
    match build(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("app-bundle: {message}");
            ExitCode::FAILURE
        }
    }
}

fn build(options: &Options) -> Result<(), String> {
    let identity = signing_identity(options.sign, std::env::var(IDENTITY_ENV).ok().as_deref())?;
    let root = crate::workspace_root();
    let target = crate::target_dir();
    let profile_dir = target.join(options.profile);
    let dylibs = dylib_names(&profile_dir.join("mpv"))?;
    let icon = root
        .join("apps")
        .join(SERVICE)
        .join("resources")
        .join("macos")
        .join("sucrose.icns");
    let version = LegacyVersion::from_cargo(env!("CARGO_PKG_VERSION")).map_err(|error| error.to_string())?;
    let plan = plan(&profile_dir, &icon, &dylibs, &license_files(&root), version);
    if let Some((from, _)) = plan.files.iter().find(|(from, _)| !from.is_file()) {
        let release = if options.profile == "release" { " --release" } else { "" };
        return Err(format!(
            "{} is missing: build the programs first, cargo build{release} -p {SERVICE} -p {PORTAL}",
            from.display()
        ));
    }

    let out = options.out.clone().unwrap_or_else(|| target.join("app"));
    fs::create_dir_all(&out).map_err(|error| format!("cannot create {}: {error}", out.display()))?;
    let bundle = out.join(BUNDLE_NAME);
    check_replaceable(&bundle)?;
    let staging = Staging::create(&out)?;
    let staged = staging.0.join(BUNDLE_NAME);
    assemble(&plan, &staged)?;
    for code in sign_order(&plan) {
        let path = staging.0.join(code);
        codesign(&["--force", "--timestamp=none", "--sign", &identity], &path, &identity)?;
    }
    codesign(&["--verify", "--deep", "--strict"], &staged, &identity)?;
    move_into_place(&staged, &bundle, &staging.0.join("previous.app"))?;
    println!("built {}", bundle.display());
    // What macOS will know the app by: with an ad hoc signature, a hash of this very build.
    print!(
        "{}",
        codesign(&["--display", "--requirements", "-"], &bundle, &identity)?
    );
    Ok(())
}

/// The dylibs of the `mpv` folder `fetch-engines` placed beside the programs, by name.
fn dylib_names(folder: &Path) -> Result<Vec<String>, String> {
    let missing = || {
        format!(
            "{} holds no {LIBMPV}: run cargo xtask fetch-engines --engine libmpv",
            folder.display()
        )
    };
    let entries = fs::read_dir(folder).map_err(|_| missing())?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", folder.display()))?;
        if let Some(name) = entry.file_name().to_str().filter(|name| is_plain_dylib_name(name)) {
            names.push(name.to_owned());
        }
    }
    names.sort();
    if names.iter().any(|name| name == LIBMPV) {
        Ok(names)
    } else {
        Err(missing())
    }
}

/// Whether the `Info.plist` text `plist` is of a bundle with Sucrose's identifier.
fn carries_identifier(plist: &str) -> bool {
    plist
        .split_once("<key>CFBundleIdentifier</key>")
        .and_then(|(_, rest)| rest.trim_start().strip_prefix("<string>"))
        .and_then(|rest| rest.split_once("</string>"))
        .is_some_and(|(identifier, _)| identifier == IDENTIFIER)
}

/// Whether `folder` holds only folders, at every depth: what a build cache brings back of a bundle whose files it left out,
/// so replacing it loses nothing. A link counts as a file, and what it names is never looked into.
fn holds_no_file(folder: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || !holds_no_file(&entry.path())? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Refuses anything at `bundle` that is neither a folder with Sucrose's own identifier in it nor a folder tree without a
/// single file: it is never replaced or deleted.
fn check_replaceable(bundle: &Path) -> Result<(), String> {
    match fs::symlink_metadata(bundle) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot read {}: {error}", bundle.display())),
        Ok(found)
            if found.is_dir()
                && (fs::read_to_string(bundle.join("Contents").join("Info.plist"))
                    .is_ok_and(|plist| carries_identifier(&plist))
                    || holds_no_file(bundle).unwrap_or(false)) =>
        {
            Ok(())
        }
        Ok(_) => Err(format!(
            "{} exists and is not a bundle of {IDENTIFIER}: it is left as it is; move it away or use --out",
            bundle.display()
        )),
    }
}

/// A folder of this run beside the bundle, where the new one is made and signed; removed when the run ends.
struct Staging(PathBuf);

impl Staging {
    fn create(out: &Path) -> Result<Self, String> {
        let path = out.join(format!(".app-bundle-{}", std::process::id()));
        // `create_dir`, not `create_dir_all`: a folder that is there already is not this run's, and it stays.
        fs::create_dir(&path).map_err(|error| format!("cannot create {}: {error}", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("app-bundle: cannot remove {}: {error}", self.0.display());
        }
    }
}

/// Writes the files of `plan` into the new folder `bundle`.
fn assemble(plan: &BundlePlan, bundle: &Path) -> Result<(), String> {
    let place = |to: &str| -> Result<PathBuf, String> {
        let path = bundle.join(to);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        Ok(path)
    };
    for (from, to) in &plan.files {
        fs::copy(from, place(to)?).map_err(|error| format!("cannot copy {}: {error}", from.display()))?;
    }
    for (to, text) in &plan.texts {
        fs::write(place(to)?, text).map_err(|error| format!("cannot write {to}: {error}"))?;
    }
    Ok(())
}

/// Renames `staged` to `bundle`. A bundle of Sucrose that is there moves to `previous` first and comes back when the
/// rename fails.
fn move_into_place(staged: &Path, bundle: &Path, previous: &Path) -> Result<(), String> {
    check_replaceable(bundle)?;
    let replaces = bundle.is_dir();
    if replaces {
        fs::rename(bundle, previous).map_err(|error| format!("cannot move {} away: {error}", bundle.display()))?;
    }
    fs::rename(staged, bundle).map_err(|error| {
        if replaces && let Err(back) = fs::rename(previous, bundle) {
            eprintln!("app-bundle: cannot put {} back: {back}", bundle.display());
        }
        format!("cannot move the new bundle to {}: {error}", bundle.display())
    })
}

/// Runs `codesign <args> <path>` and returns what it wrote to standard output.
fn codesign(args: &[&str], path: &Path, identity: &str) -> Result<String, String> {
    let output = Command::new(CODESIGN)
        .args(args)
        .arg(path)
        .output()
        .map_err(|error| format!("cannot run {CODESIGN}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "codesign failed on {}: {}",
            path.display(),
            redact(String::from_utf8_lossy(&output.stderr).trim(), identity)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder of this process, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-xtask-bundle-{}-{name}", std::process::id()));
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

    fn sample() -> BundlePlan {
        plan(
            Path::new("build"),
            Path::new("icon.icns"),
            &["libass.9.dylib".to_owned(), LIBMPV.to_owned()],
            &license_files(Path::new("root")),
            LegacyVersion::new(26, 11, 22, 1),
        )
    }

    fn text_of<'a>(plan: &'a BundlePlan, to: &str) -> &'a str {
        &plan
            .texts
            .iter()
            .find(|(name, _)| name == to)
            .expect("the text is planned")
            .1
    }

    /// The value after `key` in a property list: the text of a `<string>`, or `true`.
    fn value_of<'a>(plist: &'a str, key: &str) -> Option<&'a str> {
        let rest = plist.split_once(&format!("<key>{key}</key>"))?.1.trim_start();
        if rest.starts_with("<true/>") {
            return Some("true");
        }
        Some(rest.strip_prefix("<string>")?.split_once("</string>")?.0)
    }

    #[test]
    fn the_info_plist_has_the_identifier_the_minimum_and_no_graphics_switching() {
        let plan = sample();
        let plist = text_of(&plan, "Contents/Info.plist");
        for (key, value) in [
            ("CFBundleIdentifier", "dev.sucrose.Sucrose"),
            ("CFBundleExecutable", "sucrose"),
            ("CFBundleName", "Sucrose"),
            ("CFBundleDisplayName", "Sucrose"),
            ("CFBundlePackageType", "APPL"),
            ("CFBundleShortVersionString", "26.11.22"),
            ("CFBundleVersion", "26.11.22.1"),
            ("CFBundleIconFile", "sucrose"),
            ("LSUIElement", "true"),
            ("LSMinimumSystemVersion", "14.2"),
            ("LSApplicationCategoryType", "public.app-category.utilities"),
            ("NSHighResolutionCapable", "true"),
        ] {
            assert_eq!(value_of(plist, key), Some(value), "{key}");
        }
        assert!(!plist.contains("NSSupportsAutomaticGraphicsSwitching"), "D-16");
        assert!(!plist.contains("UsageDescription"), "no permission is asked yet");
        assert!(carries_identifier(plist));
    }

    #[test]
    fn the_bundle_holds_both_programs_the_dylibs_and_the_agent() {
        let plan = sample();
        let files: Vec<&str> = plan.files.iter().map(|(_, to)| to.as_str()).collect();
        assert_eq!(
            files,
            [
                "Contents/MacOS/sucrose",
                "Contents/MacOS/sucrose-portal",
                "Contents/Frameworks/mpv/libass.9.dylib",
                "Contents/Frameworks/mpv/libmpv.2.dylib",
                "Contents/Resources/sucrose.icns",
                "Contents/Resources/licenses/Sucrose-GPL-3.0.txt",
                "Contents/Resources/licenses/libmpv-macos-source-offer.txt",
                "Contents/Resources/licenses/libmpv-macos-licenses.md",
            ]
        );
        assert_eq!(plan.files[0].0, Path::new("build").join("sucrose"));
        assert_eq!(plan.files[3].0, Path::new("build").join("mpv").join("libmpv.2.dylib"));
        let texts: Vec<&str> = plan.texts.iter().map(|(to, _)| to.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Contents/Info.plist",
                "Contents/Library/LaunchAgents/dev.sucrose.Sucrose.login.plist"
            ]
        );
        assert_eq!(
            text_of(&plan, texts[1]),
            bundled_agent_plist("dev.sucrose.Sucrose.login")
        );
    }

    #[test]
    fn the_bundle_is_signed_inside_out() {
        assert_eq!(
            sign_order(&sample()),
            [
                "Sucrose.app/Contents/Frameworks/mpv/libass.9.dylib",
                "Sucrose.app/Contents/Frameworks/mpv/libmpv.2.dylib",
                "Sucrose.app/Contents/MacOS/sucrose-portal",
                "Sucrose.app/Contents/MacOS/sucrose",
                "Sucrose.app",
            ]
        );
    }

    #[test]
    fn a_signing_identity_must_be_a_sha1_and_is_not_printed() {
        let sha1 = "0123456789abcdef0123456789ABCDEF01234567";
        assert_eq!(signing_identity(Sign::AdHoc, Some(sha1)).as_deref(), Ok("-"));
        assert_eq!(signing_identity(Sign::Identity, Some(sha1)).as_deref(), Ok(sha1));
        for unset in [None, Some("")] {
            let message = signing_identity(Sign::Identity, unset).expect_err("unset");
            assert!(message.contains("is not set"), "{message}");
        }
        let long = format!("{sha1}0");
        for bad in [
            "Apple Development: Somebody",
            &sha1[1..],
            long.as_str(),
            "g123456789abcdef0123456789abcdef01234567",
        ] {
            let message = signing_identity(Sign::Identity, Some(bad)).expect_err("not a SHA-1");
            assert!(message.contains(IDENTITY_ENV) && !message.contains(bad), "{message}");
        }
        let output = format!("{}: no identity found", sha1.to_ascii_uppercase());
        assert_eq!(redact(&output, sha1), "<hidden>: no identity found");
        assert_eq!(redact("a-b", "-"), "a-b");
    }

    #[test]
    fn the_plists_are_well_formed_xml() {
        /// Every element is closed in order and no text holds a bare `&` or `<`.
        fn check(xml: &str) -> Result<usize, String> {
            let mut open: Vec<&str> = Vec::new();
            let mut elements = 0;
            let mut rest = xml;
            while let Some((text, after)) = rest.split_once('<') {
                if text.contains('&') && !["&amp;", "&lt;", "&gt;"].iter().any(|entity| text.contains(entity)) {
                    return Err(format!("a bare ampersand in {text:?}"));
                }
                let (tag, after) = after.split_once('>').ok_or("an open tag never ends")?;
                if tag.contains('<') {
                    return Err(format!("a bare < before {tag:?}"));
                }
                if let Some(name) = tag.strip_prefix('/') {
                    if open.pop() != Some(name) {
                        return Err(format!("</{name}> closes nothing"));
                    }
                } else if !tag.starts_with(['?', '!']) {
                    elements += 1;
                    if !tag.ends_with('/') {
                        open.push(tag.split_whitespace().next().ok_or("an empty tag")?);
                    }
                }
                rest = after;
            }
            if open.is_empty() && rest.trim().is_empty() {
                Ok(elements)
            } else {
                Err(format!("left open: {open:?}"))
            }
        }

        assert!(check("<a><b></a></b>").is_err(), "the matcher sees a wrong order");
        assert!(check("<a><b/>").is_err(), "the matcher sees a missing end");
        for (name, text) in &sample().texts {
            assert!(text.starts_with("<?xml "), "{name}");
            let elements = check(text).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(elements > 10, "{name}: {elements}");
        }
    }

    #[test]
    fn a_folder_tree_without_a_file_is_replaced() {
        let scratch = Scratch::new("emptied");
        let bundle = scratch.0.join("out").join(BUNDLE_NAME);
        let macos = bundle.join("Contents").join("MacOS");
        fs::create_dir_all(&macos).expect("create");
        fs::create_dir_all(bundle.join("Contents").join("Frameworks").join("mpv")).expect("create");
        assert!(check_replaceable(&bundle).is_ok());

        // One file anywhere makes it somebody's again.
        fs::write(macos.join("keep"), "theirs").expect("write");
        assert!(check_replaceable(&bundle).is_err());
        fs::remove_file(macos.join("keep")).expect("remove");

        let staged = scratch.0.join("staged").join(BUNDLE_NAME);
        fs::create_dir_all(staged.join("Contents")).expect("create");
        fs::write(
            staged.join("Contents").join("Info.plist"),
            info_plist("1.2.3", "1.2.3.4"),
        )
        .expect("write");
        move_into_place(&staged, &bundle, &scratch.0.join("previous.app")).expect("the emptied tree gives way");
        assert!(bundle.join("Contents").join("Info.plist").is_file());
    }

    #[test]
    fn an_existing_folder_is_replaced_only_when_it_is_sucroses() {
        let scratch = Scratch::new("replace");
        let source = scratch.0.join("program");
        fs::write(&source, "new").expect("write");
        let plan = BundlePlan {
            files: vec![(source, "Contents/MacOS/sucrose".to_owned())],
            texts: vec![("Contents/Info.plist".to_owned(), info_plist("1.2.3", "1.2.3.4"))],
        };
        let out = scratch.0.join("out");
        let bundle = out.join(BUNDLE_NAME);
        let other = info_plist("1.2.3", "1.2.3.4").replace(IDENTIFIER, "com.example.other");
        fs::create_dir_all(bundle.join("Contents")).expect("create");
        for foreign in [None, Some(other.as_str())] {
            if let Some(plist) = foreign {
                fs::write(bundle.join("Contents").join("Info.plist"), plist).expect("write");
            }
            fs::write(bundle.join("keep"), "theirs").expect("write");
            assert!(check_replaceable(&bundle).is_err());
            let staged = scratch.0.join("refused").join(BUNDLE_NAME);
            assemble(&plan, &staged).expect("assembles");
            assert!(move_into_place(&staged, &bundle, &scratch.0.join("previous.app")).is_err());
            assert_eq!(fs::read_to_string(bundle.join("keep")).expect("kept"), "theirs");
        }

        fs::write(
            bundle.join("Contents").join("Info.plist"),
            info_plist("0.0.1", "0.0.1.0"),
        )
        .expect("write");
        let staging = Staging::create(&out).expect("the staging folder");
        assert!(
            Staging::create(&out).is_err(),
            "a folder that is there is not taken over"
        );
        let staged = staging.0.join(BUNDLE_NAME);
        assemble(&plan, &staged).expect("assembles");
        move_into_place(&staged, &bundle, &staging.0.join("previous.app")).expect("replaces");
        drop(staging);
        let placed = fs::read_to_string(bundle.join("Contents").join("MacOS").join("sucrose")).expect("placed");
        assert_eq!(placed, "new");
        assert!(!bundle.join("keep").exists(), "the old bundle is gone");
        let left: Vec<_> = fs::read_dir(&out)
            .expect("read")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(left, [BUNDLE_NAME]);
    }

    #[test]
    fn the_options_are_read_and_anything_else_is_refused() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            parse_args(&args(&[])),
            Ok(Options {
                profile: "debug",
                out: None,
                sign: Sign::AdHoc
            })
        );
        assert_eq!(
            parse_args(&args(&[
                "--profile",
                "release",
                "--out",
                "target/app",
                "--sign",
                "identity"
            ])),
            Ok(Options {
                profile: "release",
                out: Some(PathBuf::from("target/app")),
                sign: Sign::Identity
            })
        );
        for bad in [
            &["--profile", "dist"][..],
            &["--sign", "developer"],
            &["--out"],
            &["--arch", "universal"],
        ] {
            assert!(parse_args(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_folder_without_libmpv_names_the_command_that_places_it() {
        let scratch = Scratch::new("dylibs");
        let message = dylib_names(&scratch.0.join("mpv")).expect_err("no folder");
        assert!(
            message.contains("cargo xtask fetch-engines --engine libmpv"),
            "{message}"
        );
        for name in ["libass.9.dylib", "notes.txt"] {
            fs::write(scratch.0.join(name), "x").expect("write");
        }
        assert!(dylib_names(&scratch.0).is_err(), "libmpv itself is missing");
        fs::write(scratch.0.join(LIBMPV), "x").expect("write");
        assert_eq!(
            dylib_names(&scratch.0),
            Ok(vec!["libass.9.dylib".to_owned(), LIBMPV.to_owned()])
        );
    }
}

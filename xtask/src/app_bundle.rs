//! `cargo xtask app-bundle`: the development `Sucrose.app` of macOS (06-CONTEXT D-31, D-33, D-35).
//!
//! The task builds nothing. It takes the two programs of `target/<profile>`, the libmpv set, libVLC with its plugins, the
//! CEF framework and the now playing reader `fetch-engines` placed beside them, lays out the bundle in a fresh folder,
//! signs it inside out and moves it into place. libVLC's files keep VideoLAN's signature where it verifies.
//! CEF gets the versioned form of a framework (`Versions/A` and links), which `codesign` wants and CEF's maker does not
//! ship, and one helper app whose program is a copy of `sucrose`. The layout, the property lists and the signing order
//! come from pure functions that are tested on every OS; the links and the signing need a Mac.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use sucrose_core::{language, version::LegacyVersion};
use sucrose_platform::autostart::{BUNDLED_AGENT_FILE, BUNDLED_AGENT_LABEL, bundled_agent_plist};

use crate::engines_mac::{FRAMEWORK, HELPER_APP, HELPER_NAME, SIDE_BUNDLE, helper_plist};
use crate::fetch_engines::{file_sha256, is_plain_dylib_name, macos_cef_dist};
use crate::localize::info_texts;
use crate::media_adapter;

const USAGE: &str = "usage: cargo xtask app-bundle [--profile debug|release] [--out <folder>] [--sign adhoc|identity]";

/// The name of the bundle.
const BUNDLE_NAME: &str = "Sucrose.app";
/// The bundle identifier (D-35): macOS keys privacy grants and the login item by it, so it never changes.
const IDENTIFIER: &str = "dev.sucrose.Sucrose";
/// The identifier of CEF's helper app inside the bundle. The one of the side bundle is another (docs/DECISIONS.md D-082).
const HELPER_IDENTIFIER: &str = "dev.sucrose.Sucrose.helper";
/// The binary of CEF's framework, and the file of its resources without which the framework is not one.
const CEF_BINARY: &str = "Chromium Embedded Framework";
const CEF_DATA: &str = "Resources/icudtl.dat";
/// The license texts of CEF, as its dist names them.
const CEF_LICENSES: [(&str, &str); 2] = [("LICENSE.txt", "CEF-LICENSE.txt"), ("CREDITS.html", "CEF-CREDITS.html")];
/// What fetches and places CEF, for the errors that need it.
const FETCH_CEF: &str = "cargo xtask fetch-engines --engine cef";
/// The oldest macOS Sucrose runs on (D-09).
pub(crate) const MINIMUM_SYSTEM: &str = "14.2";
/// The service, which is the program the bundle starts, and the Portal.
const SERVICE: &str = "sucrose";
const PORTAL: &str = "sucrose-portal";
/// The library the renderer loads; the other dylibs of the set are its dependencies.
const LIBMPV: &str = "libmpv.2.dylib";
/// libVLC, its core, and the folder of its plugins, in the `vlc` folder.
const VLC_LIBRARIES: [&str; 2] = ["libvlc.dylib", "libvlccore.dylib"];
const VLC_PLUGINS: &str = "plugins";
/// Where libVLC's files are inside the bundle, the folder the player and the run path of `sucrose` name.
const VLC_IN_BUNDLE: &str = "Contents/Frameworks/vlc/";
/// How many files one run of `codesign` is given.
const SIGN_AT_ONCE: usize = 50;
/// The SHA-1 of the certificate `--sign identity` signs with. Nothing else about a certificate is read.
const IDENTITY_ENV: &str = "SUCROSE_MAC_SIGN_IDENTITY";
const CODESIGN: &str = "/usr/bin/codesign";
/// How often the bundle is made before a signature that does not verify fails the task. In CI run 51733164595 the new
/// signature of CEF's framework did not verify on a hosted Intel Mac ("invalid signature (code or signature have been
/// modified)"), and the bundle made of the same files a few seconds later did. The cause is not known.
const TRIES: u32 = 2;

/// What the bundle is made of; every `to` is relative to the bundle and uses `/`.
#[derive(Debug, Default, PartialEq, Eq)]
struct BundlePlan {
    /// Files copied as they are, with their permissions.
    files: Vec<(PathBuf, String)>,
    /// Folder trees copied with their folders, links and modes.
    trees: Vec<(PathBuf, String)>,
    /// Files written from a text.
    texts: Vec<(String, String)>,
    /// Symbolic links made inside the bundle: where each one is, and what it names.
    links: Vec<(String, String)>,
    /// Nested code that is signed before the programs, in order: CEF's libraries, its framework and its helper app, then
    /// the now playing reader's framework and test client.
    nested: Vec<String>,
}

/// What the framework of the side bundle holds, by name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CefParts {
    /// The names at the root of the framework folder.
    entries: Vec<String>,
    /// The dylibs of its `Libraries` folder.
    libraries: Vec<String>,
}

/// The layout of `Sucrose.app` from the programs, the `mpv`, `vlc` and `media-remote` folders and the CEF framework of
/// `profile_dir`. Every file is named one by one, each framework as one tree, so nothing else of a build folder (debug
/// symbols, `.d` files) can come along.
fn plan(
    profile_dir: &Path,
    icon: &Path,
    dylibs: &[String],
    vlc: &[String],
    cef: &CefParts,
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
    files.extend(
        vlc.iter()
            .map(|name| (profile_dir.join("vlc").join(name), format!("{VLC_IN_BUNDLE}{name}"))),
    );
    let helper = format!("Contents/Frameworks/{HELPER_APP}");
    // A copy, never a link: CEF resolves the path it is given, so a link would start the program outside the helper app.
    files.push((
        profile_dir.join(SERVICE),
        format!("{helper}/Contents/MacOS/{HELPER_NAME}"),
    ));
    files.push((icon.to_path_buf(), "Contents/Resources/sucrose.icns".to_owned()));
    // The now playing reader (06-CONTEXT D-64 (10)): macOS's perl runs the script and loads the framework in a process of
    // its own, and the script's `test` starts the client. No program of Sucrose links or loads any of it.
    let reader = profile_dir.join(media_adapter::FOLDER);
    let reader_framework = format!("Contents/Frameworks/{}", media_adapter::FRAMEWORK);
    let reader_client = format!("Contents/Helpers/{}", media_adapter::TEST_CLIENT);
    files.push((
        reader.join(media_adapter::SCRIPT),
        format!("Contents/Resources/{}", media_adapter::SCRIPT),
    ));
    files.push((reader.join(media_adapter::TEST_CLIENT), reader_client.clone()));
    files.extend(
        licenses
            .iter()
            .map(|(from, name)| (from.clone(), format!("Contents/Resources/licenses/{name}"))),
    );
    let short = format!("{}.{}.{}", version.major, version.minor, version.build);
    let build = format!("{short}.{}", version.revision);
    let side = profile_dir
        .join("cef")
        .join(SIDE_BUNDLE)
        .join("Contents")
        .join("Frameworks")
        .join(FRAMEWORK);
    let framework = format!("Contents/Frameworks/{FRAMEWORK}");
    // A framework that is versioned already is copied as it is; the flat one of CEF's maker goes into `Versions/A`, with
    // the links the maker's README names.
    let (tree, links, libraries) = if cef.entries.iter().any(|name| name == "Versions") {
        (framework.clone(), Vec::new(), format!("{framework}/Libraries"))
    } else {
        let links = [(format!("{framework}/Versions/Current"), "A".to_owned())]
            .into_iter()
            .chain(
                cef.entries
                    .iter()
                    .map(|name| (format!("{framework}/{name}"), format!("Versions/A/{name}"))),
            )
            .collect();
        (
            format!("{framework}/Versions/A"),
            links,
            format!("{framework}/Versions/A/Libraries"),
        )
    };
    let nested = cef
        .libraries
        .iter()
        .map(|name| format!("{libraries}/{name}"))
        .chain([framework, helper.clone(), reader_framework.clone(), reader_client])
        .collect();
    BundlePlan {
        files,
        trees: vec![(side, tree), (reader.join(media_adapter::FRAMEWORK), reader_framework)],
        texts: [
            ("Contents/Info.plist".to_owned(), info_plist(&short, &build)),
            (
                format!("Contents/Library/LaunchAgents/{BUNDLED_AGENT_FILE}"),
                bundled_agent_plist(BUNDLED_AGENT_LABEL),
            ),
            (
                format!("{helper}/Contents/Info.plist"),
                helper_plist(HELPER_IDENTIFIER, &short, &build),
            ),
        ]
        .into_iter()
        .chain(info_strings())
        .collect(),
        links,
        nested,
    }
}

/// The license texts of the bundle: Sucrose's GPL-3.0, which is also the text the libmpv set is distributed under
/// (GPL-3.0-or-later), the source offer of that set and the license of each of its libraries, libVLC's source offer and
/// GPL text, the BSD-3-Clause text of the now playing reader, and CEF's license and credits from its dist.
fn license_files(root: &Path, cef_dist: &Path) -> Vec<(PathBuf, String)> {
    let of_xtask = |name: &str| (root.join("xtask").join("licenses").join(name), name.to_owned());
    let mut files = vec![
        (root.join("LICENSE"), "Sucrose-GPL-3.0.txt".to_owned()),
        of_xtask("libmpv-macos-source-offer.txt"),
        of_xtask("libmpv-macos-licenses.md"),
        of_xtask("libvlc-macos-source-offer.txt"),
        // VideoLAN's dmg holds no licence file: the GPL text of its Windows archive of the same version (D-082).
        (
            root.join("xtask").join("licenses").join("libvlc-COPYING.txt"),
            "libVLC-COPYING.txt".to_owned(),
        ),
        // The LICENSE of the pinned commit of mediaremote-adapter, byte for byte.
        of_xtask("mediaremote-adapter-LICENSE.txt"),
    ];
    files.extend(
        CEF_LICENSES
            .iter()
            .map(|(from, name)| (cef_dist.join(from), (*name).to_owned())),
    );
    files
}

/// `Info.plist` of the bundle: `version` is `YY.M.D`, `build` the same with the revision, both plain numbers. The process is
/// an agent with no Dock icon of its own (D-31). There is no `NSSupportsAutomaticGraphicsSwitching` (D-16). A permission
/// has its text only when a feature asks for it ([`INFO_TEXTS`]); the development region is English, so a language
/// without a text shows the English one (D-15). A wallpaper page may load http addresses, as URL wallpapers do on
/// Windows; App Transport Security stays on for everything that is not web content (D-57 (5)).
fn info_plist(version: &str, build: &str) -> String {
    let usage_texts = english_usage_texts();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>CFBundleInfoDictionaryVersion</key>\n\
\t<string>6.0</string>\n\
\t<key>CFBundleDevelopmentRegion</key>\n\
\t<string>en</string>\n\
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
{usage_texts}\
\t<key>NSAppTransportSecurity</key>\n\
\t<dict>\n\
\t\t<key>NSAllowsArbitraryLoadsInWebContent</key>\n\
\t\t<true/>\n\
\t</dict>\n\
</dict>\n\
</plist>\n"
    )
}

/// The usage texts of `Info.plist`: the keys of `xtask/locales/infoplist.yml` this build has a feature for, in the order
/// of that file. A text for a permission nothing asks for is left out. macOS may show a text of its own where it has no
/// use for ours (Input Monitoring).
pub(crate) const INFO_TEXTS: &[&str] = &[
    "NSAudioCaptureUsageDescription",
    "NSInputMonitoringUsageDescription",
    "NSMicrophoneUsageDescription",
    "NSCameraUsageDescription",
    "NSLocalNetworkUsageDescription",
    "NSDesktopFolderUsageDescription",
    "NSDocumentsFolderUsageDescription",
    "NSDownloadsFolderUsageDescription",
    "NSRemovableVolumesUsageDescription",
    "NSNetworkVolumesUsageDescription",
];

/// Further folder names a language's texts are written under too, as (folder, locale), where macOS did not pick the
/// folder of its code. None: 06-PROBE.md `d_lproj` has `de`, `zh-Hans` and `nb` picked on all four images.
const FURTHER_FOLDERS: [(&str, &str); 0] = [];

/// The folder of a language's texts in the bundle; macOS knows Sucrose's one Chinese as Simplified Chinese.
fn lproj(locale: &str) -> &str {
    if locale == "zh" { "zh-Hans" } else { locale }
}

/// The `InfoPlist.strings` of one language: the text of each key of [`INFO_TEXTS`].
fn strings_file(texts: &BTreeMap<String, String>) -> String {
    let quoted = |text: &str| {
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\r', "\\r")
            .replace('\n', "\\n")
    };
    INFO_TEXTS
        .iter()
        .filter_map(|&key| {
            texts
                .get(key)
                .map(|text| format!("\"{key}\" = \"{}\";\n", quoted(text)))
        })
        .collect()
}

/// The `InfoPlist.strings` files of the bundle, one for each language of Sucrose.
fn info_strings() -> Vec<(String, String)> {
    let texts = info_texts();
    let file = |folder: &str, locale: &str| {
        texts.get(locale).map(|texts| {
            (
                format!("Contents/Resources/{folder}.lproj/InfoPlist.strings"),
                strings_file(texts),
            )
        })
    };
    language::ALL
        .iter()
        .filter_map(|language| file(lproj(language.locale()), language.locale()))
        .chain(
            FURTHER_FOLDERS
                .iter()
                .filter_map(|&(folder, locale)| file(folder, locale)),
        )
        .collect()
}

/// The keys of [`INFO_TEXTS`] in English as entries of `Info.plist`, which macOS shows where no language's text fits.
fn english_usage_texts() -> String {
    let texts = info_texts();
    let escaped = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    INFO_TEXTS
        .iter()
        .filter_map(|&key| {
            let text = texts.get("en")?.get(key)?;
            Some(format!("\t<key>{key}</key>\n\t<string>{}</string>\n", escaped(text)))
        })
        .collect()
}

/// What `codesign` signs, in order, relative to the folder that holds the bundle: each library of libmpv and libVLC, CEF's
/// libraries, its framework and its helper app, the now playing reader's framework and test client, then the Portal, then
/// the service, then the bundle, which seals what is inside it. Code is signed before what contains it.
fn sign_order(plan: &BundlePlan) -> Vec<String> {
    let inside = |to: &str| format!("{BUNDLE_NAME}/{to}");
    let mut order: Vec<String> = plan
        .files
        .iter()
        .filter(|(_, to)| to.starts_with("Contents/Frameworks/mpv/") || to.starts_with(VLC_IN_BUNDLE))
        .map(|(_, to)| inside(to))
        .collect();
    order.extend(plan.nested.iter().map(|to| inside(to)));
    for program in [PORTAL, SERVICE] {
        order.push(inside(&format!("Contents/MacOS/{program}")));
    }
    order.push(BUNDLE_NAME.to_owned());
    order
}

/// Whether `code` of the signing order is one of libVLC's files.
fn is_libvlc(code: &str) -> bool {
    code.strip_prefix(BUNDLE_NAME)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|rest| rest.starts_with(VLC_IN_BUNDLE))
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
    let cef = cef_parts(
        &profile_dir
            .join("cef")
            .join(SIDE_BUNDLE)
            .join("Contents")
            .join("Frameworks")
            .join(FRAMEWORK),
    )?;
    let cef_dist = macos_cef_dist(std::env::consts::ARCH, &target)?;
    if let Some((from, _)) = CEF_LICENSES.iter().find(|(from, _)| !cef_dist.join(from).is_file()) {
        return Err(format!("{} is missing: run {FETCH_CEF}", cef_dist.join(from).display()));
    }
    let icon = root
        .join("apps")
        .join(SERVICE)
        .join("resources")
        .join("macos")
        .join("sucrose.icns");
    let version = LegacyVersion::from_cargo(env!("CARGO_PKG_VERSION")).map_err(|error| error.to_string())?;
    let vlc = vlc_parts(&profile_dir.join("vlc"))?;
    // `plan` names the reader's files: a build folder without them gets the command that makes them, not a cargo build.
    media_parts(&profile_dir.join(media_adapter::FOLDER))?;
    let plan = plan(
        &profile_dir,
        &icon,
        &dylibs,
        &vlc,
        &cef,
        &license_files(&root, &cef_dist),
        version,
    );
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
    let order = sign_order(&plan);
    let sources: Vec<Hashes> = plan
        .trees
        .iter()
        .map(|(from, _)| file_hashes(from))
        .collect::<Result<_, _>>()?;
    make_until_it_verifies(|number| {
        if number > 1 {
            fs::remove_dir_all(&staged).map_err(|error| format!("cannot remove {}: {error}", staged.display()))?;
        }
        assemble(&plan, &staged)?;
        // codesign would seal a damaged copy without a word.
        for ((from, to), source) in plan.trees.iter().zip(&sources) {
            if let Some(name) = first_difference(source, &file_hashes(&staged.join(to))?) {
                return Ok(Some(format!("{name} is not what it is in {}", from.display())));
            }
        }
        // libVLC's files come from VideoLAN signed, so only those whose signature does not verify are signed.
        let (vendor, own): (Vec<&String>, Vec<&String>) = order.iter().partition(|code| is_libvlc(code));
        let vendor: Vec<PathBuf> = vendor.iter().map(|code| staging.0.join(code)).collect();
        let signed = sign_what_does_not_verify(&vendor, &identity)?;
        println!(
            "libVLC: {} files keep a signature that verifies, {signed} signed",
            vendor.len() - signed
        );
        for code in own {
            let path = staging.0.join(code);
            codesign(&["--force", "--timestamp=none", "--sign", &identity], &path, &identity)?;
        }
        let Err(problem) = codesign(&["--verify", "--deep", "--strict"], &staged, &identity) else {
            return Ok(None);
        };
        say_what_does_not_verify(&order, &staging.0, &identity);
        for ((_, to), source) in plan.trees.iter().zip(&sources) {
            say_what_changed(source, &staged.join(to));
        }
        Ok(Some(problem))
    })?;
    move_into_place(&staged, &bundle, &staging.0.join("previous.app"))?;
    println!("built {}", bundle.display());
    // What macOS will know the app by: with an ad hoc signature, a hash of this very build.
    print!(
        "{}",
        codesign(&["--display", "--requirements", "-"], &bundle, &identity)?
    );
    Ok(())
}

/// Makes the bundle with `make` until its signature verifies, at most [`TRIES`] times. `make` gets the number of the try and
/// answers what is wrong with what it made, if anything; an error of its own ends the task at once.
fn make_until_it_verifies(mut make: impl FnMut(u32) -> Result<Option<String>, String>) -> Result<(), String> {
    let mut problem = String::new();
    for number in 1..=TRIES {
        match make(number)? {
            None => return Ok(()),
            Some(found) => {
                eprintln!("app-bundle: try {number} of {TRIES} is not good: {found}");
                problem = found;
            }
        }
    }
    Err(problem)
}

/// The SHA-256 of each file of a folder tree, by its path in the tree with `/`.
type Hashes = BTreeMap<String, String>;

/// Reads every file below `folder`; links are not followed and not listed.
fn file_hashes(folder: &Path) -> Result<Hashes, String> {
    fn add(folder: &Path, prefix: &str, hashes: &mut Hashes) -> Result<(), String> {
        let unreadable = |error: io::Error| format!("cannot read {}: {error}", folder.display());
        for entry in fs::read_dir(folder).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type().map_err(unreadable)?;
            if kind.is_dir() {
                add(&entry.path(), &format!("{name}/"), hashes)?;
            } else if kind.is_file() {
                hashes.insert(name, file_sha256(&entry.path())?);
            }
        }
        Ok(())
    }
    let mut hashes = Hashes::new();
    add(folder, "", &mut hashes)?;
    Ok(hashes)
}

/// The first file that `source` and `copy` do not both hold with the same content.
fn first_difference<'a>(source: &'a Hashes, copy: &'a Hashes) -> Option<&'a str> {
    source
        .iter()
        .find(|(name, hash)| copy.get(*name) != Some(*hash))
        .map(|(name, _)| name)
        .or_else(|| copy.keys().find(|name| !source.contains_key(*name)))
        .map(String::as_str)
}

/// Prints which code of `order` below `folder` does not verify by itself, asked twice, with its signature. Nothing may be
/// left to print: then the bundle failed once and every part of it verifies now.
fn say_what_does_not_verify(order: &[String], folder: &Path, identity: &str) {
    let mut good = true;
    for code in order {
        let path = folder.join(code);
        let verify = || codesign_says(&["--verify", "--strict", "--verbose=4"], &path, identity);
        let (verified, said) = verify();
        if verified {
            continue;
        }
        good = false;
        let (verified, again) = verify();
        eprintln!("app-bundle: {code} does not verify: {said}");
        eprintln!("app-bundle: {code} asked again: verified={verified} {again}");
        let (_, signature) = codesign_says(&["--display", "--verbose=4"], &path, identity);
        eprintln!("app-bundle: the signature of {code}: {signature}");
    }
    if good {
        eprintln!("app-bundle: every part of the bundle verifies by itself now");
    }
}

/// Prints the files of the signed tree `tree` that are not what they were in `source`, and those that read differently
/// twice in a row. Signing changes the code and adds its seal, and nothing else.
fn say_what_changed(source: &Hashes, tree: &Path) {
    let (first, second) = match (file_hashes(tree), file_hashes(tree)) {
        (Ok(first), Ok(second)) => (first, second),
        (Err(error), _) | (_, Err(error)) => {
            eprintln!("app-bundle: {error}");
            return;
        }
    };
    let of = |hashes: &Hashes, name: &str| hashes.get(name).cloned().unwrap_or_else(|| "none".to_owned());
    let mut names: Vec<&String> = source.keys().chain(first.keys()).chain(second.keys()).collect();
    names.sort();
    names.dedup();
    for name in names {
        let (before, now, again) = (of(source, name), of(&first, name), of(&second, name));
        if before != now || now != again {
            eprintln!("app-bundle: {name}: before signing {before}, now {now}, read again {again}");
        }
    }
}

/// Runs `codesign <args> <path>` and returns whether it succeeded and all it said.
fn codesign_says(args: &[&str], path: &Path, identity: &str) -> (bool, String) {
    match Command::new(CODESIGN).args(args).arg(path).output() {
        Ok(output) => {
            let said = [output.stdout, output.stderr].concat();
            let said = redact(String::from_utf8_lossy(&said).trim(), identity);
            (output.status.success(), said)
        }
        Err(error) => (false, format!("cannot run {CODESIGN}: {error}")),
    }
}

/// The dylibs of the `vlc` folder `fetch-engines` placed beside the programs, by their path in that folder: libVLC, its
/// core and every plugin (D-057 (8) of 06-CONTEXT). Anything else there, a plugin cache among it, stays behind.
fn vlc_parts(folder: &Path) -> Result<Vec<String>, String> {
    let missing = |what: &str| {
        format!(
            "{} holds no {what}: run cargo xtask fetch-engines --engine libvlc",
            folder.display()
        )
    };
    if let Some(name) = VLC_LIBRARIES.iter().find(|name| !folder.join(name).is_file()) {
        return Err(missing(name));
    }
    let plugins = folder.join(VLC_PLUGINS);
    let entries = fs::read_dir(&plugins).map_err(|_| missing(VLC_PLUGINS))?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", plugins.display()))?;
        if let Some(name) = entry.file_name().to_str().filter(|name| is_plain_dylib_name(name)) {
            names.push(format!("{VLC_PLUGINS}/{name}"));
        }
    }
    if names.is_empty() {
        return Err(missing("plugin"));
    }
    names.sort();
    Ok(VLC_LIBRARIES.map(str::to_owned).into_iter().chain(names).collect())
}

/// The three parts of the now playing reader `fetch-engines` placed beside the programs.
fn media_parts(folder: &Path) -> Result<(), String> {
    match media_adapter::missing_part(folder) {
        None => Ok(()),
        Some(part) => Err(format!(
            "{} holds no {part}: run cargo xtask fetch-engines --engine {}",
            folder.display(),
            media_adapter::NAME
        )),
    }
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

/// The names of the CEF framework `fetch-engines` placed in the side bundle of a build folder.
fn cef_parts(framework: &Path) -> Result<CefParts, String> {
    let missing = || format!("{} is not the CEF framework: run {FETCH_CEF}", framework.display());
    if !framework.join(CEF_BINARY).is_file() || !framework.join(CEF_DATA).is_file() {
        return Err(missing());
    }
    let names = |folder: &Path| -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        for entry in fs::read_dir(folder).map_err(|_| missing())? {
            let entry = entry.map_err(|error| format!("cannot read {}: {error}", folder.display()))?;
            if let Some(name) = entry.file_name().to_str().filter(|name| !name.starts_with('.')) {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    };
    let libraries = names(&framework.join("Libraries"))?
        .into_iter()
        .filter(|name| is_plain_dylib_name(name))
        .collect();
    Ok(CefParts {
        entries: names(framework)?,
        libraries,
    })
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
        copy_file(from, &place(to)?).map_err(|error| format!("cannot copy {}: {error}", from.display()))?;
    }
    for (from, to) in &plan.trees {
        copy_tree_with_links(from, &place(to)?).map_err(|error| format!("cannot copy {}: {error}", from.display()))?;
    }
    for (to, text) in &plan.texts {
        fs::write(place(to)?, text).map_err(|error| format!("cannot write {to}: {error}"))?;
    }
    for (at, target) in &plan.links {
        make_link(Path::new(target), &place(at)?).map_err(|error| format!("cannot link {at}: {error}"))?;
    }
    Ok(())
}

/// Copies a file with its mode, byte by byte. `fs::copy` clones on APFS: the copy shares its blocks with a file of the
/// build folder until one of the two is written, and `codesign` rewrites it at once. The one signature that did not verify
/// ([`TRIES`]) was of a clone; whether that was the cause is not known.
fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    let mut copy = fs::File::create(to)?;
    io::copy(&mut source, &mut copy)?;
    copy.set_permissions(source.metadata()?.permissions())
}

/// Copies a folder tree as it is: folders (empty ones too), files with their modes ([`copy_file`]) and symbolic links with
/// the target they name, never followed: a followed link would break a framework's signature.
pub(crate) fn copy_tree_with_links(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let destination = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            make_link(&fs::read_link(entry.path())?, &destination)?;
        } else if kind.is_dir() {
            copy_tree_with_links(&entry.path(), &destination)?;
        } else {
            copy_file(&entry.path(), &destination)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn make_link(target: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

/// The task runs on macOS only; elsewhere a link is an error, because making one on Windows needs a privilege.
#[cfg(not(unix))]
pub(crate) fn make_link(_target: &Path, at: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        format!("a link is made on macOS only: {}", at.display()),
    ))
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

/// Signs those of `paths` whose signature does not verify, [`SIGN_AT_ONCE`] of them to a run of `codesign`, and returns how
/// many it signed. A signature that holds stays: making it again would change the file, and a plugin cache made of
/// libVLC's files goes by their times.
fn sign_what_does_not_verify(paths: &[PathBuf], identity: &str) -> Result<usize, String> {
    const VERIFY: [&str; 2] = ["--verify", "--strict"];
    let mut signed = 0;
    for batch in paths.chunks(SIGN_AT_ONCE) {
        let batch: Vec<&Path> = batch.iter().map(PathBuf::as_path).collect();
        if codesign_all(&VERIFY, &batch, identity).is_ok() {
            continue;
        }
        let unverified: Vec<&Path> = batch
            .into_iter()
            .filter(|path| codesign(&VERIFY, path, identity).is_err())
            .collect();
        if !unverified.is_empty() {
            codesign_all(
                &["--force", "--timestamp=none", "--sign", identity],
                &unverified,
                identity,
            )?;
            signed += unverified.len();
        }
    }
    Ok(signed)
}

/// Runs `codesign <args> <path>` and returns what it wrote to standard output.
fn codesign(args: &[&str], path: &Path, identity: &str) -> Result<String, String> {
    codesign_all(args, &[path], identity)
}

/// [`codesign`] with several paths in one run.
fn codesign_all(args: &[&str], paths: &[&Path], identity: &str) -> Result<String, String> {
    let output = Command::new(CODESIGN)
        .args(args)
        .args(paths)
        .output()
        .map_err(|error| format!("cannot run {CODESIGN}: {error}"))?;
    if !output.status.success() {
        let first = paths
            .first()
            .map_or_else(String::new, |path| path.display().to_string());
        let more = match paths.len() {
            0 | 1 => String::new(),
            count => format!(" and {} more", count - 1),
        };
        return Err(format!(
            "codesign failed on {first}{more}: {}",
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

    /// The names of the flat framework CEF's maker ships.
    fn flat_cef() -> CefParts {
        CefParts {
            entries: [CEF_BINARY, "Libraries", "Resources"].map(str::to_owned).to_vec(),
            libraries: ["libEGL.dylib", "libGLESv2.dylib"].map(str::to_owned).to_vec(),
        }
    }

    fn sample() -> BundlePlan {
        plan(
            Path::new("build"),
            Path::new("icon.icns"),
            &["libass.9.dylib".to_owned(), LIBMPV.to_owned()],
            &[],
            &flat_cef(),
            &license_files(Path::new("root"), Path::new("dist")),
            LegacyVersion::new(26, 11, 22, 1),
        )
    }

    const FRAMEWORK_IN: &str = "Contents/Frameworks/Chromium Embedded Framework.framework";
    const HELPER_IN: &str = "Contents/Frameworks/Sucrose Helper.app";

    /// Writes `text` to the file `name` below `folder`, with its folders.
    fn put(folder: &Path, name: &str, text: &str) {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().expect("a parent")).expect("create");
        fs::write(file, text).expect("write");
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
        assert!(carries_identifier(plist));
    }

    /// The ten questions macOS may put in Sucrose's name, each with its English words (06-UI-SPEC, D-65 (7)), in the
    /// order of the file.
    const QUESTIONS: [(&str, &str); 10] = [
        (
            "NSAudioCaptureUsageDescription",
            "Sucrose listens to your Mac's sound so audio-reactive wallpapers can move with the music. It doesn't record or keep the sound.",
        ),
        (
            "NSInputMonitoringUsageDescription",
            "Sucrose passes your key presses to an interactive wallpaper that asks for them. Sucrose itself doesn't store or send what you type.",
        ),
        (
            "NSMicrophoneUsageDescription",
            "Sucrose gives the microphone to a web wallpaper that asks for it. macOS also asks this when a wallpaper plays sound on a device with a microphone, such as a headset; the sound plays whatever you answer. Sucrose itself doesn't record or keep the sound.",
        ),
        (
            "NSCameraUsageDescription",
            "Sucrose gives the camera to a web wallpaper that asks for it. Sucrose itself doesn't record or keep the picture.",
        ),
        (
            "NSLocalNetworkUsageDescription",
            "Sucrose opens web addresses on your local network, such as a home automation panel, when a wallpaper uses one.",
        ),
        (
            "NSDesktopFolderUsageDescription",
            "Sucrose reads the wallpapers in your library when you keep it in your Desktop folder.",
        ),
        (
            "NSDocumentsFolderUsageDescription",
            "Sucrose reads the wallpapers in your library when you keep it in your Documents folder.",
        ),
        (
            "NSDownloadsFolderUsageDescription",
            "Sucrose reads the wallpapers in your library when you keep it in your Downloads folder.",
        ),
        (
            "NSRemovableVolumesUsageDescription",
            "Sucrose reads the wallpapers in your library when you keep it on a removable drive.",
        ),
        (
            "NSNetworkVolumesUsageDescription",
            "Sucrose reads the wallpapers in your library when you keep it on a network drive.",
        ),
    ];

    #[test]
    fn every_text_has_its_feature_and_the_helper_has_none() {
        assert_eq!(INFO_TEXTS, QUESTIONS.map(|(key, _)| key));

        let plan = sample();
        let plist = text_of(&plan, "Contents/Info.plist");
        for key in INFO_TEXTS {
            assert!(plist.contains(&format!("<key>{key}</key>")), "{key}");
        }
        assert_eq!(plist.matches("UsageDescription</key>").count(), INFO_TEXTS.len());

        // CEF's helper app asks nothing in its own name.
        let helper = text_of(&plan, &format!("{HELPER_IN}/Contents/Info.plist"));
        assert!(!helper.contains("UsageDescription"), "{helper}");
    }

    #[test]
    fn a_strings_file_escapes_quotes_backslashes_and_line_ends() {
        let text = "a \"quote\", a back\\slash,\r\ntwo lines and an é";
        let texts = BTreeMap::from([("NSAudioCaptureUsageDescription".to_owned(), text.to_owned())]);

        assert_eq!(
            strings_file(&texts),
            "\"NSAudioCaptureUsageDescription\" = \"a \\\"quote\\\", a back\\\\slash,\\r\\ntwo lines and an é\";\n"
        );
    }

    #[test]
    fn the_bundle_says_in_every_language_why_it_asks() {
        let plan = sample();
        let strings: Vec<&str> = plan
            .texts
            .iter()
            .map(|(to, _)| to.as_str())
            .filter(|to| to.ends_with("InfoPlist.strings"))
            .collect();
        assert_eq!(strings.len(), 25 + FURTHER_FOLDERS.len(), "{strings:?}");
        let texts = info_texts();
        let english = strings_file(&texts["en"]);
        for language in language::ALL {
            let folder = if language.locale() == "zh" {
                "zh-Hans"
            } else {
                language.locale()
            };
            let file = text_of(&plan, &format!("Contents/Resources/{folder}.lproj/InfoPlist.strings"));
            assert_eq!(file, strings_file(&texts[language.locale()]), "{folder}");
            let lines: Vec<&str> = file.lines().collect();
            assert_eq!(lines.len(), QUESTIONS.len(), "{folder}: {file}");
            for (line, (key, _)) in lines.iter().zip(QUESTIONS) {
                assert!(line.starts_with(&format!("\"{key}\" = \"")), "{folder}: {line}");
                assert!(line.contains("Sucrose"), "{folder}: {line}");
                if language.locale() != "en" {
                    assert!(
                        !english.lines().any(|other| other == *line),
                        "{folder} is English: {line}"
                    );
                }
            }
        }
        for (folder, locale) in FURTHER_FOLDERS {
            let file = text_of(&plan, &format!("Contents/Resources/{folder}.lproj/InfoPlist.strings"));
            assert_eq!(file, strings_file(&texts[locale]), "{folder}");
        }
        assert!(strings.contains(&"Contents/Resources/nb.lproj/InfoPlist.strings"));
        assert!(!strings.contains(&"Contents/Resources/zh.lproj/InfoPlist.strings"));

        let plist = text_of(&plan, "Contents/Info.plist");
        assert_eq!(value_of(plist, "CFBundleDevelopmentRegion"), Some("en"));
        for (key, words) in QUESTIONS {
            assert_eq!(value_of(plist, key), Some(words), "{key}");
        }
    }

    #[test]
    fn only_web_content_may_load_http() {
        let plist = info_plist("1.2.3", "1.2.3.4");
        let dictionary = plist
            .split_once("<key>NSAppTransportSecurity</key>")
            .and_then(|(_, rest)| rest.split_once("<dict>"))
            .and_then(|(_, rest)| rest.split_once("</dict>"))
            .map(|(inside, _)| inside)
            .expect("an App Transport Security dictionary");
        let words: Vec<&str> = dictionary.split_whitespace().collect();
        assert_eq!(
            words,
            ["<key>NSAllowsArbitraryLoadsInWebContent</key>", "<true/>"],
            "this one key and no other"
        );
        assert_eq!(plist.matches("<key>NSAppTransportSecurity</key>").count(), 1);
        assert!(
            !plist.contains("<key>NSAllowsArbitraryLoads</key>"),
            "http for web pages only, never for every load"
        );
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
                "Contents/Frameworks/Sucrose Helper.app/Contents/MacOS/Sucrose Helper",
                "Contents/Resources/sucrose.icns",
                "Contents/Resources/mediaremote-adapter.pl",
                "Contents/Helpers/MediaRemoteAdapterTestClient",
                "Contents/Resources/licenses/Sucrose-GPL-3.0.txt",
                "Contents/Resources/licenses/libmpv-macos-source-offer.txt",
                "Contents/Resources/licenses/libmpv-macos-licenses.md",
                "Contents/Resources/licenses/libvlc-macos-source-offer.txt",
                "Contents/Resources/licenses/libVLC-COPYING.txt",
                "Contents/Resources/licenses/mediaremote-adapter-LICENSE.txt",
                "Contents/Resources/licenses/CEF-LICENSE.txt",
                "Contents/Resources/licenses/CEF-CREDITS.html",
            ]
        );
        assert_eq!(plan.files[0].0, Path::new("build").join("sucrose"));
        assert_eq!(plan.files[3].0, Path::new("build").join("mpv").join("libmpv.2.dylib"));
        // The strings files of the 25 languages have a test of their own.
        let texts: Vec<&str> = plan
            .texts
            .iter()
            .map(|(to, _)| to.as_str())
            .filter(|to| !to.ends_with("InfoPlist.strings"))
            .collect();
        assert_eq!(
            texts,
            [
                "Contents/Info.plist",
                "Contents/Library/LaunchAgents/dev.sucrose.Sucrose.login.plist",
                "Contents/Frameworks/Sucrose Helper.app/Contents/Info.plist"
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
                "Sucrose.app/Contents/Frameworks/Chromium Embedded Framework.framework/Versions/A/Libraries/libEGL.dylib",
                "Sucrose.app/Contents/Frameworks/Chromium Embedded Framework.framework/Versions/A/Libraries/libGLESv2.dylib",
                "Sucrose.app/Contents/Frameworks/Chromium Embedded Framework.framework",
                "Sucrose.app/Contents/Frameworks/Sucrose Helper.app",
                "Sucrose.app/Contents/Frameworks/MediaRemoteAdapter.framework",
                "Sucrose.app/Contents/Helpers/MediaRemoteAdapterTestClient",
                "Sucrose.app/Contents/MacOS/sucrose-portal",
                "Sucrose.app/Contents/MacOS/sucrose",
                "Sucrose.app",
            ]
        );
    }

    #[test]
    fn the_bundle_holds_cef_with_one_helper_app() {
        let scratch = Scratch::new("cef");
        let build = scratch.0.join("build");
        let dist = scratch.0.join("dist");
        let side = build
            .join("cef")
            .join(SIDE_BUNDLE)
            .join("Contents")
            .join("Frameworks")
            .join(FRAMEWORK);
        let message = cef_parts(&side).expect_err("nothing placed");
        assert!(message.contains(FETCH_CEF), "{message}");
        for name in [
            CEF_BINARY,
            CEF_DATA,
            "Libraries/libEGL.dylib",
            "Libraries/vk_swiftshader_icd.json",
        ] {
            put(&side, name, name);
        }
        for name in ["sucrose", "sucrose-portal", "mpv/libmpv.2.dylib"] {
            put(&build, name, name);
        }
        for (from, _) in CEF_LICENSES {
            put(&dist, from, from);
        }
        put(&scratch.0, "icon.icns", "icon");
        for name in [
            "LICENSE",
            "xtask/licenses/libmpv-macos-source-offer.txt",
            "xtask/licenses/libmpv-macos-licenses.md",
            "xtask/licenses/libvlc-macos-source-offer.txt",
            "xtask/licenses/libvlc-COPYING.txt",
            "xtask/licenses/mediaremote-adapter-LICENSE.txt",
        ] {
            put(&scratch.0, name, name);
        }
        for part in READER_PARTS {
            put(&build.join("media-remote"), part, part);
        }

        let cef = cef_parts(&side).expect("the framework");
        assert_eq!(cef.entries, [CEF_BINARY, "Libraries", "Resources"]);
        assert_eq!(cef.libraries, ["libEGL.dylib"], "only the dylibs are signed");
        let plan = plan(
            &build,
            &scratch.0.join("icon.icns"),
            &[LIBMPV.to_owned()],
            &[],
            &cef,
            &license_files(&scratch.0, &dist),
            LegacyVersion::new(26, 11, 22, 1),
        );

        let helper = format!("{HELPER_IN}/Contents/MacOS/Sucrose Helper");
        assert!(
            plan.files.contains(&(build.join("sucrose"), helper.clone())),
            "the helper's program is a copy of sucrose"
        );
        let helpers = plan.files.iter().filter(|(_, to)| to.contains(".app/")).count();
        assert_eq!(helpers, 1, "one helper app for every kind of child process");
        let plist = text_of(&plan, &format!("{HELPER_IN}/Contents/Info.plist"));
        for (key, value) in [
            ("CFBundleIdentifier", "dev.sucrose.Sucrose.helper"),
            ("CFBundleExecutable", "Sucrose Helper"),
            ("CFBundleName", "Sucrose Helper"),
            ("CFBundlePackageType", "APPL"),
            ("LSUIElement", "true"),
        ] {
            assert_eq!(value_of(plist, key), Some(value), "{key}");
        }
        let reader = build.join("media-remote").join("MediaRemoteAdapter.framework");
        assert_eq!(
            plan.trees,
            [
                (side, format!("{FRAMEWORK_IN}/Versions/A")),
                (reader, READER_IN.to_owned()),
            ]
        );
        let links: Vec<(&str, &str)> = plan
            .links
            .iter()
            .map(|(at, target)| {
                let at = at.strip_prefix(FRAMEWORK_IN).expect("inside the framework");
                (at, target.as_str())
            })
            .collect();
        assert_eq!(
            links,
            [
                ("/Versions/Current", "A"),
                ("/Chromium Embedded Framework", "Versions/A/Chromium Embedded Framework"),
                ("/Libraries", "Versions/A/Libraries"),
                ("/Resources", "Versions/A/Resources"),
            ]
        );
        for (_, name) in CEF_LICENSES {
            let to = format!("Contents/Resources/licenses/{name}");
            assert!(plan.files.iter().any(|(_, placed)| *placed == to), "{name}");
        }

        // Making the links needs a Unix host; the task itself runs on macOS only.
        if cfg!(unix) {
            let bundle = scratch.0.join("out").join(BUNDLE_NAME);
            assemble(&plan, &bundle).expect("assembles");
            let framework = bundle.join(FRAMEWORK_IN);
            for through_a_link in [
                CEF_BINARY,
                CEF_DATA,
                "Libraries/libEGL.dylib",
                "Versions/Current/Resources",
            ] {
                assert!(framework.join(through_a_link).exists(), "{through_a_link}");
            }
            assert_eq!(fs::read_to_string(bundle.join(&helper)).expect("the helper"), "sucrose");
        }

        // A framework that is versioned already is copied as it is.
        let versioned = CefParts {
            entries: [CEF_BINARY, "Libraries", "Resources", "Versions"]
                .map(str::to_owned)
                .to_vec(),
            ..flat_cef()
        };
        let plan = super::plan(
            &build,
            Path::new("icon.icns"),
            &[],
            &[],
            &versioned,
            &[],
            LegacyVersion::new(26, 11, 22, 1),
        );
        assert_eq!(plan.trees[0].1, FRAMEWORK_IN);
        assert!(plan.links.is_empty());
        assert_eq!(plan.nested[0], format!("{FRAMEWORK_IN}/Libraries/libEGL.dylib"));
    }

    #[test]
    fn the_bundle_holds_libvlc_with_every_plugin() {
        let scratch = Scratch::new("vlc");
        let build = scratch.0.join("build");
        let folder = build.join("vlc");
        let fetch = "cargo xtask fetch-engines --engine libvlc";
        let message = vlc_parts(&folder).expect_err("nothing placed");
        assert!(message.contains(fetch), "{message}");
        assert!(message.contains(&folder.display().to_string()), "{message}");

        for name in [
            "libvlc.dylib",
            "libvlccore.dylib",
            "plugins/libaccess_plugin.dylib",
            "plugins/libvout_plugin.dylib",
            "plugins/plugins.dat",
        ] {
            put(&folder, name, name);
        }
        let vlc = vlc_parts(&folder).expect("libVLC");
        assert_eq!(
            vlc,
            [
                "libvlc.dylib",
                "libvlccore.dylib",
                "plugins/libaccess_plugin.dylib",
                "plugins/libvout_plugin.dylib",
            ],
            "both libraries and every plugin, and nothing else"
        );

        let root = scratch.0.join("root");
        let plan = plan(
            &build,
            Path::new("icon.icns"),
            &[LIBMPV.to_owned()],
            &vlc,
            &flat_cef(),
            &license_files(&root, Path::new("dist")),
            LegacyVersion::new(26, 11, 22, 1),
        );
        let order = sign_order(&plan);
        let at = |name: &str| {
            let path = format!("{BUNDLE_NAME}/{name}");
            order
                .iter()
                .position(|code| *code == path)
                .unwrap_or_else(|| panic!("{path} is not signed"))
        };
        for name in &vlc {
            let to = format!("Contents/Frameworks/vlc/{name}");
            let copied: Vec<&Path> = plan
                .files
                .iter()
                .filter(|(_, planned)| *planned == to)
                .map(|(from, _)| from.as_path())
                .collect();
            assert_eq!(copied, [folder.join(name)], "{to} once");
            assert!(
                at(&to) < at("Contents/MacOS/sucrose"),
                "{to} is signed before the programs"
            );
            assert!(at(&to) < order.len() - 1, "{to} is signed before the app");
            assert_eq!(
                order.iter().filter(|code| code.ends_with(&to)).count(),
                1,
                "{to} is signed once"
            );
        }
        let placed = plan
            .files
            .iter()
            .filter(|(_, to)| to.starts_with("Contents/Frameworks/vlc/"))
            .count();
        assert_eq!(placed, vlc.len());
        for name in ["libVLC-COPYING.txt", "libvlc-macos-source-offer.txt"] {
            let to = format!("Contents/Resources/licenses/{name}");
            assert!(
                plan.files
                    .iter()
                    .any(|(from, planned)| *planned == to && from.starts_with(root.join("xtask").join("licenses"))),
                "{to}"
            );
        }

        fs::remove_dir_all(folder.join("plugins")).expect("remove the plugins");
        assert!(vlc_parts(&folder).expect_err("no plugin").contains(fetch));
        put(&folder, "plugins/libaccess_plugin.dylib", "x");
        fs::remove_file(folder.join("libvlccore.dylib")).expect("remove the core");
        assert!(vlc_parts(&folder).expect_err("no core").contains(fetch));
    }

    #[test]
    fn the_framework_and_the_helper_are_signed_before_the_app() {
        let order = sign_order(&sample());
        let at = |name: &str| {
            let path = format!("{BUNDLE_NAME}/{name}");
            order
                .iter()
                .position(|code| *code == path)
                .unwrap_or_else(|| panic!("{path} is not signed"))
        };
        let framework = at(FRAMEWORK_IN);
        let helper = at(HELPER_IN);
        for library in ["libEGL.dylib", "libGLESv2.dylib"] {
            assert!(at(&format!("{FRAMEWORK_IN}/Versions/A/Libraries/{library}")) < framework);
        }
        assert!(framework < helper && helper < at("Contents/MacOS/sucrose"));
        assert_eq!(order.last().map(String::as_str), Some(BUNDLE_NAME), "the app last");
        assert!(
            !order.iter().any(|code| code.ends_with("Contents/MacOS/Sucrose Helper")),
            "the helper's program is signed with its app"
        );
    }

    const READER_IN: &str = "Contents/Frameworks/MediaRemoteAdapter.framework";
    const READER_CLIENT_IN: &str = "Contents/Helpers/MediaRemoteAdapterTestClient";
    /// The three parts of the now playing reader, below its folder of a build.
    const READER_PARTS: [&str; 3] = [
        "mediaremote-adapter.pl",
        "MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter",
        "MediaRemoteAdapterTestClient",
    ];

    #[test]
    fn the_bundle_holds_the_media_reader_and_its_license() {
        let plan = sample();
        let reader = Path::new("build").join("media-remote");
        let from_of = |to: &str| {
            plan.files
                .iter()
                .find(|(_, planned)| planned == to)
                .map(|(from, _)| from.clone())
        };
        assert_eq!(
            from_of("Contents/Resources/mediaremote-adapter.pl"),
            Some(reader.join("mediaremote-adapter.pl"))
        );
        assert_eq!(
            from_of(READER_CLIENT_IN),
            Some(reader.join("MediaRemoteAdapterTestClient"))
        );
        assert_eq!(
            plan.trees.last(),
            Some(&(reader.join("MediaRemoteAdapter.framework"), READER_IN.to_owned())),
            "behind CEF's tree, with its links"
        );

        let license = "mediaremote-adapter-LICENSE.txt";
        assert_eq!(
            from_of(&format!("Contents/Resources/licenses/{license}")),
            Some(Path::new("root").join("xtask").join("licenses").join(license))
        );
        // Byte for byte the LICENSE of the pinned commit.
        let committed = crate::workspace_root().join("xtask").join("licenses").join(license);
        assert_eq!(
            file_sha256(&committed).as_deref(),
            Ok("a489c16a6be195584fa0b35e28fca54abc8492eb0cc05d851dd24f522f4900a2")
        );

        let scratch = Scratch::new("media");
        let folder = scratch.0.join("media-remote");
        let command = "cargo xtask fetch-engines --engine mediaremote-adapter";
        let message = media_parts(&folder).expect_err("nothing placed");
        assert!(message.contains(command), "{message}");
        for part in READER_PARTS {
            put(&folder, part, part);
        }
        assert_eq!(media_parts(&folder), Ok(()));
        for part in READER_PARTS {
            fs::remove_file(folder.join(part)).expect("remove");
            let message = media_parts(&folder).expect_err(part);
            assert!(message.contains(command) && message.contains(part), "{message}");
            put(&folder, part, part);
        }
    }

    #[test]
    fn the_media_reader_is_signed_before_the_app() {
        let order = sign_order(&sample());
        let at = |name: &str| {
            let path = format!("{BUNDLE_NAME}/{name}");
            let found: Vec<usize> = (0..order.len()).filter(|&at| order[at] == path).collect();
            assert_eq!(found.len(), 1, "{path} is signed once");
            found[0]
        };
        for code in [READER_IN, READER_CLIENT_IN] {
            assert!(at(HELPER_IN) < at(code), "{code} stands behind CEF's helper app");
            assert!(
                at(code) < at("Contents/MacOS/sucrose-portal"),
                "{code} before the programs"
            );
        }
        assert!(
            !order.iter().any(|code| code.ends_with(".pl")),
            "the script is sealed as a resource"
        );
    }

    #[test]
    fn a_bundle_whose_signature_does_not_verify_is_made_again_once() {
        let made = |answers: &[Result<Option<&str>, &str>]| {
            let mut numbers = Vec::new();
            let result = make_until_it_verifies(|number| {
                numbers.push(number);
                answers[numbers.len() - 1]
                    .map(|problem| problem.map(str::to_owned))
                    .map_err(str::to_owned)
            });
            (result, numbers)
        };
        assert_eq!(made(&[Ok(None)]), (Ok(()), vec![1]));
        assert_eq!(made(&[Ok(Some("modified")), Ok(None)]), (Ok(()), vec![1, 2]));
        assert_eq!(
            made(&[Ok(Some("modified")), Ok(Some("modified again"))]),
            (Err("modified again".to_owned()), vec![1, 2])
        );
        assert_eq!(made(&[Err("no codesign")]), (Err("no codesign".to_owned()), vec![1]));
    }

    #[test]
    fn a_copy_that_differs_from_its_source_is_named() {
        let scratch = Scratch::new("hashes");
        let (from, to) = (scratch.0.join("from"), scratch.0.join("to"));
        put(&from, "Binary", "code");
        put(&from, "Resources/en.lproj/locale.pak", "words");
        copy_tree_with_links(&from, &to).expect("copied");
        let source = file_hashes(&from).expect("readable");
        let names: Vec<&str> = source.keys().map(String::as_str).collect();
        assert_eq!(names, ["Binary", "Resources/en.lproj/locale.pak"]);
        let now = || file_hashes(&to).expect("readable");
        assert_eq!(first_difference(&source, &now()), None);

        put(&to, "Resources/seal", "new");
        assert_eq!(
            first_difference(&source, &now()),
            Some("Resources/seal"),
            "a file too many"
        );
        put(&to, "Binary", "code, signed");
        assert_eq!(first_difference(&source, &now()), Some("Binary"));
        fs::remove_file(to.join("Binary")).expect("removed");
        assert_eq!(
            first_difference(&source, &now()),
            Some("Binary"),
            "a file that is missing"
        );
    }

    #[test]
    fn a_copied_tree_keeps_its_folders_files_and_empty_folders() {
        let scratch = Scratch::new("tree");
        let from = scratch.0.join("from");
        put(&from, "Resources/en.lproj/locale.pak", "pak");
        put(&from, CEF_BINARY, "binary");
        fs::create_dir_all(from.join("Resources").join("empty.lproj")).expect("create");

        let to = scratch.0.join("to").join("Versions").join("A");
        copy_tree_with_links(&from, &to).expect("copied");

        let read = |name: &str| fs::read_to_string(to.join(name)).expect(name);
        assert_eq!(read("Resources/en.lproj/locale.pak"), "pak");
        assert_eq!(read(CEF_BINARY), "binary");
        assert!(to.join("Resources").join("empty.lproj").is_dir());
        assert_eq!(fs::read_dir(to.join("Resources")).expect("read").count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_copied_tree_keeps_its_links_and_modes() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let scratch = Scratch::new("links");
        let from = scratch.0.join("from");
        put(&from, "Versions/A/Program", "program");
        put(&from, "Versions/A/Libraries/libEGL.dylib", "library");
        put(&from, "Versions/A/Resources/Info.plist", "plist");
        let program = from.join("Versions/A/Program");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("mode");
        symlink("A", from.join("Versions/Current")).expect("link");
        for name in ["Program", "Libraries", "Resources"] {
            symlink(format!("Versions/Current/{name}"), from.join(name)).expect("link");
        }

        let to = scratch.0.join("to");
        copy_tree_with_links(&from, &to).expect("copied");

        let link = |name: &str| fs::read_link(to.join(name)).expect("a link");
        assert_eq!(link("Versions/Current"), Path::new("A"));
        for name in ["Program", "Libraries", "Resources"] {
            assert_eq!(link(name), Path::new("Versions/Current").join(name), "{name}");
        }
        let copied = fs::symlink_metadata(to.join("Versions/A/Program")).expect("the program");
        assert!(copied.is_file());
        assert_eq!(copied.permissions().mode() & 0o777, 0o755);
        assert_eq!(
            fs::read_to_string(to.join("Program")).expect("through the links"),
            "program"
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
        for (name, text) in sample().texts.iter().filter(|(name, _)| name.ends_with(".plist")) {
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
            ..BundlePlan::default()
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

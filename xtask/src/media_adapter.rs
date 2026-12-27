//! The now playing reader of macOS (06-CONTEXT D-43, D-64 (10)): mediaremote-adapter, built by us from the pinned source.
//!
//! The project's script is run by macOS's perl, which loads the framework built here and asks macOS what plays; a small
//! client publishes a song for the script's own test. `fetch-engines` downloads the archive, checks it and hands it here:
//! exactly the files named below are taken out of it, compiled with Apple's clang for both processors and placed as
//! `media-remote/` beside the development programs. Nothing of it is linked into a program of Sucrose, and neither the
//! script nor a source is edited.
//!
//! The clang lines, the layout and the property list are plain functions, and the programs run behind a trait, so all of
//! it is tested on every OS; only the programs themselves need a Mac, and the links of the framework a Unix host.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::app_bundle::{copy_tree_with_links, make_link};
use crate::engines_mac::{Value, plist, remove_folder, replace_folder};

/// The name of the pin in `engines.toml`, and of the source's top folder before its commit.
pub(crate) const NAME: &str = "mediaremote-adapter";
/// The folder of the three parts beside the development programs.
pub(crate) const FOLDER: &str = "media-remote";
/// The script macOS's perl runs.
pub(crate) const SCRIPT: &str = "mediaremote-adapter.pl";
/// The framework the script loads.
pub(crate) const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
/// The program the script's `test` command starts.
pub(crate) const TEST_CLIENT: &str = "MediaRemoteAdapterTestClient";
/// The framework's library.
const LIBRARY: &str = "MediaRemoteAdapter";
/// The framework's identifier, as the project's own build gives it.
const IDENTIFIER: &str = "com.vandenbe.MediaRemoteAdapter";
/// Written beside a finished build: the commit and the hash it was made from.
const MARKER: &str = ".verified";

const TAR: &str = "/usr/bin/tar";
const XCRUN: &str = "/usr/bin/xcrun";
const CODESIGN: &str = "/usr/bin/codesign";

/// The sources of the framework, in the order of the line that was run on the hosted Macs (06-PROBE.md).
const FRAMEWORK_SOURCES: [&str; 16] = [
    "src/adapter/commands.m",
    "src/adapter/env.m",
    "src/adapter/get.m",
    "src/adapter/globals.m",
    "src/adapter/keys.m",
    "src/adapter/now_playing.m",
    "src/adapter/repeat.m",
    "src/adapter/seek.m",
    "src/adapter/send.m",
    "src/adapter/shuffle.m",
    "src/adapter/speed.m",
    "src/adapter/stream.m",
    "src/adapter/test.m",
    "src/private/MediaRemote.m",
    "src/utility/Debounce.m",
    "src/utility/helpers.m",
];
/// The sources of the test client.
const TEST_CLIENT_SOURCES: [&str; 2] = ["src/test/main.m", "src/test/NowPlayingTest.m"];
/// The headers the sources include.
const HEADERS: [&str; 11] = [
    "include/MediaRemoteAdapter.h",
    "src/adapter/commands.h",
    "src/adapter/env.h",
    "src/adapter/get.h",
    "src/adapter/globals.h",
    "src/adapter/keys.h",
    "src/adapter/now_playing.h",
    "src/private/MediaRemote.h",
    "src/test/NowPlayingTest.h",
    "src/utility/Debounce.h",
    "src/utility/helpers.h",
];
/// Where the script and the license are in the source.
const SCRIPT_SOURCE: &str = "bin/mediaremote-adapter.pl";
const LICENSE_SOURCE: &str = "LICENSE";

/// Both processors, and the oldest macOS Sucrose runs on (`app_bundle::MINIMUM_SYSTEM`).
const TARGET: [&str; 5] = ["-arch", "arm64", "-arch", "x86_64", "-mmacosx-version-min=14.2"];
/// The name the library carries: not the folder it was built in.
const INSTALL_NAME: &str = "@rpath/MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter";

/// The links of the versioned framework: where each one is, below the framework, and what it names.
const FRAMEWORK_LINKS: [(&str, &str); 3] = [
    ("Versions/Current", "A"),
    ("MediaRemoteAdapter", "Versions/Current/MediaRemoteAdapter"),
    ("Resources", "Versions/Current/Resources"),
];

/// What the pin says of the source.
pub(crate) struct Pinned<'a> {
    pub commit: &'a str,
    pub tag: &'a str,
    pub sha256: &'a str,
}

/// What runs the build's programs: Apple's own, or a test's answers.
pub(crate) trait BuildTool {
    /// Runs `program` in `folder`; the error holds everything it printed.
    fn run(&self, program: &str, args: &[OsString], folder: &Path) -> Result<(), String>;
}

/// macOS's own `tar`, the clang of Apple's command line tools and `codesign`, by their absolute paths.
pub(crate) struct AppleTools;

impl BuildTool for AppleTools {
    fn run(&self, program: &str, args: &[OsString], folder: &Path) -> Result<(), String> {
        let output = Command::new(program)
            .args(args)
            .current_dir(folder)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run {program}: {e}"))?;
        if output.status.success() {
            return Ok(());
        }
        let line: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        Err(format!(
            "{program} {} failed ({}):\n{}{}",
            line.join(" "),
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// Every file that is taken out of the archive, by its path below the top folder.
fn archive_files() -> impl Iterator<Item = &'static str> {
    FRAMEWORK_SOURCES
        .into_iter()
        .chain(TEST_CLIENT_SOURCES)
        .chain(HEADERS)
        .chain([SCRIPT_SOURCE, LICENSE_SOURCE])
}

/// The arguments of `xcrun` that compile the framework's library into `out`, run in the source folder.
fn framework_args(out: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["clang", "-dynamiclib", "-fobjc-arc", "-fvisibility=default"]
        .into_iter()
        .chain(TARGET)
        .chain(["-Iinclude", "-Isrc"])
        .chain(FRAMEWORK_SOURCES)
        .chain(["-framework", "Foundation", "-framework", "AppKit"])
        .chain([
            "-framework",
            "UniformTypeIdentifiers",
            "-install_name",
            INSTALL_NAME,
            "-o",
        ])
        .map(OsString::from)
        .collect();
    args.push(out.into());
    args
}

/// The arguments of `xcrun` that compile the test client into `out`, run in the source folder.
fn client_args(out: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["clang", "-fobjc-arc"]
        .into_iter()
        .chain(TARGET)
        .chain(["-Isrc/test"])
        .chain(TEST_CLIENT_SOURCES)
        .chain(["-framework", "Foundation", "-framework", "MediaPlayer", "-o"])
        .map(OsString::from)
        .collect();
    args.push(out.into());
    args
}

/// Makes `Versions/A` of `framework` with its `Info.plist` and returns where its library belongs. `tag` is the pin's,
/// `v0.9.1`.
fn lay_out_framework(framework: &Path, tag: &str) -> Result<PathBuf, String> {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let current = framework.join("Versions").join("A");
    let resources = current.join("Resources");
    fs::create_dir_all(&resources).map_err(|e| format!("cannot create {}: {e}", resources.display()))?;
    let info = resources.join("Info.plist");
    let text = plist(&[
        ("CFBundleInfoDictionaryVersion", Value::Text("6.0")),
        ("CFBundleIdentifier", Value::Text(IDENTIFIER)),
        ("CFBundleName", Value::Text(LIBRARY)),
        ("CFBundleExecutable", Value::Text(LIBRARY)),
        ("CFBundlePackageType", Value::Text("FMWK")),
        ("CFBundleShortVersionString", Value::Text(version)),
        ("CFBundleVersion", Value::Text(version)),
    ]);
    fs::write(&info, text).map_err(|e| format!("cannot write {}: {e}", info.display()))?;
    Ok(current.join(LIBRARY))
}

/// The first of the three parts that `folder` does not hold.
pub(crate) fn missing_part(folder: &Path) -> Option<&'static str> {
    [
        SCRIPT,
        "MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter",
        TEST_CLIENT,
    ]
    .into_iter()
    .find(|part| !folder.join(part).is_file())
}

/// Makes the three parts from `archive` and places them as `media-remote/` in every folder of `folders`. `obtain` puts
/// the checked archive there. The build is kept in `<cache>/<commit>/dist` with a marker of the commit and the hash; with
/// it nothing is downloaded or compiled again. A build that fails leaves the earlier one, and what is placed, as they were.
pub(crate) fn provide(
    pin: &Pinned<'_>,
    archive: &Path,
    cache: &Path,
    folders: &[PathBuf],
    obtain: impl FnOnce() -> Result<(), String>,
    tool: &dyn BuildTool,
) -> Result<(), String> {
    let work = cache.join(pin.commit);
    let dist = work.join("dist");
    let marker = work.join(MARKER);
    let stamp = format!("{} {}", pin.commit, pin.sha256);
    if fs::read_to_string(&marker).is_ok_and(|text| text == stamp) && missing_part(&dist).is_none() {
        println!("{NAME}: up to date ({})", pin.sha256);
    } else {
        // A failed run must not leave a marker that vouches for another build.
        let _ = fs::remove_file(&marker);
        obtain()?;
        build(pin, archive, &work, tool)?;
        fs::write(&marker, &stamp).map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
        println!("{NAME}: built {} for arm64 and x86_64", pin.tag);
    }
    folders.iter().try_for_each(|folder| place(&dist, folder))
}

/// Builds `<work>/dist` anew: in folders of this run beside it, moved into place when everything is there.
fn build(pin: &Pinned<'_>, archive: &Path, work: &Path, tool: &dyn BuildTool) -> Result<(), String> {
    // The programs run in other folders than this one: every path given to them is a whole one.
    let whole = |path: &Path| std::path::absolute(path).map_err(|e| format!("cannot resolve {}: {e}", path.display()));
    let (archive, work) = (whole(archive)?, whole(work)?);
    let source = work.join(format!(".source.new-{}", std::process::id()));
    let made = work.join(format!(".dist.new-{}", std::process::id()));
    remove_folder(&source)?;
    remove_folder(&made)?;
    let built = compile(pin, &archive, &source, &made, tool).and_then(|()| replace_folder(&made, &work.join("dist")));
    // The sources are only there for the compiler.
    let _ = fs::remove_dir_all(&source);
    if built.is_err() {
        let _ = fs::remove_dir_all(&made);
    }
    built
}

/// Takes the named files out of `archive` into `staging` and makes the three parts in `made`.
fn compile(pin: &Pinned<'_>, archive: &Path, staging: &Path, made: &Path, tool: &dyn BuildTool) -> Result<(), String> {
    for folder in [staging, made] {
        fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    let top = format!("{NAME}-{}", pin.commit);
    let mut args: Vec<OsString> = vec!["-xzf".into(), archive.into(), "-C".into(), staging.into()];
    args.extend(archive_files().map(|name| OsString::from(format!("{top}/{name}"))));
    let taken = tool.run(TAR, &args, staging);
    let source = staging.join(&top);
    // A link is not a file of the source.
    let holds = |name: &&str| fs::symlink_metadata(source.join(name)).is_ok_and(|meta| meta.is_file());
    if let Some(missing) = archive_files().find(|name| !holds(name)) {
        let said = taken.err().map(|e| format!(": {e}")).unwrap_or_default();
        return Err(format!("{} holds no {missing}{said}", archive.display()));
    }
    taken?;

    let framework = made.join(FRAMEWORK);
    let library = lay_out_framework(&framework, pin.tag)?;
    let client = made.join(TEST_CLIENT);
    for (args, out) in [(framework_args(&library), &library), (client_args(&client), &client)] {
        tool.run(XCRUN, &args, &source)
            .map_err(|e| format!("{e}\nApple's command line tools are needed: xcode-select --install"))?;
        if !out.is_file() {
            return Err(format!("clang made no {}", out.display()));
        }
    }
    let script = made.join(SCRIPT);
    fs::copy(source.join(SCRIPT_SOURCE), &script).map_err(|e| format!("cannot write {}: {e}", script.display()))?;
    for (at, target) in FRAMEWORK_LINKS {
        let at = framework.join(at);
        make_link(Path::new(target), &at).map_err(|e: io::Error| format!("cannot link {}: {e}", at.display()))?;
    }
    // Ad hoc, as the project's own build and the run on the hosted Macs signed them; `app-bundle` signs both again.
    for code in [&framework, &client] {
        let args = ["--force".into(), "--sign".into(), "-".into(), OsString::from(code)];
        tool.run(CODESIGN, &args, made)?;
    }
    Ok(())
}

/// Replaces `<folder>/media-remote` with the build of `dist`, made beside it and swapped in whole.
fn place(dist: &Path, folder: &Path) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let staging = folder.join(format!(".{FOLDER}.new-{}", std::process::id()));
    remove_folder(&staging)?;
    let target = folder.join(FOLDER);
    let placed = copy_tree_with_links(dist, &staging)
        .map_err(|e| format!("cannot copy {} to {}: {e}", dist.display(), staging.display()))
        .and_then(|()| replace_folder(&staging, &target));
    if placed.is_err() {
        let _ = fs::remove_dir_all(&staging);
    } else {
        println!("{NAME}: placed {}", target.display());
    }
    placed
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::app_bundle::MINIMUM_SYSTEM;

    /// A scratch folder of this process, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-xtask-media-{}-{name}", std::process::id()));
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

    const PINNED: Pinned = Pinned {
        commit: "0123456789abcdef0123456789abcdef01234567",
        tag: "v0.9.1",
        sha256: "bccf5d8b06592c55385f804e9a55b36d45feffdc801f7e4733f40a9e571d3e26",
    };

    /// tar, clang and codesign of a test: tar writes the members it is asked for, clang its output file.
    #[derive(Default)]
    struct FakeTools {
        /// A member the archive does not hold.
        missing: Option<&'static str>,
        /// The compiler ends with an error.
        compiler_fails: bool,
        calls: RefCell<Vec<String>>,
    }

    impl BuildTool for FakeTools {
        fn run(&self, program: &str, args: &[OsString], _folder: &Path) -> Result<(), String> {
            self.calls.borrow_mut().push(program.to_owned());
            let args: Vec<String> = args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
            let after = |flag: &str| args.iter().position(|arg| arg == flag).map(|at| at + 1);
            if program == TAR {
                let at = after("-C").expect("tar is told where to");
                let into = Path::new(&args[at]);
                for member in &args[at + 1..] {
                    if self.missing.is_some_and(|missing| member.ends_with(missing)) {
                        return Err(format!("tar: {member}: Not found in archive"));
                    }
                    put(into, member, member);
                }
            } else if program == XCRUN {
                if self.compiler_fails {
                    return Err("error: the compiler said no".to_owned());
                }
                let out = &args[after("-o").expect("clang is told where to")];
                fs::write(out, "compiled").expect("write");
            }
            Ok(())
        }
    }

    /// Writes `text` to the file `name` below `folder`, with its folders.
    fn put(folder: &Path, name: &str, text: &str) {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().expect("a parent")).expect("create");
        fs::write(file, text).expect("write");
    }

    fn words(args: Vec<OsString>) -> Vec<String> {
        args.into_iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
    }

    /// The word after `flag`.
    fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|at| args.get(at + 1))
            .map(String::as_str)
    }

    #[test]
    fn the_clang_lines_name_every_source_and_both_architectures() {
        let framework = words(framework_args(Path::new("out/library")));
        let client = words(client_args(Path::new("out/client")));
        let sources =
            |args: &[String]| -> Vec<String> { args.iter().filter(|arg| arg.ends_with(".m")).cloned().collect() };
        let adapter = |name: &str| format!("src/adapter/{name}.m");
        let expected: Vec<String> = [
            "commands",
            "env",
            "get",
            "globals",
            "keys",
            "now_playing",
            "repeat",
            "seek",
            "send",
            "shuffle",
            "speed",
            "stream",
            "test",
        ]
        .map(adapter)
        .into_iter()
        .chain(
            [
                "src/private/MediaRemote.m",
                "src/utility/Debounce.m",
                "src/utility/helpers.m",
            ]
            .map(str::to_owned),
        )
        .collect();
        assert_eq!(expected.len(), 16);
        assert_eq!(sources(&framework), expected);
        assert_eq!(sources(&client), ["src/test/main.m", "src/test/NowPlayingTest.m"]);
        assert!(!sources(&client).iter().any(|source| expected.contains(source)));

        for (args, out) in [(&framework, "out/library"), (&client, "out/client")] {
            assert_eq!(args.first().map(String::as_str), Some("clang"));
            let archs: Vec<&str> = args
                .iter()
                .enumerate()
                .filter(|(at, _)| *at > 0 && args[*at - 1] == "-arch")
                .map(|(_, arg)| arg.as_str())
                .collect();
            assert_eq!(archs, ["arm64", "x86_64"]);
            let oldest = format!("-mmacosx-version-min={MINIMUM_SYSTEM}");
            assert!(args.contains(&oldest), "{args:?}");
            assert!(args.contains(&"-fobjc-arc".to_owned()));
            assert_eq!(value_of(args, "-o"), Some(out));
        }
        assert!(framework.contains(&"-dynamiclib".to_owned()));
        assert!(!client.contains(&"-dynamiclib".to_owned()));
        // Not the folder it was built in: nothing of the building machine is in the library's name.
        assert_eq!(
            value_of(&framework, "-install_name"),
            Some("@rpath/MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter")
        );
        // Every file that is taken out of the archive: the sources, the headers, the script and the license.
        let taken: Vec<&str> = archive_files().collect();
        assert_eq!(taken.len(), 16 + 2 + 11 + 2, "{taken:?}");
        assert_eq!(taken.iter().filter(|name| name.ends_with(".h")).count(), 11);
        for name in expected
            .iter()
            .map(String::as_str)
            .chain(["bin/mediaremote-adapter.pl", "LICENSE"])
        {
            assert!(taken.contains(&name), "{name}");
        }
    }

    /// An earlier build in the cache and placed in a profile folder.
    fn earlier(scratch: &Scratch) -> (PathBuf, PathBuf) {
        let cache = scratch.0.join("cache");
        let profile = scratch.0.join("debug");
        put(
            &cache.join(PINNED.commit),
            "dist/mediaremote-adapter.pl",
            "earlier build",
        );
        put(&cache.join(PINNED.commit), ".verified", "another pin");
        put(&profile, "media-remote/mediaremote-adapter.pl", "earlier placed");
        (cache, profile)
    }

    #[test]
    fn a_missing_source_or_a_failed_compiler_keeps_the_earlier_build() {
        for (name, tools, said) in [
            (
                "missing",
                FakeTools {
                    missing: Some("src/utility/helpers.m"),
                    ..FakeTools::default()
                },
                "holds no src/utility/helpers.m",
            ),
            (
                "compiler",
                FakeTools {
                    compiler_fails: true,
                    ..FakeTools::default()
                },
                "the compiler said no",
            ),
        ] {
            let scratch = Scratch::new(name);
            let (cache, profile) = earlier(&scratch);
            let error = provide(
                &PINNED,
                &scratch.0.join("archive.tar.gz"),
                &cache,
                std::slice::from_ref(&profile),
                || Ok(()),
                &tools,
            )
            .expect_err(name);
            assert!(error.contains(said), "{error}");

            let work = cache.join(PINNED.commit);
            let read = |file: PathBuf| fs::read_to_string(file).expect("still there");
            assert_eq!(read(work.join("dist").join(SCRIPT)), "earlier build");
            assert_eq!(read(profile.join(FOLDER).join(SCRIPT)), "earlier placed");
            // Neither the half-made folders nor a marker that would vouch for them.
            let left: Vec<String> = fs::read_dir(&work)
                .expect("the work folder")
                .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(left, ["dist"], "{name}");
        }
    }

    #[test]
    fn the_framework_has_the_versioned_layout() {
        let scratch = Scratch::new("layout");
        let framework = scratch.0.join(FRAMEWORK);
        let library = lay_out_framework(&framework, "v0.9.1").expect("laid out");
        assert_eq!(library, framework.join("Versions").join("A").join("MediaRemoteAdapter"));
        let plist = fs::read_to_string(framework.join("Versions/A/Resources/Info.plist")).expect("the plist");
        for (key, value) in [
            ("CFBundleIdentifier", "com.vandenbe.MediaRemoteAdapter"),
            ("CFBundleExecutable", "MediaRemoteAdapter"),
            ("CFBundlePackageType", "FMWK"),
            ("CFBundleShortVersionString", "0.9.1"),
            ("CFBundleVersion", "0.9.1"),
        ] {
            let entry = format!("<key>{key}</key>\n\t<string>{value}</string>");
            assert!(plist.contains(&entry), "{key}: {plist}");
        }
        assert_eq!(
            FRAMEWORK_LINKS,
            [
                ("Versions/Current", "A"),
                ("MediaRemoteAdapter", "Versions/Current/MediaRemoteAdapter"),
                ("Resources", "Versions/Current/Resources"),
            ]
        );

        // Making the links needs a Unix host; the build itself runs on macOS only.
        if cfg!(unix) {
            let cache = scratch.0.join("cache");
            let profile = scratch.0.join("debug");
            let tools = FakeTools::default();
            let mut obtained = 0;
            for _ in 0..2 {
                provide(
                    &PINNED,
                    &scratch.0.join("archive.tar.gz"),
                    &cache,
                    std::slice::from_ref(&profile),
                    || {
                        obtained += 1;
                        Ok(())
                    },
                    &tools,
                )
                .expect("built and placed");
            }
            assert_eq!(obtained, 1, "the second run takes the build that is there");
            assert_eq!(*tools.calls.borrow(), [TAR, XCRUN, XCRUN, CODESIGN, CODESIGN]);

            let placed = profile.join(FOLDER);
            assert_eq!(missing_part(&placed), None);
            let framework = placed.join(FRAMEWORK);
            for through_a_link in [
                "MediaRemoteAdapter",
                "Resources/Info.plist",
                "Versions/Current/Resources",
            ] {
                assert!(framework.join(through_a_link).exists(), "{through_a_link}");
            }
            assert!(
                fs::symlink_metadata(framework.join("MediaRemoteAdapter"))
                    .expect("a link")
                    .is_symlink()
            );
            let script = fs::read_to_string(placed.join(SCRIPT)).expect("the script");
            assert!(
                script.ends_with("bin/mediaremote-adapter.pl"),
                "the script of the archive: {script}"
            );
            let left: Vec<String> = fs::read_dir(&profile)
                .expect("the profile folder")
                .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(left, [FOLDER], "nothing else is left beside it");
        }
    }
}

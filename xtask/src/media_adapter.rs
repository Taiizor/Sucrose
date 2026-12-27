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
    fs,
    path::{Path, PathBuf},
};

use crate::app_bundle::MINIMUM_SYSTEM;

pub(crate) const FOLDER: &str = "media-remote";
pub(crate) const SCRIPT: &str = "mediaremote-adapter.pl";
pub(crate) const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const TAR: &str = "/usr/bin/tar";
const XCRUN: &str = "/usr/bin/xcrun";
const CODESIGN: &str = "/usr/bin/codesign";
const FRAMEWORK_LINKS: [(&str, &str); 3] = [("", ""); 3];

/// What the pin says of the source.
pub(crate) struct Pinned<'a> {
    pub commit: &'a str,
    pub tag: &'a str,
    pub sha256: &'a str,
}

/// What runs the build's programs: Apple's own, or a test's answers.
pub(crate) trait BuildTool {
    /// Runs `program` in `folder`; the error holds what it printed.
    fn run(&self, program: &str, args: &[OsString], folder: &Path) -> Result<(), String>;
}

fn archive_files() -> impl Iterator<Item = &'static str> {
    std::iter::empty()
}

fn framework_args(_out: &Path) -> Vec<OsString> {
    Vec::new()
}

fn client_args(_out: &Path) -> Vec<OsString> {
    Vec::new()
}

fn lay_out_framework(framework: &Path, _tag: &str) -> Result<PathBuf, String> {
    Ok(framework.to_path_buf())
}

fn missing_part(_folder: &Path) -> Option<&'static str> {
    None
}

pub(crate) fn provide(
    _pin: &Pinned<'_>,
    _archive: &Path,
    _cache: &Path,
    _folders: &[PathBuf],
    _obtain: impl FnOnce() -> Result<(), String>,
    _tool: &dyn BuildTool,
) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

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

//! Where the CEF framework of a Mac is, and how it is loaded.
//!
//! On macOS CEF is not linked: `Chromium Embedded Framework.framework` is loaded at run time by its absolute path, and no
//! CEF function exists before that. It is looked for in fixed places relative to the program and nowhere else:
//! `Contents/Frameworks` of Sucrose.app, or the side bundle `cef/Sucrose CEF.app` that `cargo xtask fetch-engines` places
//! beside the programs of a build folder. A helper process of CEF finds it in the folder that holds its own helper app.
//! Renderers that play with CEF and CEF's helpers load it, never the service.

use std::path::{Path, PathBuf};

const FRAMEWORK: &str = "Chromium Embedded Framework.framework";
/// The library inside [`FRAMEWORK`].
const BINARY: &str = "Chromium Embedded Framework";
// The names of the side bundle and the helper app, as xtask/src/engines_mac.rs places them.
const SIDE_BUNDLE: &str = "Sucrose CEF.app";
const HELPER_APP: &str = "Sucrose Helper.app";
const HELPER_NAME: &str = "Sucrose Helper";

/// Which kind of program looks for the framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// `sucrose` itself, in `Sucrose.app/Contents/MacOS` or in a build folder.
    Program,
    /// The program of CEF's helper app, which lies beside the framework.
    Helper,
}

/// The files without which CEF does not run on a Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CefFiles {
    /// The framework's library.
    pub framework: PathBuf,
    /// `Resources/icudtl.dat` of the framework.
    pub icu_data: PathBuf,
    /// `Resources/resources.pak` of the framework.
    pub resources: PathBuf,
    /// The program of the helper app CEF starts its processes with.
    pub helper: PathBuf,
}

/// The folders that may hold the framework for a program in `program_dir`, the one that counts first.
#[must_use]
pub fn framework_folders(program_dir: &Path, place: Place) -> Vec<PathBuf> {
    // By parents, not by `..`: these paths are handed on to CEF as they are.
    match place {
        Place::Program => {
            let side = program_dir
                .join("cef")
                .join(SIDE_BUNDLE)
                .join("Contents")
                .join("Frameworks");
            let bundle = program_dir.parent().map(|contents| contents.join("Frameworks"));
            bundle.into_iter().chain([side]).collect()
        }
        // `Frameworks/Sucrose Helper.app/Contents/MacOS`: three folders up.
        Place::Helper => program_dir
            .ancestors()
            .nth(3)
            .map(Path::to_path_buf)
            .into_iter()
            .collect(),
    }
}

fn library_in(frameworks: &Path) -> PathBuf {
    frameworks.join(FRAMEWORK).join(BINARY)
}

/// Whether the file `path` of CEF is there, for [`locate`]: a file, and one CEF can start when it is the helper program
/// ([`helper_can_start`]).
#[must_use]
pub fn present(path: &Path) -> bool {
    path.is_file() && helper_can_start(path)
}

/// Whether `path` is not the program of CEF's helper app, or is one with an execute bit. Without that bit CEF starts, but
/// none of its processes does, and Chromium then ends the renderer. The service's report asks the same.
#[must_use]
pub fn helper_can_start(path: &Path) -> bool {
    !path.ends_with(HELPER_NAME) || can_run(path)
}

#[cfg(unix)]
fn can_run(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path).is_ok_and(|file| file.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn can_run(_: &Path) -> bool {
    true
}

/// The files of CEF for the program in `program_dir`, found by files only: nothing is read or loaded. `exists` says
/// whether a file is there. `None` when one of them is missing from the folder [`load`] would take the framework from.
#[must_use]
pub fn locate(program_dir: &Path, exists: &dyn Fn(&Path) -> bool) -> Option<CefFiles> {
    let frameworks = framework_folders(program_dir, Place::Program)
        .into_iter()
        .find(|folder| exists(&library_in(folder)))?;
    let resources = frameworks.join(FRAMEWORK).join("Resources");
    let files = CefFiles {
        framework: library_in(&frameworks),
        icu_data: resources.join("icudtl.dat"),
        resources: resources.join("resources.pak"),
        helper: frameworks
            .join(HELPER_APP)
            .join("Contents")
            .join("MacOS")
            .join(HELPER_NAME),
    };
    let complete = [&files.icu_data, &files.resources, &files.helper]
        .into_iter()
        .all(|file| exists(file));
    complete.then_some(files)
}

#[cfg(all(target_os = "macos", has_cef))]
pub use macos::load;

#[cfg(all(target_os = "macos", has_cef))]
mod macos {
    use std::{
        ffi::CString,
        os::unix::ffi::OsStrExt as _,
        path::{Path, PathBuf},
        sync::{Mutex, PoisonError},
    };

    use sucrose_platform::Arch;

    use super::{Place, framework_folders, library_in};
    use crate::browser::CefError;

    /// Loads the framework into this process and returns the path of its library. It is loaded once, later calls answer
    /// with the same path, and it is never unloaded, as libcef.dll is not.
    ///
    /// # Errors
    /// [`CefError::Load`] when no folder of `place` holds the framework, when it has no code for this processor, when
    /// its path is not UTF-8 and when it does not load.
    pub fn load(place: Place) -> Result<PathBuf, CefError> {
        static LOADED: Mutex<Option<PathBuf>> = Mutex::new(None);
        let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(library) = &*loaded {
            return Ok(library.clone());
        }
        // The path the program was started by, made absolute and not resolved: a helper finds the framework from where
        // its helper app lies.
        let program = std::env::current_exe()
            .and_then(std::path::absolute)
            .map_err(|error| CefError::Load(format!("the program's own path cannot be read: {error}")))?;
        let program_dir = program
            .parent()
            .ok_or_else(|| CefError::Load("the program's path names no folder".to_owned()))?;
        let library = load_from(program_dir, place)?;
        *loaded = Some(library.clone());
        Ok(library)
    }

    fn load_from(program_dir: &Path, place: Place) -> Result<PathBuf, CefError> {
        let library = framework_folders(program_dir, place)
            .iter()
            .map(|folder| library_in(folder))
            .find(|library| library.is_file())
            .ok_or_else(|| CefError::Load(format!("no CEF framework for a program in {}", program_dir.display())))?;
        let refused = |why: &str| CefError::Load(format!("{}: {why}", library.display()));
        if sucrose_engine::mach_o::lacks_code_for(&library, Arch::current()) {
            return Err(refused("it has no code for this processor"));
        }
        // CEF is told this path again as text, so it has to be one.
        if library.to_str().is_none() {
            return Err(refused("its path is not UTF-8"));
        }
        let name = CString::new(library.as_os_str().as_bytes()).map_err(|_| refused("its path holds a NUL"))?;
        // SAFETY: `name` is a NUL-terminated string that lives until this function returns. cef_load_library reads it up
        // to its NUL during the call below and keeps no pointer to it.
        let first = unsafe { &*name.as_ptr() };
        if cef::load_library(Some(first)) != 1 {
            return Err(refused("it does not load"));
        }
        Ok(library)
    }

    #[cfg(test)]
    mod tests {
        use std::{
            fs,
            sync::atomic::{AtomicU32, Ordering},
        };

        use super::*;

        /// A program folder of its own below the temp folder, with spaces and letters outside ASCII, removed on drop.
        struct Scratch(PathBuf);

        impl Scratch {
            fn new() -> Self {
                static NEXT: AtomicU32 = AtomicU32::new(0);
                let dir = std::env::temp_dir().join(format!(
                    "sucrose cef ö {}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::SeqCst)
                ));
                let _ = fs::remove_dir_all(&dir);
                fs::create_dir_all(dir.join("MacOS")).expect("create the program folder");
                Self(dir)
            }
        }

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        #[allow(
            clippy::print_stderr,
            reason = "a failed run on a runner has to show what was answered"
        )]
        fn a_missing_framework_and_one_that_does_not_load_are_errors() {
            let scratch = Scratch::new();
            let program_dir = scratch.0.join("MacOS");

            let missing = load_from(&program_dir, Place::Program).expect_err("no framework");
            let folder = scratch
                .0
                .join("Frameworks")
                .join("Chromium Embedded Framework.framework");
            fs::create_dir_all(&folder).expect("create the framework folder");
            fs::write(folder.join("Chromium Embedded Framework"), b"not a library").expect("write");
            let broken = load_from(&program_dir, Place::Program).expect_err("not a library");

            eprintln!("cef loader: missing: {missing}");
            eprintln!("cef loader: broken: {broken}");
            assert!(
                matches!(&missing, CefError::Load(why) if why.contains("no CEF framework")),
                "{missing}"
            );
            assert!(
                matches!(&broken, CefError::Load(why) if why.contains("does not load")),
                "{broken}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path with a space and a letter outside ASCII, as a person's folder may have.
    fn app() -> PathBuf {
        Path::new("/Applications/Mes écrans/Sucrose.app/Contents").to_path_buf()
    }

    #[test]
    fn the_framework_is_looked_for_in_the_bundle_then_in_the_side_bundle() {
        let program_dir = app().join("MacOS");

        assert_eq!(
            framework_folders(&program_dir, Place::Program),
            [
                app().join("Frameworks"),
                program_dir.join("cef/Sucrose CEF.app/Contents/Frameworks"),
            ]
        );
    }

    #[test]
    fn a_helper_finds_the_framework_three_folders_up() {
        let frameworks = app().join("Frameworks");
        let program_dir = frameworks.join("Sucrose Helper.app/Contents/MacOS");

        assert_eq!(framework_folders(&program_dir, Place::Helper), [frameworks]);
        assert_eq!(
            framework_folders(Path::new("MacOS"), Place::Helper),
            Vec::<PathBuf>::new(),
            "a folder with fewer than three above it"
        );
    }

    #[test]
    fn a_missing_helper_app_makes_cef_missing() {
        let program_dir = app().join("MacOS");
        let without = |denied: &'static str| locate(&program_dir, &|path| !path.ends_with(denied));

        let found = locate(&program_dir, &|_| true).expect("every file is there");
        assert_eq!(
            found.framework,
            app().join("Frameworks/Chromium Embedded Framework.framework/Chromium Embedded Framework")
        );
        assert_eq!(
            found.helper,
            app().join("Frameworks/Sucrose Helper.app/Contents/MacOS/Sucrose Helper")
        );
        assert_eq!(without("Sucrose Helper.app/Contents/MacOS/Sucrose Helper"), None);
        assert_eq!(without("Chromium Embedded Framework"), None);
        assert_eq!(without("Resources/icudtl.dat"), None);
        assert_eq!(without("Resources/resources.pak"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_helper_without_an_execute_bit_makes_cef_missing() {
        use std::{fs, os::unix::fs::PermissionsExt as _};

        /// A program folder of this test process, removed on drop.
        struct Scratch(PathBuf);

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let scratch = Scratch(std::env::temp_dir().join(format!("sucrose-cef-helper-{}", std::process::id())));
        let files = locate(&scratch.0, &|path| path.starts_with(scratch.0.join("cef"))).expect("the side bundle");
        for file in [&files.framework, &files.icu_data, &files.resources, &files.helper] {
            fs::create_dir_all(file.parent().expect("a folder")).expect("create the folder");
            fs::write(file, b"x").expect("write");
        }
        let mode = |mode| fs::set_permissions(&files.helper, fs::Permissions::from_mode(mode)).expect("mode");

        mode(0o755);
        assert_eq!(locate(&scratch.0, &present).as_ref(), Some(&files));
        mode(0o644);
        assert_eq!(locate(&scratch.0, &present), None);
        assert!(present(&files.icu_data), "only the helper needs the bit");
        mode(0o100);
        assert!(present(&files.helper), "one bit is enough");
    }
}

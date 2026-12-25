//! Finding and loading libVLC at runtime (D-013, D-028, D-018 as narrowed for libmpv).
//!
//! libVLC ships in a `vlc` folder next to the executable (`vlc/libvlc.dll`, `vlc/libvlccore.dll`, `vlc/plugins/`), so
//! its plugins and core library are found beside it. The search is: the `vlc` folder next to the executable, the
//! executable folder itself, then the absolute entries of `PATH` (each as `<folder>/vlc` and `<folder>`). The current
//! folder and relative, empty or network `PATH` entries are never searched (T-04-156). Only a libVLC whose major
//! version is 3 is accepted: the bindings are generated for the 3.x ABI.
//!
//! On macOS two folders are searched and nothing else: `<exe folder>/vlc`, where `fetch-engines` places the files of
//! VideoLAN's dmg in a development build (D-082), and `<exe folder>/../Frameworks/vlc`, the layout of `Sucrose.app`.
//! Never `PATH`, and never an installed VLC.app. The dylibs name each other through `@rpath`, so the executable carries
//! a run path to each of the two folders (`apps/sucrose/build.rs`), and the plugins are found through
//! [`set_plugin_folder`].

use std::ffi::{CStr, OsStr};
use std::fmt;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};

use crate::{sys, vlccore::Core};

/// File names libVLC has on this OS, in the order they are tried in every folder.
#[cfg(windows)]
pub const LIBRARY_NAMES: &[&str] = &["libvlc.dll"];
/// File names libVLC has on this OS, in the order they are tried in every folder.
#[cfg(target_os = "macos")]
pub const LIBRARY_NAMES: &[&str] = &["libvlc.dylib"];
/// File names libVLC has on this OS, in the order they are tried in every folder.
#[cfg(not(any(windows, target_os = "macos")))]
pub const LIBRARY_NAMES: &[&str] = &["libvlc.so.5"];

/// The core library that has to sit next to `libvlc`.
#[cfg(windows)]
pub const CORE_NAME: &str = "libvlccore.dll";
/// The core library that has to sit next to `libvlc`.
#[cfg(target_os = "macos")]
pub const CORE_NAME: &str = "libvlccore.dylib";
/// The core library that has to sit next to `libvlc`.
#[cfg(not(any(windows, target_os = "macos")))]
pub const CORE_NAME: &str = "libvlccore.so.9";

/// The folder of the bundled package that holds the library, its core and its plugins (D-028).
pub const BUNDLE_FOLDER: &str = "vlc";
/// The folder of codec, demuxer and output modules that libVLC loads from beside the library.
pub const PLUGINS_FOLDER: &str = "plugins";

/// The libVLC major version the bindings were generated for; a different major is not ABI compatible.
const REQUIRED_MAJOR: &str = "3";

/// A loaded libVLC: the resolved functions plus where they came from.
pub struct Vlc {
    /// The functions of the pinned headers, resolved from the loaded library.
    pub api: sys::Vlc,
    /// The absolute path the library was loaded from.
    pub path: PathBuf,
    /// The version text `libvlc_get_version` reports, such as `3.0.24 Vetinari`.
    pub version: String,
    /// libvlccore's variable functions, which change the loop of the input that plays; `None` when the core library
    /// next to libVLC lacks one of them (logged once as a warning), and a Loop Mode change then builds a new media.
    pub core: Option<Core>,
}

impl fmt::Debug for Vlc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vlc")
            .field("path", &self.path)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

/// Why libVLC could not be located or loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// No candidate file exists.
    #[error("libVLC was not found{}", looked_for(.searched))]
    NotFound {
        /// Every file that was checked, in search order; none when no folder could be searched.
        searched: Vec<PathBuf>,
    },
    /// A relative path was passed; libraries are only loaded by absolute path.
    #[error("refusing to load libVLC from the relative path {}", .path.display())]
    NotAbsolute {
        /// The rejected path.
        path: PathBuf,
    },
    /// The file is not loadable by this process (for example a 64-bit DLL in a 32-bit process).
    #[error("{} cannot be loaded by this process (wrong architecture or not a library)", .path.display())]
    WrongArchitecture {
        /// The file that was refused.
        path: PathBuf,
    },
    /// The OS refused to load the file, or it lacks a function the bindings need.
    #[error("cannot load {}: {}", .path.display(), describe(.source))]
    LoadFailed {
        /// The file that failed.
        path: PathBuf,
        /// The loader's error.
        source: libloading::Error,
    },
    /// The library reports a version this build cannot use: only libVLC 3.x is accepted.
    #[error("libVLC {found:?} is not a 3.x release, which is the only one Sucrose can use")]
    UnsupportedVersion {
        /// The version text the library reported (empty when it reports none).
        found: String,
    },
}

impl LoadError {
    /// A sentence telling the user how to repair the problem.
    #[must_use]
    pub fn hint(&self) -> &'static str {
        self.hint_for(cfg!(target_os = "macos"))
    }

    /// [`LoadError::hint`] for macOS (`macos`), whose folders and programs have other names, or for any other OS.
    fn hint_for(&self, macos: bool) -> &'static str {
        if macos {
            return match self {
                Self::NotFound { .. } => {
                    "libVLC was not found in the vlc folder next to the sucrose program or in the vlc folder of \
                     Sucrose.app (Contents/Frameworks/vlc). In a development build run \
                     `cargo xtask fetch-engines --engine libvlc`; otherwise reinstall Sucrose."
                }
                Self::NotAbsolute { .. } => "This is a bug in Sucrose: libVLC must be loaded by an absolute path.",
                Self::WrongArchitecture { .. } => {
                    "The libVLC file holds no code for this Mac's processor or is damaged. Reinstall Sucrose with the \
                     package for this Mac, or run `cargo xtask fetch-engines --engine libvlc` in a development build."
                }
                Self::LoadFailed { .. } => {
                    "libVLC or a library it needs could not be loaded from the vlc folder of Sucrose.app or of the \
                     development build. Reinstall Sucrose, or run `cargo xtask fetch-engines --engine libvlc`; check \
                     that the files can be read, and the log for the macOS error."
                }
                Self::UnsupportedVersion { .. } => {
                    "Sucrose plays with libVLC 3.x only. Reinstall Sucrose to restore the vlc folder of Sucrose.app, or \
                     run `cargo xtask fetch-engines --engine libvlc` in a development build."
                }
            };
        }
        match self {
            Self::NotFound { .. } => {
                "libVLC was not found in the vlc folder next to sucrose.exe or in a PATH folder. In a development build \
                 run `cargo xtask fetch-engines --engine libvlc`; otherwise reinstall Sucrose to restore the vlc folder."
            }
            Self::NotAbsolute { .. } => "This is a bug in Sucrose: libVLC must be loaded by an absolute path.",
            Self::WrongArchitecture { .. } => {
                "The libVLC file was built for another processor architecture or is damaged. Run \
                 `cargo xtask fetch-engines --engine libvlc --arch <arch>` in a development build, or reinstall \
                 Sucrose for this PC."
            }
            Self::LoadFailed { .. } => {
                "libVLC or one of the DLLs it needs could not be loaded. Reinstall Sucrose, and check the log for \
                 the Windows error."
            }
            Self::UnsupportedVersion { .. } => {
                "Sucrose plays with libVLC 3.x only. Remove the other libVLC from the PATH, or run \
                 `cargo xtask fetch-engines --engine libvlc` in a development build, or reinstall Sucrose."
            }
        }
    }
}

/// The rest of the "not found" message: the files that were looked for, or why there are none.
fn looked_for(paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return ": no folder could be searched".to_owned();
    }
    let list = paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!("; looked for: {list}")
}

/// The loader's own message plus the OS error behind it, when there is one.
fn describe(error: &libloading::Error) -> String {
    match std::error::Error::source(error) {
        Some(source) => format!("{error}: {source}"),
        None => error.to_string(),
    }
}

/// The folders that may hold libVLC, in search order: the exe folder, then each absolute `PATH` entry once. Relative
/// and empty entries are skipped, and so is the current folder and a network (UNC) folder, which a `PATH` entry must
/// not make a place to load code from (T-04-156). The exe folder itself is never skipped.
fn folders(exe_dir: Option<&Path>, path_var: Option<&OsStr>) -> Vec<PathBuf> {
    let current_dir = std::env::current_dir().ok();
    folders_with(exe_dir, path_var, current_dir.as_deref())
}

/// [`folders`] with the current folder given, so the rule can be tested.
fn folders_with(exe_dir: Option<&Path>, path_var: Option<&OsStr>, current_dir: Option<&Path>) -> Vec<PathBuf> {
    let from_path = path_var.into_iter().flat_map(std::env::split_paths);
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut accept = |folder: PathBuf, from_exe: bool| {
        if folder.as_os_str().is_empty() || !folder.is_absolute() {
            return;
        }
        if !from_exe && (is_network_folder(&folder) || current_dir.is_some_and(|current| same_folder(current, &folder)))
        {
            return;
        }
        if !folders.iter().any(|known| same_folder(known, &folder)) {
            folders.push(folder);
        }
    };
    if let Some(exe_dir) = exe_dir {
        accept(exe_dir.to_path_buf(), true);
    }
    for folder in from_path {
        accept(folder, false);
    }
    folders
}

/// Whether `folder` is on a network share (a UNC path, also in its `\\?\UNC\` form). Only Windows has such a prefix.
fn is_network_folder(folder: &Path) -> bool {
    use std::path::{Component, Prefix};

    matches!(
        folder.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    )
}

/// Folder equality for de-duplication: trailing separators are ignored, and so is letter case on Windows.
fn same_folder(a: &Path, b: &Path) -> bool {
    let key = |path: &Path| {
        let text = path.to_string_lossy();
        let trimmed = text.trim_end_matches(['/', '\\']);
        if cfg!(windows) {
            trimmed.to_lowercase()
        } else {
            trimmed.to_owned()
        }
    };
    key(a) == key(b)
}

/// Every file that may hold libVLC for the given search folders: in each folder the bundled `vlc` subfolder first,
/// then the folder itself.
fn files_in(folders: &[PathBuf]) -> Vec<PathBuf> {
    folders
        .iter()
        .flat_map(|folder| {
            [folder.join(BUNDLE_FOLDER), folder.clone()]
                .into_iter()
                .flat_map(|place| LIBRARY_NAMES.iter().map(move |name| place.join(name)))
        })
        .collect()
}

/// The macOS folders that may hold libVLC, in search order: `<exe_dir>/vlc`, where `cargo xtask fetch-engines` places it
/// in a development build, then `<exe_dir>/../Frameworks/vlc`, the layout of `Sucrose.app`. A relative `exe_dir` gives
/// none. These are the folders of the run paths the executable carries.
fn macos_folders(exe_dir: &Path) -> Vec<PathBuf> {
    if !exe_dir.is_absolute() {
        return Vec::new();
    }
    vec![
        exe_dir.join(BUNDLE_FOLDER),
        exe_dir.join("..").join("Frameworks").join(BUNDLE_FOLDER),
    ]
}

/// The one answer to which files are searched for libVLC: on macOS the library in each of the [`macos_folders`], with
/// `path_var` left alone, else the [`files_in`] the [`folders`].
fn files_for(macos: bool, exe_dir: Option<&Path>, path_var: Option<&OsStr>) -> Vec<PathBuf> {
    if macos {
        return exe_dir
            .map(macos_folders)
            .unwrap_or_default()
            .iter()
            .flat_map(|folder| LIBRARY_NAMES.iter().map(move |name| folder.join(name)))
            .collect();
    }
    files_in(&folders(exe_dir, path_var))
}

/// Every file that may hold libVLC: the `vlc` folder next to the executable, the executable folder, then the same
/// two places in each absolute `PATH` folder. On macOS the `vlc` folder next to the executable and the one of
/// `Sucrose.app`'s `Frameworks`, nothing else.
pub fn candidates(exe_dir: &Path, path_var: Option<&OsStr>) -> Vec<PathBuf> {
    files_for(cfg!(target_os = "macos"), Some(exe_dir), path_var)
}

/// Whether the files libVLC needs sit beside the library `file`: the core library and a `plugins` folder with
/// something in it. This is all the service checks; it never loads the library (D-028).
fn complete(file: &Path) -> bool {
    let Some(folder) = file.parent() else {
        return false;
    };
    readable(file)
        && readable(&folder.join(CORE_NAME))
        && std::fs::read_dir(folder.join(PLUGINS_FOLDER)).is_ok_and(|mut entries| entries.next().is_some())
}

/// Whether `file` is there and, outside Windows, can be opened for reading. A library without the read permission
/// cannot be loaded; taken as there, it would be chosen and the renderer would fail at every start instead of another
/// engine playing.
fn readable(file: &Path) -> bool {
    file.is_file() && (cfg!(windows) || std::fs::File::open(file).is_ok())
}

/// The first candidate that exists with its core library and plugins beside it, without loading it. The service may
/// call this; only renderers load (D-028).
pub fn locate(exe_dir: &Path, path_var: Option<&OsStr>) -> Option<PathBuf> {
    candidates(exe_dir, path_var).into_iter().find(|file| complete(file))
}

/// Like [`locate`], but a missing library is a [`LoadError::NotFound`] that lists everything searched.
fn resolve(exe_dir: Option<&Path>, path_var: Option<&OsStr>) -> Result<PathBuf, LoadError> {
    first_complete(files_for(cfg!(target_os = "macos"), exe_dir, path_var))
}

/// The first of the files searched that has its core library and plugins beside it.
fn first_complete(searched: Vec<PathBuf>) -> Result<PathBuf, LoadError> {
    match searched.iter().find(|file| complete(file)) {
        Some(found) => Ok(found.clone()),
        None => Err(LoadError::NotFound { searched }),
    }
}

/// The folder of the running program, which the search starts from.
pub(crate) fn exe_folder() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

/// Finds libVLC in the folders of [`candidates`] (of the running program and, not on macOS, of `PATH`) and loads it.
pub fn load_default() -> Result<Vlc, LoadError> {
    let exe_dir = exe_folder();
    if exe_dir.is_none() {
        tracing::warn!("cannot tell where the sucrose program lives to search for libVLC beside it");
    }
    let path_var = std::env::var_os("PATH");
    let path = resolve(exe_dir.as_deref(), path_var.as_deref())?;
    let beside_exe = exe_dir.as_deref().zip(path.parent()).is_some_and(|(exe_dir, folder)| {
        same_folder(exe_dir, folder) || same_folder(&exe_dir.join(BUNDLE_FOLDER), folder)
    });
    // On macOS both folders that are searched belong to the program itself.
    if !beside_exe && !cfg!(target_os = "macos") {
        // The order is D-028's, but a library from a `PATH` folder is code from wherever that folder points: say so.
        tracing::warn!(path = %path.display(), "libVLC is loaded from a PATH folder, not from next to sucrose.exe");
    }
    load(&path)
}

/// Names the plugins beside `library` to libVLC in `VLC_PLUGIN_PATH`. libVLC reads it when an instance is made and, on
/// macOS, does not find the `plugins` folder of this layout without it; on other systems it does, and nothing happens.
/// The renderer calls this at its start, on the main thread, before it attaches its surface
/// ([`crate::engine::prepare_process`]). Only the first call of a process counts, and a value from outside never does.
pub fn set_plugin_folder(library: &Path) {
    #[cfg(target_os = "macos")]
    {
        static NAMED: std::sync::Once = std::sync::Once::new();
        NAMED.call_once(|| {
            let Some(folder) = library.parent() else {
                return;
            };
            // SAFETY: writing the environment is sound only while no other thread reads it without the standard
            // library's lock, as C's `getenv` does. The caller runs this once, on the main thread, after the log is
            // open and before the desktop surface, the engine and their threads exist: the only other thread then is the
            // log's writer, which reads no environment variable.
            unsafe { std::env::set_var("VLC_PLUGIN_PATH", folder.join(PLUGINS_FOLDER)) };
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = library;
}

/// Whether a `dlopen` message says the file has no code for this processor (dyld's "incompatible architecture").
#[cfg(any(target_os = "macos", test))]
fn is_wrong_architecture(message: &str) -> bool {
    message.contains("incompatible architecture")
}

/// Loads libVLC from an absolute path and checks that it is a 3.x release.
pub fn load(path: &Path) -> Result<Vlc, LoadError> {
    if !path.is_absolute() {
        return Err(LoadError::NotAbsolute {
            path: path.to_path_buf(),
        });
    }
    let library = open(path)?;

    type VersionFn = unsafe extern "C" fn() -> *const c_char;
    // SAFETY: the name and the VersionFn signature come from the pinned libvlc.h
    // (`const char *libvlc_get_version(void)`); the function pointer is only used while `library` is alive.
    let version = match unsafe { library.get::<VersionFn>(b"libvlc_get_version\0") } {
        // SAFETY: the function takes no arguments and has no preconditions; it returns a static NUL-terminated
        // string owned by the library, which is copied before `library` can go away.
        Ok(version_fn) => unsafe { text_of(version_fn()) },
        Err(_) => return Err(LoadError::UnsupportedVersion { found: String::new() }),
    };
    if !is_supported_version(&version) {
        return Err(LoadError::UnsupportedVersion { found: version });
    }

    // SAFETY: every function pointer in `sys::Vlc` is resolved by the name and signature of the pinned headers,
    // and the major version just checked guarantees the library keeps that ABI.
    let api = unsafe { sys::Vlc::from_library(library) }.map_err(|source| LoadError::LoadFailed {
        path: path.to_path_buf(),
        source,
    })?;
    tracing::info!(path = %path.display(), version = %version, "loaded libVLC");
    // libVLC loaded its core from beside it already; this takes one more reference to the same module.
    let core_path = path.with_file_name(CORE_NAME);
    let core = match open(&core_path).map(Core::resolve) {
        Ok(Ok(core)) => Some(core),
        Ok(Err(error)) => {
            tracing::warn!(path = %core_path.display(), %error, "libvlccore loop control unavailable, Loop Mode changes rebuild the media");
            None
        }
        Err(error) => {
            tracing::warn!(path = %core_path.display(), %error, "libvlccore loop control unavailable, Loop Mode changes rebuild the media");
            None
        }
    };
    Ok(Vlc {
        api,
        path: path.to_path_buf(),
        version,
        core,
    })
}

/// Whether a `libvlc_get_version` text names a release of the major version the bindings were generated for.
fn is_supported_version(version: &str) -> bool {
    version
        .strip_prefix(REQUIRED_MAJOR)
        .is_some_and(|rest| rest.starts_with('.'))
}

/// Copies a C string into an owned one; a null pointer is the empty text.
///
/// # Safety
/// `text` is null or points to a NUL-terminated string that stays valid for the duration of the call.
unsafe fn text_of(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: not null, and NUL-terminated and valid for the call by this function's contract.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

#[cfg(windows)]
fn open(path: &Path) -> Result<libloading::Library, LoadError> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};

    // SAFETY: loading a library runs its DllMain, which is the point of loading libVLC. The path is absolute and
    // was resolved by this crate (never a bare name), and ALTERED_SEARCH_PATH makes the DLL's own dependency
    // (libvlccore.dll) resolve from its folder instead of the current directory.
    unsafe { Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }
        .map(libloading::Library::from)
        .map_err(|source| {
            // ERROR_BAD_EXE_FORMAT: a 64-bit DLL in a 32-bit process or the reverse, or not a PE file at all.
            // libloading keeps the code private; its Debug output is the bare number.
            let bad_exe_format =
                matches!(&source, libloading::Error::LoadLibraryExW { source: code } if format!("{code:?}") == "193");
            if bad_exe_format {
                LoadError::WrongArchitecture {
                    path: path.to_path_buf(),
                }
            } else {
                LoadError::LoadFailed {
                    path: path.to_path_buf(),
                    source,
                }
            }
        })
}

#[cfg(not(windows))]
fn open(path: &Path) -> Result<libloading::Library, LoadError> {
    // SAFETY: loading a library runs its initializers, which is the point of loading libVLC. The path is
    // absolute and was resolved by this crate.
    unsafe { libloading::Library::new(path) }.map_err(|source| {
        #[cfg(target_os = "macos")]
        if is_wrong_architecture(&describe(&source)) {
            return LoadError::WrongArchitecture {
                path: path.to_path_buf(),
            };
        }
        LoadError::LoadFailed {
            path: path.to_path_buf(),
            source,
        }
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;

    use super::*;

    /// A scratch folder removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-engine-vlc-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }

        /// A libVLC package as `fetch-engines` places it: the library, its core and one plugin.
        fn package(&self, relative: &str) -> PathBuf {
            let folder = self.0.join(relative);
            fs::create_dir_all(folder.join(PLUGINS_FOLDER).join("codec")).expect("create the plugins folder");
            fs::write(folder.join(LIBRARY_NAMES[0]), b"x").expect("write the library");
            fs::write(folder.join(CORE_NAME), b"x").expect("write the core library");
            fs::write(folder.join(PLUGINS_FOLDER).join("codec").join("plugin.dll"), b"x").expect("write a plugin");
            folder
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn path_of(folders: &[&Path]) -> OsString {
        std::env::join_paths(folders).expect("join the PATH")
    }

    // The searching functions as Windows and Linux answer them: the tests of their search run on macOS too.

    fn candidates(exe_dir: &Path, path_var: Option<&OsStr>) -> Vec<PathBuf> {
        files_for(false, Some(exe_dir), path_var)
    }

    fn locate(exe_dir: &Path, path_var: Option<&OsStr>) -> Option<PathBuf> {
        candidates(exe_dir, path_var).into_iter().find(|file| complete(file))
    }

    fn resolve(exe_dir: Option<&Path>, path_var: Option<&OsStr>) -> Result<PathBuf, LoadError> {
        first_complete(files_for(false, exe_dir, path_var))
    }

    #[test]
    fn the_macos_search_is_the_vlc_folder_and_the_bundle_frameworks_never_path() {
        let scratch = Scratch::new("mac");
        let exe = scratch.0.join("exe");
        // A complete libVLC on PATH, one loose beside the program and a VLC.app of the person's own.
        let on_path = scratch.package("elsewhere");
        let loose = scratch.package("exe");
        let vlc_app = scratch.package("Applications/VLC.app/Contents/MacOS/lib");
        let path_var = path_of(&[&on_path, &vlc_app]);
        let name = LIBRARY_NAMES[0];

        let searched = files_for(true, Some(&exe), Some(&path_var));
        assert_eq!(
            searched,
            [
                exe.join("vlc").join(name),
                exe.join("..").join("Frameworks").join("vlc").join(name),
            ]
        );
        assert!(!searched.contains(&loose.join(name)), "{searched:?}");
        let error = first_complete(searched).expect_err("neither folder holds libVLC yet");
        assert!(matches!(error, LoadError::NotFound { .. }), "{error:?}");

        // The bundle's folder, then the one beside the program, which comes first.
        let bundle = scratch.package("Frameworks/vlc");
        let found = first_complete(files_for(true, Some(&exe), Some(&path_var))).expect("the bundle's libVLC");
        assert_eq!(
            fs::canonicalize(&found).expect("it is there"),
            fs::canonicalize(bundle.join(name)).expect("it is there")
        );
        let beside = scratch.package("exe/vlc");
        let found = first_complete(files_for(true, Some(&exe), Some(&path_var)));
        assert_eq!(found.ok(), Some(beside.join(name)));

        assert!(files_for(true, Some(Path::new("target/debug")), Some(&path_var)).is_empty());
        let none = files_for(true, None, Some(&path_var));
        assert!(none.is_empty(), "no program folder, no search: {none:?}");
        assert_eq!(
            first_complete(none).expect_err("nothing").to_string(),
            "libVLC was not found: no folder could be searched"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_library_or_core_without_the_read_permission_is_not_there() {
        use std::os::unix::fs::PermissionsExt as _;

        let scratch = Scratch::new("unreadable");
        let exe = scratch.0.join("exe");
        let bundle = scratch.package("exe/vlc");
        for name in [LIBRARY_NAMES[0], CORE_NAME] {
            let file = bundle.join(name);
            fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).expect("take the permissions");
            // A superuser reads it all the same, and then there is nothing to check.
            if fs::File::open(&file).is_err() {
                assert_eq!(locate(&exe, None), None, "{name} cannot be read");
            }
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("give them back");
            assert_eq!(locate(&exe, None), Some(bundle.join(LIBRARY_NAMES[0])), "{name}");
        }
    }

    #[test]
    fn the_hints_of_macos_name_its_folders_and_the_others_stay() {
        let missing = LoadError::NotFound { searched: Vec::new() };

        assert!(missing.hint_for(true).contains("vlc folder of Sucrose.app"));
        assert!(
            missing
                .hint_for(false)
                .contains("next to sucrose.exe or in a PATH folder")
        );
        for error in [
            missing,
            LoadError::WrongArchitecture { path: PathBuf::new() },
            LoadError::UnsupportedVersion { found: String::new() },
        ] {
            let hint = error.hint_for(true);
            assert!(hint.contains("fetch-engines --engine libvlc"), "{hint}");
            assert!(!hint.contains(".exe") && !hint.contains("DLL"), "{hint}");
        }
    }

    #[test]
    fn a_file_without_code_for_this_processor_is_told_from_another_failure() {
        assert!(is_wrong_architecture(
            "dlopen(/x/vlc/libvlc.dylib, 0x0005): tried: '/x/vlc/libvlc.dylib' (mach-o file, but is an incompatible \
             architecture (have 'x86_64', need 'arm64'))"
        ));
        assert!(!is_wrong_architecture(
            "dlopen(/x/vlc/libvlc.dylib, 0x0005): Library not loaded: @rpath/libvlccore.dylib"
        ));
    }

    #[test]
    fn the_search_order_is_the_vlc_folder_the_exe_folder_then_absolute_path_entries() {
        let scratch = Scratch::new("order");
        let exe = scratch.0.join("exe");
        let one = scratch.0.join("one");
        let two = scratch.0.join("two");
        let path_var = path_of(&[&one, &two]);

        let found = candidates(&exe, Some(&path_var));

        let name = LIBRARY_NAMES[0];
        assert_eq!(
            found,
            [
                exe.join("vlc").join(name),
                exe.join(name),
                one.join("vlc").join(name),
                one.join(name),
                two.join("vlc").join(name),
                two.join(name),
            ]
        );
    }

    #[test]
    fn relative_empty_and_repeated_path_entries_are_never_searched() {
        let scratch = Scratch::new("relative");
        let exe = scratch.0.join("exe");
        let path_var = path_of(&[Path::new("relative"), Path::new(""), Path::new("."), &exe, &exe]);

        let found = candidates(&exe, Some(&path_var));

        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|file| file.is_absolute()), "{found:?}");
    }

    #[test]
    fn the_current_folder_is_not_searched_even_when_it_is_on_path() {
        let scratch = Scratch::new("current");
        let exe = scratch.0.join("exe");
        let current = scratch.0.join("current");
        let path_var = path_of(&[&current]);

        let folders = folders_with(Some(&exe), Some(&path_var), Some(&current));

        assert_eq!(folders, [exe]);
    }

    #[test]
    fn a_network_folder_on_path_is_not_searched() {
        assert!(is_network_folder(Path::new(r"\\server\share\vlc")) == cfg!(windows));
        assert!(!is_network_folder(Path::new("/usr/lib")));
    }

    #[test]
    fn locate_needs_the_core_library_and_the_plugins_beside_the_library() {
        let scratch = Scratch::new("locate");
        let exe = scratch.0.join("exe");
        let bundle = scratch.package("exe/vlc");

        assert_eq!(locate(&exe, Some(OsStr::new(""))), Some(bundle.join(LIBRARY_NAMES[0])));

        fs::remove_file(bundle.join(CORE_NAME)).expect("remove the core library");
        assert_eq!(locate(&exe, Some(OsStr::new(""))), None, "no core library");
        fs::write(bundle.join(CORE_NAME), b"x").expect("write the core library");

        fs::remove_dir_all(bundle.join(PLUGINS_FOLDER)).expect("remove the plugins");
        assert_eq!(locate(&exe, Some(OsStr::new(""))), None, "no plugins folder");
        fs::create_dir_all(bundle.join(PLUGINS_FOLDER)).expect("create an empty plugins folder");
        assert_eq!(locate(&exe, Some(OsStr::new(""))), None, "an empty plugins folder");
    }

    #[test]
    fn the_vlc_folder_wins_over_the_exe_folder_and_over_path() {
        let scratch = Scratch::new("wins");
        let exe = scratch.0.join("exe");
        let elsewhere = scratch.package("elsewhere");
        let beside = scratch.package("exe");
        let bundle = scratch.package("exe/vlc");
        let path_var = path_of(&[&elsewhere]);

        assert_eq!(locate(&exe, Some(&path_var)), Some(bundle.join(LIBRARY_NAMES[0])));
        fs::remove_dir_all(&bundle).expect("remove the vlc folder");
        assert_eq!(locate(&exe, Some(&path_var)), Some(beside.join(LIBRARY_NAMES[0])));
        fs::remove_file(beside.join(LIBRARY_NAMES[0])).expect("remove the library beside the exe");
        assert_eq!(locate(&exe, Some(&path_var)), Some(elsewhere.join(LIBRARY_NAMES[0])));
    }

    #[test]
    fn a_missing_library_lists_everything_that_was_searched() {
        let scratch = Scratch::new("missing");
        let exe = scratch.0.join("exe");

        let error = resolve(Some(&exe), Some(OsStr::new(""))).expect_err("nothing is there");

        let LoadError::NotFound { searched } = &error else {
            panic!("not NotFound: {error:?}");
        };
        assert_eq!(searched.len(), 2);
        assert!(error.hint().contains("fetch-engines --engine libvlc"));
    }

    #[test]
    fn a_relative_path_is_refused_before_anything_is_loaded() {
        let error = load(Path::new("libvlc.dll")).expect_err("a relative path");

        assert!(matches!(error, LoadError::NotAbsolute { .. }), "{error:?}");
    }

    #[test]
    fn only_a_3_x_release_is_supported() {
        assert!(is_supported_version("3.0.24 Vetinari"));
        assert!(is_supported_version("3.1.0"));
        assert!(!is_supported_version("4.0.0-dev Otto Hahn"));
        assert!(!is_supported_version("30.0.0"));
        assert!(!is_supported_version("2.2.8"));
        assert!(!is_supported_version(""));
        assert!(!is_supported_version("3"));
    }

    #[test]
    fn an_unsupported_version_has_a_repair_hint() {
        let error = LoadError::UnsupportedVersion {
            found: "4.0.0-dev".to_owned(),
        };

        assert!(error.to_string().contains("4.0.0-dev"));
        assert!(error.hint().contains("3.x"));
    }
}

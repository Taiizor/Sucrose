//! Clear Cache, Clear Store Cache, Clear Library and the folder sizes of the System page (SVC-08, D-30). The clears run on the
//! system worker ([`crate::system_ops`]); the main loop stops the wallpapers before Clear Cache and Clear Library and starts them
//! again after, so no folder is deleted under a renderer that holds a file in it. Nothing here follows a link: a link inside a
//! cleared folder is removed itself and its target is never touched (T-05-143).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use sucrose_config::model::Settings;
use sucrose_core::{library, theme::INFO_FILE};
use sucrose_ipc::portal::{DeleteOutcome, PortalEvent, SystemActionView, SystemSizesView};

use crate::{
    library_ops::Trash,
    logs,
    system_ops::busy,
    theme_ops::{self, ThemeDirs},
};

/// The folder of the store cache inside the cache folder (`Cache/Store`).
const STORE_FOLDER: &str = "Store";

/// What emptying a folder did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Emptied {
    /// The bytes of the files that were deleted.
    pub bytes: u64,
    /// How many entries could not be deleted (they stay).
    pub failed: u32,
}

/// Deletes everything inside `dir` but not `dir` itself. A link (a symbolic link or a junction) is removed as the link it is and
/// never followed; a file or folder that cannot be deleted is skipped and counted; a folder that is not there frees nothing.
fn empty_folder(dir: &Path) -> Emptied {
    let mut emptied = Emptied::default();
    let mut folders = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                emptied.failed += 1;
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let kind = meta.file_type();
            if kind.is_symlink() {
                // The link itself: a file symlink goes with remove_file, a directory symlink or a junction with remove_dir.
                if fs::remove_file(&path).or_else(|_| fs::remove_dir(&path)).is_err() {
                    emptied.failed += 1;
                }
            } else if kind.is_dir() {
                folders.push(path.clone());
                pending.push(path);
            } else {
                match remove_file(&path) {
                    Ok(()) => emptied.bytes = emptied.bytes.saturating_add(meta.len()),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => emptied.failed += 1,
                }
            }
        }
    }
    // The folders go after what was inside them, the deepest first (the walk finds a folder before its children).
    for folder in folders.into_iter().rev() {
        match fs::remove_dir(&folder) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => emptied.failed += 1,
        }
    }
    emptied
}

/// Deletes the file at `path`, also one marked read-only (a cache file can be).
fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let mut permissions = fs::metadata(path)?.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions)?;
            fs::remove_file(path)
        }
        other => other,
    }
}

/// Clear Cache: deletes everything inside `cache_dir` (the web data `<data>/Web` and the working copies `<data>/Properties` are
/// outside it and stay). The caller has stopped the wallpapers.
pub fn clear_cache(cache_dir: &Path) -> Emptied {
    let emptied = empty_folder(cache_dir);
    tracing::info!(bytes = emptied.bytes, failed = emptied.failed, "cache cleared");
    emptied
}

/// Clear Store Cache: deletes everything inside `Store` of `cache_dir`; the themes installed from the store stay in the library.
pub fn clear_store(cache_dir: &Path) -> Emptied {
    let emptied = empty_folder(&cache_dir.join(STORE_FOLDER));
    tracing::info!(bytes = emptied.bytes, failed = emptied.failed, "store cache cleared");
    emptied
}

/// What Clear Library did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LibraryCleared {
    /// How many theme folders went to the recycle bin.
    pub themes: u32,
    /// How many could not be moved (they stay).
    pub failed: u32,
}

/// Why Clear Library did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryRefused {
    /// The library folder is not one a clear may work on: not an absolute path, a drive or folder root, or a folder that holds the
    /// data folder.
    Unsafe,
}

/// Whether `library` may be cleared: an absolute path below a root that does not hold the data folder.
pub fn library_is_safe(library: &Path, data_dir: Option<&Path>) -> bool {
    if !library.is_absolute() || library.parent().is_none() {
        return false;
    }
    !data_dir.is_some_and(|data| data.starts_with(library))
}

/// The theme folders Clear Library moves, by name: the folders of `library` that hold a `SucroseInfo.json` (a valid theme, one that
/// needs a newer app, or one whose info file is broken). A folder without the file is not Sucrose's (the library may be a folder the
/// person shares with other things), and a staging folder or a name no library folder may have is left out too. The Portal's count and
/// the clear itself use this one list (WR-09). An error means the library cannot be listed.
fn theme_folders(library: &Path) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(library)?
        .flatten()
        .filter(|entry| entry.path().join(INFO_FILE).is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| theme_ops::is_library_folder(name))
        .collect();
    names.sort();
    Ok(names)
}

/// Clear Library: moves every theme folder of `library` to the recycle bin through `trash` (D-30) and deletes the themes' property
/// copies (D-27) as Delete Theme does. A folder that cannot be moved stays, is counted and the rest go on; a loose file, a link or a
/// staging folder is not a theme and stays, and neither does a folder without a `SucroseInfo.json` (WR-09). The caller has stopped the wallpapers and emptied the selection ([`clear_selection`]).
/// `dirs.library` must be `library`; `data_dir` is the data folder, which a library may not hold.
///
/// # Errors
///
/// [`LibraryRefused::Unsafe`] when `library` is not a folder a clear may work on; nothing is touched then.
pub fn clear_library(
    library: &Path,
    dirs: &ThemeDirs,
    trash: &dyn Trash,
    data_dir: Option<&Path>,
) -> Result<LibraryCleared, LibraryRefused> {
    if !library_is_safe(library, data_dir) || dirs.library != library {
        tracing::warn!("library clear refused, the library folder is not one a clear may work on");
        return Err(LibraryRefused::Unsafe);
    }
    let mut cleared = LibraryCleared::default();
    match theme_folders(library) {
        Ok(names) => {
            for name in names {
                match theme_ops::delete(&name, dirs, trash) {
                    DeleteOutcome::Deleted => cleared.themes += 1,
                    DeleteOutcome::Failed => cleared.failed += 1,
                    // Not a folder, a link or gone already: not a theme to move.
                    DeleteOutcome::Missing | DeleteOutcome::Playing => {}
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => cleared.failed += 1,
    }
    tracing::info!(themes = cleared.themes, failed = cleared.failed, "library cleared");
    Ok(cleared)
}

/// Empties what Clear Library unselects: `Library.Selected`, and every stored wallpaper of `Engine.DisplayAssignments` (the
/// entries go, so no monitor names a theme that is not there; a file with no list stays without one).
pub fn clear_selection(settings: &mut Settings) {
    settings.library.selected.clear();
    if let Some(list) = &mut settings.engine.display_assignments {
        list.clear();
    }
}

/// What keeps a clear from starting: any of these makes it answer Busy and touch nothing (the legacy Clear Cache killed every
/// Sucrose process instead).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClearBusy {
    /// A library move or another clear is going on.
    pub moving: bool,
    /// The library maintenance runs.
    pub maintenance: bool,
    /// The store worker has work.
    pub store: bool,
    /// The theme worker has work.
    pub themes: bool,
    /// Another system job runs or waits.
    pub system: bool,
    /// An update package is downloaded or checked into `Cache/Bundle`; it holds back Clear Cache only (WR-08).
    pub update: bool,
    /// A prerequisite install downloads and runs from `Cache/Install`; it holds back Clear Cache only (WR-08).
    pub install: bool,
}

/// The answer that refuses the clear `action` while something is [busy](ClearBusy), `None` when it may start.
#[must_use]
pub fn gate(action: SystemActionView, busy_now: ClearBusy) -> Option<PortalEvent> {
    let ClearBusy {
        moving,
        maintenance,
        store,
        themes,
        system,
        update,
        install,
    } = busy_now;
    // The update and the prerequisite install work inside the cache folder, which only Clear Cache empties.
    let cache_in_use = action == SystemActionView::ClearCache && (update || install);
    (moving || maintenance || store || themes || system || cache_in_use).then(|| busy(action))
}

/// The folder sizes of the System page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SystemSizes {
    /// The bytes of the `Log` folder.
    pub log_bytes: u64,
    /// The bytes Clear Logs deletes now.
    pub log_clearable_bytes: u64,
    /// The bytes of the `Cache` folder.
    pub cache_bytes: u64,
    /// The bytes of `Cache/Store`.
    pub store_bytes: u64,
    /// The bytes of the library.
    pub library_bytes: u64,
    /// How many themes the library holds.
    pub library_themes: u32,
}

impl From<SystemSizes> for SystemSizesView {
    fn from(sizes: SystemSizes) -> Self {
        Self {
            log_bytes: sizes.log_bytes,
            log_clearable_bytes: sizes.log_clearable_bytes,
            cache_bytes: sizes.cache_bytes,
            store_bytes: sizes.store_bytes,
            library_bytes: sizes.library_bytes,
            library_themes: sizes.library_themes,
        }
    }
}

/// The bytes of the files below `dir` without following a link; a folder that is not there or cannot be read counts as zero.
fn bytes_of(dir: Option<&Path>) -> u64 {
    dir.and_then(|dir| library::folder_size(dir).ok()).unwrap_or(0)
}

/// Measures the folders: `log_dir`, `cache_dir` (and its store folder) and `library` (with its theme count); the clearable log
/// bytes are those of the plan Clear Logs deletes (`keep` are the files of the processes that run now, 05-60).
#[must_use]
pub fn sizes(log_dir: Option<&Path>, cache_dir: Option<&Path>, library: Option<&Path>, keep: &[String]) -> SystemSizes {
    let store: Option<PathBuf> = cache_dir.map(|dir| dir.join(STORE_FOLDER));
    SystemSizes {
        log_bytes: bytes_of(log_dir),
        log_clearable_bytes: log_dir.map_or(0, |dir| logs::clear_plan(dir, keep).bytes),
        cache_bytes: bytes_of(cache_dir),
        store_bytes: bytes_of(store.as_deref()),
        library_bytes: bytes_of(library),
        library_themes: library
            .and_then(|dir| theme_folders(dir).ok())
            .map_or(0, |names| u32::try_from(names.len()).unwrap_or(u32::MAX)),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::service::properties::{PropertiesKind, copy_path};

    /// A scratch folder of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-clean-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }

        fn put(&self, relative: &str, bytes: usize) {
            let path = self.path(relative);
            fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
            fs::write(path, vec![b'x'; bytes]).expect("a file");
        }

        /// Asserts that `path` is inside this scratch folder: no test of this module ever works outside it.
        fn inside(&self, path: &Path) -> PathBuf {
            assert!(
                path.starts_with(&self.0),
                "{} is outside the scratch folder",
                path.display()
            );
            assert!(self.0.starts_with(std::env::temp_dir()));
            path.to_path_buf()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A bin that records the folders it was given and removes them (the folder is "in the bin"); names in `refuse` are refused.
    #[derive(Default)]
    struct FakeBin {
        moved: RefCell<Vec<PathBuf>>,
        refuse: Vec<String>,
    }

    impl Trash for FakeBin {
        fn move_to_trash(&self, path: &Path) -> Result<(), String> {
            let name = path.file_name().expect("a name").to_string_lossy().into_owned();
            if self.refuse.contains(&name) {
                return Err("the bin refused the folder".to_owned());
            }
            fs::remove_dir_all(path).map_err(|error| error.to_string())?;
            self.moved.borrow_mut().push(path.to_path_buf());
            Ok(())
        }
    }

    fn dirs_of(scratch: &Scratch) -> ThemeDirs {
        ThemeDirs {
            library: scratch.path("Library"),
            properties_cache: Some(scratch.path("Cache/Properties")),
            properties: Some(scratch.path("Properties")),
        }
    }

    /// A link at `link` to the folder `target`: a junction on Windows (needs no privilege), a symbolic link elsewhere.
    fn make_link(link: &Path, target: &Path) {
        #[cfg(windows)]
        {
            // A symbolic link needs a privilege (or Developer Mode); a junction needs none but starts a process.
            if std::os::windows::fs::symlink_dir(target, link).is_ok() {
                return;
            }
            let status = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .expect("cmd runs");
            assert!(
                status.status.success(),
                "the junction was made: {}{}",
                String::from_utf8_lossy(&status.stdout),
                String::from_utf8_lossy(&status.stderr)
            );
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).expect("a symbolic link");
        }
    }

    #[test]
    fn clear_cache_empties_the_cache_folder_and_keeps_web_data_and_properties() {
        let scratch = Scratch::new("cache");
        scratch.put("Cache/a.bin", 10);
        scratch.put("Cache/Store/Anime/key/Preview.gif", 100);
        scratch.put("Cache/Content/deep/er/page.html", 1000);
        scratch.put("Web/Cef/state.db", 7);
        scratch.put("Properties/ThemeSucrose.json", 5);
        let cache = scratch.inside(&scratch.path("Cache"));

        let emptied = clear_cache(&cache);

        assert_eq!(emptied, Emptied { bytes: 1110, failed: 0 });
        assert!(cache.is_dir(), "the Cache folder itself stays");
        assert_eq!(
            fs::read_dir(&cache).expect("readable").count(),
            0,
            "nothing is left inside it"
        );
        assert!(
            scratch.path("Web/Cef/state.db").is_file(),
            "the web data is outside the cache"
        );
        assert!(
            scratch.path("Properties/ThemeSucrose.json").is_file(),
            "so are the working copies"
        );
    }

    #[test]
    fn clear_store_empties_only_cache_store() {
        let scratch = Scratch::new("store");
        scratch.put("Cache/Store/Store.json", 30);
        scratch.put("Cache/Store/Anime/key/Preview.gif", 70);
        scratch.put("Cache/Other/keep.bin", 9);
        scratch.put("Library/Theme/SucroseInfo.json", 3);
        let cache = scratch.inside(&scratch.path("Cache"));

        let emptied = clear_store(&cache);

        assert_eq!(emptied, Emptied { bytes: 100, failed: 0 });
        assert!(cache.join("Store").is_dir(), "the Store folder stays");
        assert_eq!(fs::read_dir(cache.join("Store")).expect("readable").count(), 0);
        assert!(
            cache.join("Other/keep.bin").is_file(),
            "the rest of the cache is not touched"
        );
        assert!(
            scratch.path("Library/Theme/SucroseInfo.json").is_file(),
            "installed themes stay in the library"
        );
    }

    #[test]
    fn clear_library_moves_every_theme_to_the_bin_and_unselects() {
        let scratch = Scratch::new("library");
        scratch.put("Library/one/SucroseInfo.json", 1);
        scratch.put("Library/two/SucroseInfo.json", 1);
        scratch.put("Library/stuck/SucroseInfo.json", 1);
        scratch.put("Library/half.tmp/file", 1);
        scratch.put("Library/loose.txt", 1);
        // A folder the person keeps in the same place: no info file, so not a theme.
        scratch.put("Library/Documents/notes.txt", 1);
        let dirs = dirs_of(&scratch);
        scratch.inside(&dirs.library);
        let bin = FakeBin {
            refuse: vec!["stuck".to_owned()],
            ..FakeBin::default()
        };
        assert_eq!(
            sizes(None, None, Some(&dirs.library), &[]).library_themes,
            3,
            "the question counts the folders the clear moves"
        );

        let cleared = clear_library(&dirs.library, &dirs, &bin, None).expect("a library that may be cleared");

        assert_eq!(
            cleared,
            LibraryCleared { themes: 2, failed: 1 },
            "a folder that cannot move is counted"
        );
        let mut moved: Vec<String> = bin
            .moved
            .borrow()
            .iter()
            .map(|path| path.file_name().expect("a name").to_string_lossy().into_owned())
            .collect();
        moved.sort();
        assert_eq!(moved, ["one", "two"], "the rest went on after the refusal");
        assert!(scratch.path("Library/stuck").is_dir(), "the refused folder stays");
        assert!(
            scratch.path("Library/Documents/notes.txt").is_file(),
            "a folder without an info file is not a theme and stays"
        );
        assert!(
            scratch.path("Library/half.tmp").is_dir(),
            "a staging folder is not a theme"
        );
        assert!(
            scratch.path("Library/loose.txt").is_file(),
            "a loose file is not a theme"
        );

        // Unselect: the selection and every stored wallpaper are emptied.
        let mut settings = Settings::default();
        settings.library.selected = "one".to_owned();
        settings.engine.display_assignments = Some(vec![sucrose_config::model::DisplayAssignment {
            monitor_id: "m".to_owned(),
            device_name: "d".to_owned(),
            theme: "two".to_owned(),
        }]);
        clear_selection(&mut settings);
        assert!(settings.library.selected.is_empty());
        assert_eq!(settings.engine.display_assignments, Some(Vec::new()));
        let mut legacy = Settings::default();
        legacy.library.selected = "one".to_owned();
        clear_selection(&mut legacy);
        assert!(legacy.library.selected.is_empty());
        assert_eq!(
            legacy.engine.display_assignments, None,
            "a file with no list stays without one"
        );
    }

    #[test]
    fn clear_library_deletes_the_properties_copies_of_the_themes() {
        let scratch = Scratch::new("copies");
        scratch.put("Library/one/SucroseInfo.json", 1);
        scratch.put("Library/other/SucroseInfo.json", 1);
        let dirs = dirs_of(&scratch);
        scratch.put("Cache/Properties/one.json", 4);
        scratch.put("Cache/Properties/stranger.json", 4);
        let properties = dirs.properties.clone().expect("a properties folder");
        let mut copies = Vec::new();
        for folder in ["one", "other", "stranger"] {
            for kind in PropertiesKind::ALL {
                let path = copy_path(&properties, folder, kind).expect("a working copy path");
                fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
                fs::write(&path, b"{}").expect("a copy");
                copies.push((folder, path));
            }
        }
        let bin = FakeBin::default();

        let cleared = clear_library(&dirs.library, &dirs, &bin, None).expect("a library that may be cleared");

        assert_eq!(cleared.themes, 2);
        for (folder, path) in &copies {
            assert_eq!(
                path.exists(),
                *folder == "stranger",
                "the copy {} of {folder}: only a theme that is not in the library keeps its copies",
                path.display()
            );
        }
        assert!(
            !scratch.path("Cache/Properties/one.json").exists(),
            "the cached copy goes too"
        );
        assert!(scratch.path("Cache/Properties/stranger.json").exists());
    }

    #[test]
    fn a_second_clear_frees_nothing_and_still_answers_done() {
        let scratch = Scratch::new("twice");
        scratch.put("Cache/Store/x.bin", 40);
        scratch.put("Cache/y.bin", 2);
        scratch.put("Library/one/SucroseInfo.json", 1);
        let cache = scratch.inside(&scratch.path("Cache"));
        let dirs = dirs_of(&scratch);
        let bin = FakeBin::default();

        assert_eq!(clear_store(&cache).bytes, 40);
        assert_eq!(
            clear_store(&cache),
            Emptied::default(),
            "a second Clear Store frees 0 bytes"
        );
        assert_eq!(clear_cache(&cache).bytes, 2);
        assert_eq!(
            clear_cache(&cache),
            Emptied::default(),
            "a second Clear Cache frees 0 bytes"
        );
        assert_eq!(
            clear_library(&dirs.library, &dirs, &bin, None).expect("cleared").themes,
            1
        );
        assert_eq!(
            clear_library(&dirs.library, &dirs, &bin, None).expect("cleared"),
            LibraryCleared::default(),
            "a second Clear Library moves nothing and is not refused"
        );
        // A folder that is not there at all is the same: nothing to free.
        assert_eq!(clear_cache(&scratch.path("Missing")), Emptied::default());
    }

    #[test]
    fn sizes_count_files_without_following_links() {
        let scratch = Scratch::new("links");
        scratch.put("Cache/a.bin", 10);
        scratch.put("Cache/Store/b.bin", 20);
        scratch.put("Outside/big.bin", 5000);
        // Joined part by part: cmd reads a forward slash in the link path as a switch.
        make_link(&scratch.path("Cache").join("Link"), &scratch.path("Outside"));
        let cache = scratch.inside(&scratch.path("Cache"));

        let measured = sizes(None, Some(&cache), None, &[]);

        assert_eq!(measured.cache_bytes, 30, "the link's target is not counted");
        assert_eq!(measured.store_bytes, 20);
        assert_eq!(measured.library_bytes, 0);
        assert_eq!(measured.library_themes, 0);

        // Clearing removes the link itself and never reaches its target.
        let emptied = clear_cache(&cache);
        assert_eq!(emptied, Emptied { bytes: 30, failed: 0 });
        assert!(
            scratch.path("Outside/big.bin").is_file(),
            "the target of a link is untouched"
        );
        assert!(!scratch.path("Cache/Link").exists());
    }

    #[test]
    fn a_clear_while_the_store_or_theme_worker_runs_answers_busy() {
        for action in [
            SystemActionView::ClearCache,
            SystemActionView::ClearStore,
            SystemActionView::ClearLibrary,
        ] {
            assert_eq!(
                gate(action, ClearBusy::default()),
                None,
                "nothing holds work: the clear may start"
            );
            for busy_now in [
                ClearBusy {
                    moving: true,
                    ..ClearBusy::default()
                },
                ClearBusy {
                    maintenance: true,
                    ..ClearBusy::default()
                },
                ClearBusy {
                    store: true,
                    ..ClearBusy::default()
                },
                ClearBusy {
                    themes: true,
                    ..ClearBusy::default()
                },
                ClearBusy {
                    system: true,
                    ..ClearBusy::default()
                },
            ] {
                assert_eq!(gate(action, busy_now), Some(busy(action)), "{busy_now:?} answers Busy");
            }
        }
    }

    #[test]
    fn clear_cache_waits_for_an_update_or_an_install_that_works_in_the_cache() {
        for busy_now in [
            ClearBusy {
                update: true,
                ..ClearBusy::default()
            },
            ClearBusy {
                install: true,
                ..ClearBusy::default()
            },
        ] {
            let action = SystemActionView::ClearCache;
            assert_eq!(gate(action, busy_now), Some(busy(action)), "{busy_now:?} answers Busy");
            // The other clears do not touch the files of the update or the install.
            for other in [SystemActionView::ClearStore, SystemActionView::ClearLibrary] {
                assert_eq!(
                    gate(other, busy_now),
                    None,
                    "{other:?} is not held back by {busy_now:?}"
                );
            }
        }
    }

    #[test]
    fn the_log_sizes_hold_the_clearable_bytes_of_the_clear_plan() {
        let scratch = Scratch::new("logs");
        scratch.put("Log/Service.2026-01-02.log", 100);
        scratch.put("Log/Service.2026-01-01.log", 40);
        scratch.put("Log/Portal.2026-01-01.log", 2);
        let log_dir = scratch.inside(&scratch.path("Log"));
        let keep = logs::current_run_files("2026-01-02", false, &[]);

        let measured = sizes(Some(&log_dir), None, None, &keep);

        assert_eq!(measured.log_bytes, 142);
        assert_eq!(measured.log_clearable_bytes, 42);
        assert_eq!(
            measured.log_clearable_bytes,
            logs::clear_plan(&log_dir, &keep).bytes,
            "the same plan Clear Logs deletes"
        );
    }

    #[test]
    fn a_library_that_is_a_root_or_holds_the_data_folder_is_refused() {
        let scratch = Scratch::new("unsafe");
        let data = scratch.path("Data");
        let held = ThemeDirs {
            library: scratch.path(""),
            properties_cache: None,
            properties: None,
        };
        let bin = FakeBin::default();

        assert_eq!(
            clear_library(&held.library, &held, &bin, Some(&data)),
            Err(LibraryRefused::Unsafe),
            "a folder that holds the data folder"
        );
        let relative = ThemeDirs {
            library: PathBuf::from("Library"),
            properties_cache: None,
            properties: None,
        };
        assert_eq!(
            clear_library(&relative.library, &relative, &bin, None),
            Err(LibraryRefused::Unsafe),
            "a relative path"
        );
        let root = Path::new(std::path::MAIN_SEPARATOR_STR);
        let rooted = ThemeDirs {
            library: root.to_path_buf(),
            properties_cache: None,
            properties: None,
        };
        assert_eq!(
            clear_library(root, &rooted, &bin, None),
            Err(LibraryRefused::Unsafe),
            "a root"
        );
        assert!(bin.moved.borrow().is_empty());
    }
}

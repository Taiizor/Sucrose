//! The macOS folders the folder guard refuses by name (THEM-01, D-25): the home folder, Desktop, Documents and Downloads,
//! the two Applications folders (the guard's Program Files kind) and /System and /Library (its Windows kind, the OS's own
//! folders). macOS compares paths without regard to letter case on its default volumes. Pure: compiled and tested on
//! every OS; macOS asks for the home folder.

use std::path::{Path, PathBuf};

use sucrose_core::guard::{KnownFolder, KnownFolders};

/// The folders of a user whose home folder is `home`, the machine's own included.
pub(crate) fn folders(home: &Path) -> KnownFolders {
    listed([
        (home.to_path_buf(), KnownFolder::Profile),
        (home.join("Desktop"), KnownFolder::Desktop),
        (home.join("Documents"), KnownFolder::Documents),
        (home.join("Downloads"), KnownFolder::Downloads),
        (home.join("Applications"), KnownFolder::ProgramFiles),
    ])
}

/// The folders when the home folder is not known: the machine's own only.
pub(crate) fn without_home() -> KnownFolders {
    listed([])
}

/// `user` and the machine's folders, each path once.
fn listed(user: impl IntoIterator<Item = (PathBuf, KnownFolder)>) -> KnownFolders {
    let machine = [
        ("/Applications", KnownFolder::ProgramFiles),
        ("/System", KnownFolder::Windows),
        ("/Library", KnownFolder::Windows),
    ];
    let mut entries: Vec<(PathBuf, KnownFolder)> = Vec::new();
    let machine = machine.map(|(path, kind)| (PathBuf::from(path), kind));
    for (path, kind) in user.into_iter().chain(machine) {
        if !entries.iter().any(|(known, _)| known == &path) {
            entries.push((path, kind));
        }
    }
    KnownFolders {
        entries,
        case_insensitive: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(folders: &KnownFolders, kind: KnownFolder) -> Vec<PathBuf> {
        folders.get(kind).map(Path::to_path_buf).collect()
    }

    #[test]
    fn the_mac_folders_the_guard_refuses_are_listed_once() {
        let folders = folders(Path::new("/Users/someone"));
        let expected = [
            ("/Users/someone", KnownFolder::Profile),
            ("/Users/someone/Desktop", KnownFolder::Desktop),
            ("/Users/someone/Documents", KnownFolder::Documents),
            ("/Users/someone/Downloads", KnownFolder::Downloads),
            ("/Users/someone/Applications", KnownFolder::ProgramFiles),
            ("/Applications", KnownFolder::ProgramFiles),
            ("/System", KnownFolder::Windows),
            ("/Library", KnownFolder::Windows),
        ]
        .map(|(path, kind)| (PathBuf::from(path), kind));

        assert!(folders.case_insensitive);
        assert_eq!(folders.entries, expected);

        // A home folder at the root puts its Applications folder on the machine's: listed once.
        let at_root = super::folders(Path::new("/"));
        assert_eq!(
            paths(&at_root, KnownFolder::ProgramFiles),
            [PathBuf::from("/Applications")]
        );

        let alone = without_home();
        assert!(alone.case_insensitive);
        assert_eq!(alone.entries, expected[5..]);
    }

    #[test]
    fn the_home_folder_is_the_profile() {
        let folders = folders(Path::new("/Users/someone"));

        assert_eq!(paths(&folders, KnownFolder::Profile), [PathBuf::from("/Users/someone")]);
    }
}

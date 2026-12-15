//! The Windows known folders the folder guard refuses by name (THEM-01, D-25): the user profile, Desktop, Documents, Downloads, the
//! two Program Files folders and the Windows folder, from `SHGetKnownFolderPath`. A folder the OS cannot name (a redirected or
//! removed one) is left out of the list; Windows compares paths without regard to letter case.

use std::path::PathBuf;

use sucrose_core::guard::{KnownFolder, KnownFolders};

use crate::{PlatformError, install::InstallFolders};
use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_Profile,
            FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_Programs,
            FOLDERID_Windows, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        },
    },
    core::GUID,
};

/// The path the OS names for the known folder `id`, or none.
pub(super) fn folder_path(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `id` is a valid GUID that outlives the call; no access token is passed (the current user's folder); on success the
    // call returns a NUL-terminated wide string that the caller owns and frees once with `CoTaskMemFree` on every path below.
    let text = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: `text` is the valid NUL-terminated string the call returned and is not used after this read.
    let path = unsafe { text.to_string() }.ok();
    // SAFETY: `text` came from `SHGetKnownFolderPath`, which documents `CoTaskMemFree` as its release, and is freed once here.
    unsafe { CoTaskMemFree(Some(text.as_ptr().cast())) };
    path.filter(|path| !path.is_empty()).map(PathBuf::from)
}

/// The three folders the installer works in (05-85): LocalAppData, Desktop and the Start Menu Programs folder. Only the paths
/// are read.
pub(super) fn install_folders() -> Result<InstallFolders, PlatformError> {
    let named = |id: &GUID, what: &str| {
        folder_path(id).ok_or_else(|| PlatformError::Failed {
            context: "known folders",
            message: format!("the OS names no {what} folder"),
        })
    };
    Ok(InstallFolders {
        local_app_data: named(&FOLDERID_LocalAppData, "local app data")?,
        desktop: named(&FOLDERID_Desktop, "desktop")?,
        programs: named(&FOLDERID_Programs, "start menu programs")?,
    })
}

/// The known folders of this machine, each only when the OS names it.
pub(super) fn known_folders() -> KnownFolders {
    let wanted: [(&GUID, KnownFolder); 8] = [
        (&FOLDERID_Profile, KnownFolder::Profile),
        (&FOLDERID_Desktop, KnownFolder::Desktop),
        (&FOLDERID_Documents, KnownFolder::Documents),
        (&FOLDERID_Downloads, KnownFolder::Downloads),
        (&FOLDERID_ProgramFiles, KnownFolder::ProgramFiles),
        (&FOLDERID_ProgramFilesX64, KnownFolder::ProgramFiles),
        (&FOLDERID_ProgramFilesX86, KnownFolder::ProgramFiles),
        (&FOLDERID_Windows, KnownFolder::Windows),
    ];
    let mut entries: Vec<(PathBuf, KnownFolder)> = Vec::new();
    for (id, kind) in wanted {
        if let Some(path) = folder_path(id)
            && !entries.iter().any(|(known, _)| known == &path)
        {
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

    #[test]
    fn known_folders_lists_the_windows_folders() {
        let folders = known_folders();

        assert!(folders.case_insensitive);
        for kind in [
            KnownFolder::Profile,
            KnownFolder::Desktop,
            KnownFolder::Documents,
            KnownFolder::Downloads,
            KnownFolder::ProgramFiles,
            KnownFolder::Windows,
        ] {
            let mut paths = folders.get(kind).peekable();
            assert!(paths.peek().is_some(), "{kind:?} is listed");
            for path in paths {
                assert!(path.is_absolute(), "{kind:?} is an absolute path");
            }
        }
        assert!(folders.get(KnownFolder::Windows).all(|path| path.is_dir()));
    }
}

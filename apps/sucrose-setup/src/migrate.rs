//! The C# program folders in the swap (SVC-04, D-04, D-09).
//!
//! A C# install has 18 program folders directly in the root ([`CLASSIC_FOLDERS`]). The setup ends every process whose image lies
//! inside one of them, renames each to `<name>.old-<id>` in the same swap as `App`, removes the GPU-preference values of those
//! folders and deletes the renamed folders only after the new service ran; a failure renames them back. Only these 18 names are
//! ever touched: the root's other folders and files, and `%AppData%\Sucrose`, are not.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    install::{InstallError, InstallOs, remove_tree, rename_retry},
    layout::CLASSIC_FOLDERS,
};

/// What follows the name of a classic folder while the swap holds it aside (the id of the run comes after).
pub const OLD_SUFFIX: &str = ".old-";

fn old_path(root: &Path, name: &str, id: &str) -> PathBuf {
    root.join(format!("{name}{OLD_SUFFIX}{id}"))
}

/// The names of the C# program folders that exist in `root`, in the order of [`CLASSIC_FOLDERS`].
#[must_use]
pub fn classic_folders_present(root: &Path) -> Vec<&'static str> {
    CLASSIC_FOLDERS
        .iter()
        .copied()
        .filter(|name| root.join(name).is_dir())
        .collect()
}

/// Ends the processes whose program file lies inside one of the `present` classic folders (found by image path, never by name:
/// the C# updater that started the setup is one of them, as the legacy bundle ended it too).
///
/// # Errors
/// [`InstallError::Os`] when the process list cannot be read or a process cannot be ended.
pub fn stop_classic(os: &dyn InstallOs, root: &Path, present: &[&str]) -> Result<(), InstallError> {
    let mut pids = Vec::new();
    for name in present {
        pids.extend(os.processes_under(&root.join(name)).map_err(InstallError::Os)?);
    }
    pids.sort_unstable();
    pids.dedup();
    if pids.is_empty() {
        return Ok(());
    }
    tracing::info!("setup closing classic processes={}", pids.len());
    os.stop(&pids).map_err(InstallError::Os)
}

/// Renames each `present` classic folder to `<name>.old-<id>`; when one rename fails the ones done are renamed back.
///
/// # Errors
/// The error of the rename that failed.
pub fn swap_classic(root: &Path, present: &[&str], id: &str) -> io::Result<()> {
    let mut done: Vec<&str> = Vec::new();
    for name in present {
        if let Err(error) = rename_retry(&root.join(name), &old_path(root, name, id)) {
            let _ = restore_classic(root, &done, id);
            return Err(error);
        }
        done.push(name);
    }
    Ok(())
}

/// Renames each `<name>.old-<id>` of `present` back to `<name>` (the install is put back as it was).
///
/// # Errors
/// The text of the first rename that failed; the others are still tried.
pub fn restore_classic(root: &Path, present: &[&str], id: &str) -> Result<(), String> {
    let mut problem = None;
    for name in present {
        let held = old_path(root, name, id);
        if !held.is_dir() {
            continue;
        }
        if let Err(error) = rename_retry(&held, &root.join(name)) {
            tracing::warn!(%error, "setup could not put a classic folder back");
            problem.get_or_insert_with(|| format!("the classic folder {name} could not be put back: {error}"));
        }
    }
    problem.map_or(Ok(()), Err)
}

/// Deletes the `<name>.old-<id>` folders of `present`: the new service ran, so the C# program files are not needed again.
pub fn remove_classic_old(root: &Path, present: &[&str], id: &str) {
    for name in present {
        remove_tree(&old_path(root, name, id));
    }
}

/// Removes the GPU-preference values whose names lie inside a `present` classic folder (the C# program files' own choices, D-10).
/// A value of any other folder, `App` and the root itself included, is never named.
pub fn remove_classic_gpu_values(os: &dyn InstallOs, root: &Path, present: &[&str]) {
    for name in present {
        match os.remove_gpu_values_under(&root.join(name)) {
            Ok(removed) if !removed.is_empty() => {
                tracing::info!("setup removed gpu values folder={name} count={}", removed.len());
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "setup could not remove the GPU values of {name}"),
        }
    }
}

/// What a setup that was cut off leaves of the classic folders: a `<name>.old-<id>` folder with no `<name>` is renamed back (the
/// newest one when there are several), and every other one is deleted. A setup deletes these folders only when it is done, so a
/// folder still there means the C# install was not replaced.
///
/// # Errors
/// The root cannot be read, or a folder cannot be put back.
pub fn recover_classic(root: &Path) -> Result<(), io::Error> {
    let names: Vec<String> = fs::read_dir(root)?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    for classic in CLASSIC_FOLDERS {
        let prefix = format!("{classic}{OLD_SUFFIX}");
        let mut held: Vec<PathBuf> = names
            .iter()
            .filter(|name| name.starts_with(&prefix))
            .map(|name| root.join(name))
            .filter(|path| path.is_dir())
            .collect();
        held.sort();
        if !root.join(classic).exists()
            && let Some(newest) = held.pop()
        {
            tracing::warn!("setup puts the classic folder {classic} back");
            rename_retry(&newest, &root.join(classic))?;
        }
        for stale in held {
            remove_tree(&stale);
        }
    }
    Ok(())
}

//! The native save dialog (SVC-07, TRAY-02): the `IFileSaveDialog` the legacy tray's Create Log File reached through WPF's
//! `SaveFileDialog`: a title, a file type filter in the `Text|*.ext|Text|*.ext` form, a name the field starts with and the Desktop
//! as the first folder. The dialog is owned by no window. It asks before it overwrites a file and only returns a file system path.
//!
//! The call enters its own single-threaded COM apartment on the thread that calls it and leaves it after the last COM object of
//! the call was released; a thread that already is an apartment of another kind keeps it (`RPC_E_CHANGED_MODE`). It blocks until the
//! person answers, so the caller is a thread made for it, never the service loop. No test opens it (it would put a real window on the
//! desktop): the filter and the extension are parsed by plain functions that the tests drive.

use std::{ffi::OsString, os::windows::ffi::OsStrExt as _, os::windows::ffi::OsStringExt as _, path::PathBuf};

use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, RPC_E_CHANGED_MODE},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, IBindCtx,
        },
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FOLDERID_Desktop, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
            FileSaveDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
        },
    },
    core::PCWSTR,
};

use super::known_folders::folder_path;

/// COM on the calling thread for the length of one call.
struct Apartment {
    owned: bool,
}

impl Apartment {
    fn enter() -> Option<Self> {
        // SAFETY: no pointer is passed; a success (S_OK or S_FALSE) is paired with the CoUninitialize in Drop.
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result.is_ok() {
            Some(Self { owned: true })
        } else if result == RPC_E_CHANGED_MODE {
            // The thread is another kind of apartment already: it keeps it and this call never uninitializes it.
            Some(Self { owned: false })
        } else {
            tracing::warn!(code = result.0, "the save dialog cannot start COM");
            None
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: pairs the successful CoInitializeEx of `enter` on this thread; every COM object of the call was dropped
            // before, because the guard is the first local of the caller.
            unsafe { CoUninitialize() };
        }
    }
}

/// The type filter `filter` (`Text|*.ext|Text|*.ext`, the legacy form) as (name, pattern) pairs; a trailing name without a pattern is
/// ignored, and a filter with no pair at all is every file.
fn parse_filter(filter: &str) -> Vec<(String, String)> {
    let parts: Vec<&str> = filter.split('|').collect();
    let pairs: Vec<(String, String)> = parts
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|[name, spec]| !name.is_empty() && !spec.is_empty())
        .map(|[name, spec]| ((*name).to_owned(), (*spec).to_owned()))
        .collect();
    if pairs.is_empty() {
        vec![("All Files (*.*)".to_owned(), "*.*".to_owned())]
    } else {
        pairs
    }
}

/// The extension the dialog adds to a name typed without one: the one plain extension of the first filter's first pattern
/// (`*.zip` gives `zip`), none for `*.*`.
fn default_extension(pairs: &[(String, String)]) -> Option<String> {
    let pattern = pairs.first()?.1.split(';').next()?;
    let extension = pattern.strip_prefix("*.")?;
    (!extension.is_empty() && !extension.contains(['*', '?', '.'])).then(|| extension.to_owned())
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The dialog's answer: the chosen path, `None` for a cancel.
fn show(title: &str, filter: &str, default_name: &str) -> windows::core::Result<Option<PathBuf>> {
    // SAFETY: plain COM creation of the system's file save dialog class in this thread's apartment; the returned interface is
    // owned by `dialog` and released when it drops.
    let dialog: IFileSaveDialog = unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) }?;
    // SAFETY: plain calls on the live interface; the dialog copies every string it is given, so the buffers below only have to
    // live for the call that takes them.
    unsafe {
        let options = dialog.GetOptions()?;
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST)?;
        let title = wide(title);
        dialog.SetTitle(PCWSTR(title.as_ptr()))?;
        let pairs = parse_filter(filter);
        let texts: Vec<(Vec<u16>, Vec<u16>)> = pairs.iter().map(|(name, spec)| (wide(name), wide(spec))).collect();
        let specs: Vec<COMDLG_FILTERSPEC> = texts
            .iter()
            .map(|(name, spec)| COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()),
                pszSpec: PCWSTR(spec.as_ptr()),
            })
            .collect();
        dialog.SetFileTypes(&specs)?;
        dialog.SetFileTypeIndex(1)?;
        if let Some(extension) = default_extension(&pairs) {
            let extension = wide(&extension);
            dialog.SetDefaultExtension(PCWSTR(extension.as_ptr()))?;
        }
        let name = wide(default_name);
        dialog.SetFileName(PCWSTR(name.as_ptr()))?;
        // The Desktop is where the legacy dialog starts; a Desktop the OS cannot name leaves the dialog's own first folder.
        if let Some(desktop) = folder_path(&FOLDERID_Desktop) {
            let path: Vec<u16> = desktop.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
            if let Ok(folder) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(path.as_ptr()), None::<&IBindCtx>)
            {
                dialog.SetFolder(&folder)?;
            }
        }
        match dialog.Show(None) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(error) => return Err(error),
        }
        let item = dialog.GetResult()?;
        let text = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = OsString::from_wide(text.as_wide());
        // The shell allocated the string: it is freed once here, after the copy above.
        CoTaskMemFree(Some(text.as_ptr().cast()));
        Ok(Some(PathBuf::from(path)))
    }
}

/// Shows the dialog and returns the path the person chose; `None` for a cancel or a dialog that cannot be shown (logged without the
/// path).
pub(crate) fn pick_save_path(title: &str, filter: &str, default_name: &str) -> Option<PathBuf> {
    let _apartment = Apartment::enter()?;
    match show(title, filter, default_name) {
        Ok(path) => path,
        Err(error) => {
            tracing::warn!(code = error.code().0, "the save dialog failed");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legacy_zip_filter_becomes_two_pairs_and_the_extension_is_zip() {
        let pairs = parse_filter("ZIP Files (*.zip)|*.zip|All Files (*.*)|*.*");

        assert_eq!(
            pairs,
            [
                ("ZIP Files (*.zip)".to_owned(), "*.zip".to_owned()),
                ("All Files (*.*)".to_owned(), "*.*".to_owned())
            ]
        );
        assert_eq!(default_extension(&pairs), Some("zip".to_owned()));
    }

    #[test]
    fn a_filter_without_a_pair_is_every_file_and_has_no_extension() {
        for filter in ["", "Only a name", "Name|"] {
            let pairs = parse_filter(filter);

            assert_eq!(pairs, [("All Files (*.*)".to_owned(), "*.*".to_owned())], "{filter:?}");
            assert_eq!(default_extension(&pairs), None);
        }
    }

    #[test]
    fn a_pattern_list_gives_the_first_plain_extension_only() {
        assert_eq!(
            default_extension(&[("Pictures".to_owned(), "*.png;*.jpg".to_owned())]),
            Some("png".to_owned())
        );
        assert_eq!(default_extension(&[("Odd".to_owned(), "data*".to_owned())]), None);
    }
}

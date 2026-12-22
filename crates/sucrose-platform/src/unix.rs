//! What macOS and Linux share: the uid of the user and a folder that is theirs alone, where the IPC socket lives.
//!
//! Nothing here reads the environment (`TMPDIR`, `XDG_RUNTIME_DIR`, `USER`): the service, its renderers and the Portal
//! can be started with different environments and must still come to the same folder (06-CONTEXT D-48).

#[cfg(not(target_os = "macos"))]
use std::{fs, os::unix::fs::MetadataExt, path::Path};

use std::path::PathBuf;

/// The numeric uid of the user this process runs as, the key of that user on macOS.
pub fn current_uid() -> u32 {
    // SAFETY: getuid takes no argument, reads only the credentials of the process and cannot fail.
    unsafe { libc::getuid() }
}

/// The temporary folder of this user: on macOS the one the OS keeps per user (`/var/folders/.../T/`), on Linux
/// `/run/user/<uid>` of systemd-logind when it is a real folder of the user that nobody else can enter. Both are closed
/// to other users. Without one it is the shared `/tmp`: whoever puts something there has to make a folder of their own
/// in it and check it.
pub fn user_temp_dir() -> PathBuf {
    own_folder().unwrap_or_else(|| PathBuf::from("/tmp"))
}

#[cfg(target_os = "macos")]
fn own_folder() -> Option<PathBuf> {
    use std::{
        ffi::{CStr, OsStr},
        os::unix::ffi::OsStrExt,
        ptr,
    };

    // SAFETY: a null buffer of length 0 only asks how long the value is, its NUL included.
    let needed = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, ptr::null_mut(), 0) };
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0_u8; needed];
    // SAFETY: the buffer is writable for the length passed with it, and confstr writes no more than that.
    let written = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buffer.as_mut_ptr().cast(), buffer.len()) };
    if written == 0 || written > buffer.len() {
        return None;
    }
    let value = CStr::from_bytes_until_nul(&buffer).ok()?;
    let folder = PathBuf::from(OsStr::from_bytes(value.to_bytes()));
    folder.is_absolute().then_some(folder)
}

#[cfg(not(target_os = "macos"))]
fn own_folder() -> Option<PathBuf> {
    let uid = current_uid();
    let folder = Path::new("/run/user").join(uid.to_string());
    is_private_folder(&folder, uid).then_some(folder)
}

/// Whether `folder` is a folder itself (not a link to one), owned by `uid`, with no right for the group or others.
#[cfg(not(target_os = "macos"))]
fn is_private_folder(folder: &Path, uid: u32) -> bool {
    fs::symlink_metadata(folder)
        .is_ok_and(|metadata| metadata.is_dir() && metadata.uid() == uid && metadata.mode() & 0o077 == 0)
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::MetadataExt, process::Command};

    use super::*;

    #[test]
    fn current_uid_matches_id_u() {
        let output = Command::new("id").arg("-u").output().expect("id runs");
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            current_uid().to_string(),
            String::from_utf8_lossy(&output.stdout).trim()
        );
    }

    #[test]
    fn user_temp_dir_is_an_existing_absolute_folder() {
        let folder = user_temp_dir();
        assert!(folder.is_absolute(), "{}", folder.display());
        let metadata = fs::metadata(&folder).expect("the folder exists");
        assert!(metadata.is_dir(), "{}", folder.display());
        // /tmp, the fallback, belongs to root and is open to everyone.
        if cfg!(target_os = "macos") || folder.starts_with("/run/user") {
            assert_eq!(metadata.uid(), current_uid(), "{}", folder.display());
            assert_eq!(metadata.mode() & 0o077, 0, "{}", folder.display());
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn only_a_real_folder_closed_to_others_is_taken_as_the_runtime_folder() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        /// A folder of this test process, removed on drop.
        struct Scratch(PathBuf);

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let scratch = Scratch(std::env::temp_dir().join(format!("sucrose-platform-unix-{}", std::process::id())));
        let folder = scratch.0.join("runtime");
        fs::create_dir_all(&folder).expect("the scratch folder");
        let mode = |mode| {
            fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).expect("the mode can be set");
        };
        let uid = current_uid();

        mode(0o700);
        assert!(is_private_folder(&folder, uid));
        assert!(
            !is_private_folder(&folder, uid.wrapping_add(1)),
            "another user's folder"
        );
        for open in [0o750, 0o705, 0o720, 0o701] {
            mode(open);
            assert!(!is_private_folder(&folder, uid), "mode {open:o}");
        }
        mode(0o700);
        let link = scratch.0.join("link");
        symlink(&folder, &link).expect("a link to the folder");
        assert!(!is_private_folder(&link, uid), "a link");
        let file = scratch.0.join("file");
        fs::write(&file, b"").expect("a file");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("the mode can be set");
        assert!(!is_private_folder(&file, uid), "a file");
        assert!(!is_private_folder(&scratch.0.join("missing"), uid), "nothing there");
    }
}

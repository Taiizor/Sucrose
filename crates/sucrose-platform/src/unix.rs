//! What macOS and Linux share: the uid of the user, a folder that is theirs alone, where the IPC socket lives, and the
//! signals that end a process.
//!
//! Nothing here reads the environment (`TMPDIR`, `XDG_RUNTIME_DIR`, `USER`): the service, its renderers and the Portal
//! can be started with different environments and must still come to the same folder (06-CONTEXT D-48).

#[cfg(not(target_os = "macos"))]
use std::{fs, os::unix::fs::MetadataExt};

use std::{
    ffi::CString,
    io, mem,
    os::unix::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    ptr,
};

/// The numeric uid of the user this process runs as, the key of that user on macOS.
pub fn current_uid() -> u32 {
    // SAFETY: getuid takes no argument, reads only the credentials of the process and cannot fail.
    unsafe { libc::getuid() }
}

/// Ends this process with the exit code `code` and nothing else: no destructor, no handler of a library and no buffer
/// of another thread is waited for. For a process that a library keeps from its ordinary end.
pub fn end_process(code: i32) -> ! {
    // SAFETY: _exit takes a number, touches no memory of the process and does not return.
    unsafe { libc::_exit(code) }
}

/// The signals that ask a process to end.
const TERMINATION_SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];

/// Runs `work` and then puts back what SIGTERM, SIGINT and SIGHUP did in this process before it. For the start of a
/// library that takes these signals over, as Chromium does: its handler would turn the `kill` of a renderer into a clean
/// exit, which the service leaves alone instead of starting a new one.
pub fn keep_termination_signals<T>(work: impl FnOnce() -> T) -> T {
    let before = TERMINATION_SIGNALS.map(|signal| (signal, signal_action(signal)));
    let result = work();
    for (signal, action) in before {
        // SAFETY: `action` is what sigaction gave for this signal and lives until the call returns; no old action is
        // asked for. The call fails only for a signal that cannot be caught, and none of the three is one.
        unsafe { libc::sigaction(signal, &raw const action, ptr::null_mut()) };
    }
    result
}

/// What this process does at `signal`, one of [`TERMINATION_SIGNALS`].
fn signal_action(signal: libc::c_int) -> libc::sigaction {
    // SAFETY: a sigaction is integers and, on Linux, an optional function pointer, and all of them may be zero.
    let mut action: libc::sigaction = unsafe { mem::zeroed() };
    // SAFETY: no new action is set, and the old one is written into `action`, which lives until the call returns.
    unsafe { libc::sigaction(signal, ptr::null(), &raw mut action) };
    action
}

/// The temporary folder of this user: on macOS the one the OS keeps per user (`/var/folders/.../T/`), on Linux
/// `/run/user/<uid>` of systemd-logind when it is a real folder of the user that nobody else can enter. Both are closed
/// to other users. Without one it is the shared `/tmp`: whoever puts something there has to make a folder of their own
/// in it and check it.
pub fn user_temp_dir() -> PathBuf {
    own_folder().unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// Sets the access and modification time of `path` itself to now: of a link and not of what it names, and also of a
/// socket, which cannot be opened. macOS cleans its temporary folder by these times (06-PROBE.md, `b_dirhelper`).
///
/// # Errors
/// When the OS refuses, as for a path that is not there; [`io::ErrorKind::InvalidInput`] for a path with a NUL.
pub fn touch(path: &Path) -> io::Result<()> {
    let name = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the path holds a NUL"))?;
    let now = libc::timespec {
        tv_sec: 0,
        tv_nsec: libc::UTIME_NOW,
    };
    let times = [now, now];
    // SAFETY: the path is a NUL-terminated CString and the times are the array of two that utimensat reads; both live
    // until the call returns, and the call writes through neither.
    let result = unsafe { libc::utimensat(libc::AT_FDCWD, name.as_ptr(), times.as_ptr(), libc::AT_SYMLINK_NOFOLLOW) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(target_os = "macos")]
fn own_folder() -> Option<PathBuf> {
    use std::ffi::{CStr, OsStr};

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

    /// The test program runs this test again in a process of its own, which ends before the harness can say anything.
    #[test]
    fn a_process_ends_at_once_with_its_code() {
        const CHILD: &str = "SUCROSE_TEST_END_PROCESS";
        if std::env::var_os(CHILD).is_some() {
            end_process(21);
        }
        let status = Command::new(std::env::current_exe().expect("the test program"))
            .args(["--exact", "unix::tests::a_process_ends_at_once_with_its_code"])
            .env(CHILD, "1")
            .output()
            .expect("the test program runs")
            .status;
        assert_eq!(status.code(), Some(21));
    }

    #[test]
    fn a_library_that_takes_the_termination_signals_does_not_keep_them() {
        extern "C" fn own(_signal: libc::c_int) {}

        let set = |signal, action| {
            // SAFETY: `own` only returns, so it may run at any point, and the other two actions are the system's own.
            let before = unsafe { libc::signal(signal, action) };
            assert_ne!(before, libc::SIG_ERR, "signal {signal}");
        };
        let actions = || TERMINATION_SIGNALS.map(|signal| signal_action(signal).sa_sigaction);
        // A handler of the process itself, as the service's loop has one, beside the default of the other two.
        set(libc::SIGTERM, own as *const () as libc::sighandler_t);
        let before = actions();
        assert_eq!(before[0], own as *const () as libc::sighandler_t);

        let (answer, during) = keep_termination_signals(|| {
            for signal in TERMINATION_SIGNALS {
                set(signal, libc::SIG_IGN);
            }
            (7, actions())
        });
        let after = actions();
        set(libc::SIGTERM, libc::SIG_DFL);

        assert_eq!(answer, 7);
        assert_eq!(during, [libc::SIG_IGN; 3], "the library had taken them");
        assert_eq!(after, before);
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

    #[test]
    fn touch_renews_the_times_of_a_link_itself_and_not_of_its_target() {
        use std::os::unix::fs::symlink;

        /// A folder of this test process, removed on drop.
        struct Scratch(PathBuf);

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let scratch = Scratch(std::env::temp_dir().join(format!("sucrose-platform-touch-{}", std::process::id())));
        fs::create_dir_all(&scratch.0).expect("the scratch folder");
        let file = scratch.0.join("file");
        let link = scratch.0.join("link");
        fs::write(&file, b"").expect("a file");
        symlink(&file, &link).expect("a link");
        let age = |path: &Path| {
            let status = Command::new("touch")
                .args(["-h", "-t", "202601010000"])
                .arg(path)
                .status()
                .expect("touch runs");
            assert!(status.success(), "{status}");
        };
        let changed = |path: &Path| fs::symlink_metadata(path).expect("metadata").mtime();
        age(&file);
        age(&link);
        let old = changed(&file);

        touch(&link).expect("the link's times");
        assert!(changed(&link) > old, "the link is young");
        assert_eq!(changed(&file), old, "its target is left");

        touch(&file).expect("the file's times");
        assert!(changed(&file) > old);
        assert_eq!(
            touch(&scratch.0.join("missing")).map_err(|error| error.kind()),
            Err(io::ErrorKind::NotFound)
        );
        assert_eq!(
            touch(Path::new("a\0b")).map_err(|error| error.kind()),
            Err(io::ErrorKind::InvalidInput)
        );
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

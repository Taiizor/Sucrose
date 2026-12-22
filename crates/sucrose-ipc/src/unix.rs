//! The Unix endpoint (06-CONTEXT D-48 item 1): a socket in a folder only its user can enter.
//!
//! The socket is `<user temp>/sucrose-<uid>/<hash of the endpoint name>.sock`. The folder is 0700 and is used only when
//! it is a real folder of that user, the socket is 0600, and a lock file beside it keeps one listener per endpoint, so
//! the socket a crashed service left behind is replaced by the next one. Each side of a connection also checks that the
//! other runs as the same user. The pure rules are also compiled into the tests of a Windows build.

use std::{io, path::Path};

#[cfg(unix)]
use std::{
    fs::{self, File},
    os::unix::fs::{DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _},
    path::PathBuf,
};

#[cfg(unix)]
use interprocess::local_socket::{
    GenericFilePath, ListenerOptions, Stream, ToFsName as _,
    traits::{Listener as _, Stream as _, StreamCommon as _},
};

#[cfg(unix)]
use crate::IpcError;
use crate::fnv1a64;

/// The longest socket path of macOS (`sun_path` holds 104 bytes, the NUL included). Linux allows a few more, one limit
/// serves both.
const MAX_SOCKET_PATH: usize = 103;

/// The socket file of an endpoint: the hash of its name, so the path stays short whatever the name holds.
fn socket_file_name(endpoint: &str) -> String {
    format!("{:016x}.sock", fnv1a64(endpoint.as_bytes()))
}

/// The lock file beside the socket of an endpoint.
fn lock_file_name(endpoint: &str) -> String {
    format!("{:016x}.lock", fnv1a64(endpoint.as_bytes()))
}

/// Refuses a socket path the OS could not hold, so it is never cut short.
fn check_path_len(path: &Path) -> io::Result<()> {
    let length = path.as_os_str().len();
    if length > MAX_SOCKET_PATH {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "the socket path {} is {length} bytes; a Unix socket allows {MAX_SOCKET_PATH}",
                path.display()
            ),
        ));
    }
    Ok(())
}

/// What may be done with the socket folder as it was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderVerdict {
    /// A folder of this user that nobody else can enter.
    Private,
    /// A folder of this user with rights for the group or others, which are taken away before it is used.
    FixMode,
    /// Not a folder of this user: nothing is created in it.
    Refuse(&'static str),
}

fn folder_verdict(is_dir: bool, is_symlink: bool, owner: u32, mode: u32, uid: u32) -> FolderVerdict {
    if is_symlink {
        FolderVerdict::Refuse("it is a link")
    } else if !is_dir {
        FolderVerdict::Refuse("it is not a folder")
    } else if owner != uid {
        FolderVerdict::Refuse("it belongs to another user")
    } else if mode & 0o077 != 0 {
        FolderVerdict::FixMode
    } else {
        FolderVerdict::Private
    }
}

/// Whether the other end of a connection may be talked to: it runs as `own`. An end whose user the OS does not tell is
/// refused.
fn peer_allowed(peer_euid: Option<u32>, own: u32) -> bool {
    peer_euid == Some(own)
}

/// The effective uid of the other end of a connection, `None` when the OS cannot say.
#[cfg(unix)]
fn peer_euid(stream: &Stream) -> Option<u32> {
    stream.peer_creds().ok().and_then(|creds| creds.euid())
}

/// The next connection of a process of the user `uid`. One of another user is dropped and the wait goes on: it is not an
/// error of the listener, so it cannot use up the error budget of an accept loop.
#[cfg(unix)]
pub(crate) fn accept_peer(listener: &interprocess::local_socket::Listener, uid: u32) -> Result<Stream, IpcError> {
    loop {
        let stream = listener.accept()?;
        let euid = peer_euid(&stream);
        if peer_allowed(euid, uid) {
            return Ok(stream);
        }
        tracing::warn!(peer_euid = ?euid, "refused a connection from another user");
    }
}

/// The socket folder of the user `uid` under `base`.
#[cfg(unix)]
fn user_folder(base: &Path, uid: u32) -> PathBuf {
    base.join(format!("sucrose-{uid}"))
}

#[cfg(unix)]
fn socket_path(base: &Path, uid: u32, endpoint: &str) -> io::Result<PathBuf> {
    let path = user_folder(base, uid).join(socket_file_name(endpoint));
    check_path_len(&path)?;
    Ok(path)
}

/// Creates the socket folder, or takes the one that is there when it is this user's own.
///
/// `base` may be the shared `/tmp`: another user can prepare the name first, which is refused here. A folder that passed
/// cannot be swapped afterwards, because the sticky bit of a shared folder keeps others from renaming or removing it.
#[cfg(unix)]
fn private_dir(base: &Path, uid: u32) -> io::Result<PathBuf> {
    let folder = user_folder(base, uid);
    if let Err(error) = fs::DirBuilder::new().mode(0o700).create(&folder)
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    let verdict = |found: &fs::Metadata| {
        folder_verdict(
            found.is_dir(),
            found.file_type().is_symlink(),
            found.uid(),
            found.mode(),
            uid,
        )
    };
    let mut found = fs::symlink_metadata(&folder)?;
    if verdict(&found) == FolderVerdict::FixMode {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))?;
        found = fs::symlink_metadata(&folder)?;
    }
    let reason = match verdict(&found) {
        FolderVerdict::Private => return Ok(folder),
        FolderVerdict::FixMode => "it cannot be closed to other users",
        FolderVerdict::Refuse(reason) => reason,
    };
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "the socket folder {} is not used: {reason} (owner uid {}, mode {:o})",
            folder.display(),
            found.uid(),
            found.mode() & 0o7777
        ),
    ))
}

/// Takes the lock that says "this endpoint has a listener". The file stays: removing it would let two listeners lock two
/// different files.
#[cfg(unix)]
fn take_lock(path: &Path) -> Result<File, IpcError> {
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(fs::TryLockError::WouldBlock) => Err(IpcError::AlreadyRunning),
        Err(fs::TryLockError::Error(error)) => Err(IpcError::Io(error)),
    }
}

/// Listens for the endpoint under `base`. The returned file holds the lock and must live as long as the listener, and be
/// dropped after it.
#[cfg(unix)]
pub(crate) fn bind_at(
    base: &Path,
    uid: u32,
    endpoint: &str,
) -> Result<(interprocess::local_socket::Listener, File), IpcError> {
    let folder = private_dir(base, uid)?;
    let path = socket_path(base, uid, endpoint)?;
    let lock = take_lock(&folder.join(lock_file_name(endpoint)))?;
    // Only the holder of the lock gets here, so a socket file that is in the way was left by a listener that is gone.
    let options = ListenerOptions::new()
        .name(path.as_path().to_fs_name::<GenericFilePath>()?)
        .try_overwrite(true);
    // Linux takes the mode before the socket file exists. interprocess refuses the option on macOS, where the mode is
    // only set below and the 0700 folder covers the moment in between.
    #[cfg(target_os = "linux")]
    let options = {
        use interprocess::os::unix::local_socket::ListenerOptionsExt as _;
        options.mode(0o600)
    };
    let listener = options.create_sync()?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    Ok((listener, lock))
}

/// Connects to the listener of the endpoint under `base`. Nothing is created: without a listener the error is the OS's
/// "not found" or "connection refused". A listener of another user fails with [`IpcError::PeerRefused`] before anything
/// is sent to it.
#[cfg(unix)]
pub(crate) fn connect_at(base: &Path, uid: u32, endpoint: &str) -> Result<Stream, IpcError> {
    let path = socket_path(base, uid, endpoint)?;
    let stream = Stream::connect(path.as_path().to_fs_name::<GenericFilePath>()?)?;
    let euid = peer_euid(&stream);
    if !peer_allowed(euid, uid) {
        return Err(IpcError::PeerRefused { euid });
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_file_name_is_the_endpoint_hash() {
        // The published FNV-1a 64 value of "foobar".
        assert_eq!(socket_file_name("foobar"), "85944171f73967e8.sock");
        assert_eq!(lock_file_name("foobar"), "85944171f73967e8.lock");
        assert_ne!(
            socket_file_name("Sucrose.Service.501"),
            socket_file_name("Sucrose.Service.502")
        );
    }

    #[test]
    fn a_folder_verdict_refuses_links_other_owners_and_open_modes() {
        let verdict = |is_dir, is_symlink, owner, mode| folder_verdict(is_dir, is_symlink, owner, mode, 501);

        assert_eq!(verdict(true, false, 501, 0o40700), FolderVerdict::Private);
        for open in [0o40750, 0o40705, 0o40720, 0o40701, 0o41777] {
            assert_eq!(verdict(true, false, 501, open), FolderVerdict::FixMode, "{open:o}");
        }
        let refused = [
            (verdict(false, true, 501, 0o120_777), "it is a link"),
            (verdict(false, false, 501, 0o100_600), "it is not a folder"),
            (verdict(true, false, 0, 0o40700), "it belongs to another user"),
            (verdict(true, false, 502, 0o40777), "it belongs to another user"),
        ];
        for (found, expected) in refused {
            assert!(
                matches!(found, FolderVerdict::Refuse(reason) if reason == expected),
                "{found:?} instead of {expected}"
            );
        }
    }

    #[test]
    fn the_path_length_limit_is_103_bytes() {
        assert!(check_path_len(Path::new(&"a".repeat(103))).is_ok());

        let error = check_path_len(Path::new(&"a".repeat(104))).expect_err("one byte too many");

        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("104 bytes"), "{error}");
    }

    #[test]
    fn only_the_same_user_is_allowed_as_peer() {
        assert!(peer_allowed(Some(501), 501));
        assert!(peer_allowed(Some(0), 0));
        for other in [Some(0), Some(502), None] {
            assert!(!peer_allowed(other, 501), "{other:?}");
        }
    }

    #[cfg(unix)]
    mod sockets {
        use std::{
            io::Read as _,
            os::unix::{
                fs::{chown, symlink},
                net::{UnixListener, UnixStream},
            },
            sync::{
                Barrier,
                atomic::{AtomicU32, Ordering},
                mpsc,
            },
            thread,
            time::Duration,
        };

        use super::*;
        use crate::Connection;

        const ENDPOINT: &str = "Sucrose.Service.test";

        /// A base folder of one test, removed on drop. Its name is short: the temporary folder of macOS already takes
        /// half of a socket path.
        struct Scratch(PathBuf);

        impl Scratch {
            fn new() -> Self {
                static NEXT: AtomicU32 = AtomicU32::new(0);
                let path = std::env::temp_dir().join(format!(
                    "si{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                fs::create_dir_all(&path).expect("the scratch folder");
                Self(path)
            }
        }

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        fn uid() -> u32 {
            sucrose_platform::current_uid()
        }

        fn mode_of(path: &Path) -> u32 {
            fs::symlink_metadata(path).expect("metadata").mode() & 0o7777
        }

        /// One message each way between a client of `base` and the listener.
        fn talk(listener: interprocess::local_socket::Listener, base: &Path) {
            let server = thread::spawn(move || {
                let mut connection = Connection {
                    stream: accept_peer(&listener, uid()).expect("accept"),
                };
                let asked: String = connection.recv().expect("the question");
                connection.send(&format!("{asked} pong")).expect("the answer");
                listener
            });

            let mut client = Connection {
                stream: connect_at(base, uid(), ENDPOINT).expect("connect"),
            };
            client.send(&"ping".to_owned()).expect("send");
            let answer: String = client.recv().expect("the answer");

            assert_eq!(answer, "ping pong");
            drop(server.join().expect("the server thread"));
        }

        #[test]
        fn a_listener_and_a_client_of_one_user_meet_on_the_private_socket() {
            let base = Scratch::new();
            let (listener, _lock) = bind_at(&base.0, uid(), ENDPOINT).expect("bind");

            let path = socket_path(&base.0, uid(), ENDPOINT).expect("the path");
            assert!(path.exists(), "{}", path.display());
            talk(listener, &base.0);
        }

        #[test]
        fn the_socket_folder_is_0700_and_the_socket_0600() {
            let base = Scratch::new();
            let (_listener, _lock) = bind_at(&base.0, uid(), ENDPOINT).expect("bind");

            let folder = user_folder(&base.0, uid());
            assert_eq!(mode_of(&folder), 0o700);
            assert_eq!(mode_of(&folder.join(socket_file_name(ENDPOINT))), 0o600);
            assert_eq!(mode_of(&folder.join(lock_file_name(ENDPOINT))), 0o600);
        }

        #[test]
        fn a_second_private_dir_on_the_same_base_uses_the_existing_folder() {
            let base = Scratch::new();

            let first = private_dir(&base.0, uid()).expect("created");
            fs::write(first.join("kept"), b"").expect("a file in it");
            let second = private_dir(&base.0, uid()).expect("taken");

            assert_eq!(first, second);
            assert!(second.join("kept").exists());
            assert_eq!(mode_of(&second), 0o700);
        }

        #[test]
        fn a_socket_folder_open_to_others_is_closed_again() {
            let base = Scratch::new();
            let folder = private_dir(&base.0, uid()).expect("created");
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).expect("the mode can be set");

            let (_listener, _lock) = bind_at(&base.0, uid(), ENDPOINT).expect("bind");

            assert_eq!(mode_of(&folder), 0o700);
        }

        #[test]
        fn a_second_listener_on_the_same_endpoint_is_already_running() {
            let base = Scratch::new();
            let first = bind_at(&base.0, uid(), ENDPOINT).expect("bind");

            let second = bind_at(&base.0, uid(), ENDPOINT);
            assert!(matches!(second, Err(IpcError::AlreadyRunning)), "{second:?}");

            // The first is untouched by the refused one, and its end frees the endpoint.
            connect_at(&base.0, uid(), ENDPOINT).expect("the first still listens");
            drop(first);
            bind_at(&base.0, uid(), ENDPOINT).expect("free again");
        }

        #[test]
        fn concurrent_starts_give_one_listener() {
            const STARTS: usize = 8;
            for _ in 0..25 {
                let base = Scratch::new();
                let barrier = Barrier::new(STARTS);

                // The winner is kept until every start has answered, or a late one would find the endpoint free.
                let results: Vec<_> = thread::scope(|scope| {
                    let starts: Vec<_> = (0..STARTS)
                        .map(|_| {
                            scope.spawn(|| {
                                barrier.wait();
                                bind_at(&base.0, uid(), ENDPOINT)
                            })
                        })
                        .collect();
                    starts.into_iter().map(|start| start.join().expect("a start")).collect()
                });

                assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1, "{results:?}");
                for result in results.iter().filter(|result| result.is_err()) {
                    assert!(matches!(result, Err(IpcError::AlreadyRunning)), "{result:?}");
                }
                connect_at(&base.0, uid(), ENDPOINT).expect("the winner listens");
            }
        }

        #[test]
        fn a_stale_socket_file_is_replaced_by_the_next_listener() {
            let base = Scratch::new();
            private_dir(&base.0, uid()).expect("the folder");
            let path = socket_path(&base.0, uid(), ENDPOINT).expect("the path");
            // The standard listener does not remove its file, as a crashed service would not.
            drop(UnixListener::bind(&path).expect("a listener that goes away"));
            assert!(path.exists(), "the file stays");
            assert!(connect_at(&base.0, uid(), ENDPOINT).is_err(), "nobody listens");

            let (listener, _lock) = bind_at(&base.0, uid(), ENDPOINT).expect("the file is replaced");

            talk(listener, &base.0);
        }

        #[test]
        fn a_symlinked_socket_folder_is_refused() {
            let base = Scratch::new();
            let target = base.0.join("target");
            fs::create_dir(&target).expect("the target");
            fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).expect("the mode can be set");
            symlink(&target, user_folder(&base.0, uid())).expect("a link");

            let result = bind_at(&base.0, uid(), ENDPOINT);

            assert!(
                matches!(&result, Err(IpcError::Io(error)) if error.kind() == io::ErrorKind::PermissionDenied),
                "{result:?}"
            );
            assert_eq!(
                fs::read_dir(&target).expect("the target").count(),
                0,
                "nothing is created"
            );
        }

        #[test]
        fn the_peer_of_one_user_is_accepted() {
            let base = Scratch::new();
            let (listener, _lock) = bind_at(&base.0, uid(), ENDPOINT).expect("bind");
            let server = thread::spawn(move || {
                let accepted = accept_peer(&listener, uid()).expect("the client is accepted");
                (peer_euid(&accepted), listener)
            });

            let client = connect_at(&base.0, uid(), ENDPOINT).expect("the server is accepted");

            assert_eq!(peer_euid(&client), Some(uid()));
            assert_eq!(server.join().expect("the server thread").0, Some(uid()));
        }

        #[test]
        fn a_peer_of_another_user_is_dropped_without_ending_accept() {
            let base = Scratch::new();
            let (listener, _lock) = bind_at(&base.0, uid(), ENDPOINT).expect("bind");
            let path = socket_path(&base.0, uid(), ENDPOINT).expect("the path");
            let (returned, accept_returned) = mpsc::channel();
            // The listener is told it belongs to another user, so this process is a stranger to it. The thread waits for
            // a peer it accepts until the test process ends.
            thread::spawn(move || {
                let _ = returned.send(accept_peer(&listener, uid().wrapping_add(1)).map(drop));
            });

            for _ in 0..2 {
                let mut stranger = UnixStream::connect(&path).expect("connect");
                stranger
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .expect("a read timeout");
                assert_eq!(stranger.read(&mut [0; 1]).expect("the server hangs up"), 0);
            }

            let answer = accept_returned.recv_timeout(Duration::from_millis(100));
            assert!(answer.is_err(), "accept returned: {answer:?}");
        }

        #[test]
        fn a_server_of_another_user_is_refused() {
            let base = Scratch::new();
            let (_listener, _lock) = bind_at(&base.0, uid(), ENDPOINT).expect("bind");
            // A client that runs as another user, led to this process's listener.
            let other = uid().wrapping_add(1);
            symlink(user_folder(&base.0, uid()), user_folder(&base.0, other)).expect("a link");

            let result = connect_at(&base.0, other, ENDPOINT);

            assert!(
                matches!(result, Err(IpcError::PeerRefused { euid }) if euid == Some(uid())),
                "{result:?}"
            );
        }

        /// Only root can give a folder to another user; without it the test says so and checks the rule alone.
        #[test]
        #[allow(clippy::print_stderr, reason = "says why the part that needs root did not run")]
        fn a_socket_folder_of_another_owner_is_refused() {
            const OTHER: u32 = 12_345;
            if uid() != 0 {
                eprintln!("a_socket_folder_of_another_owner_is_refused: needs root to chown, checking the rule only");
                assert_eq!(
                    folder_verdict(true, false, uid().wrapping_add(1), 0o40700, uid()),
                    FolderVerdict::Refuse("it belongs to another user")
                );
                return;
            }
            let base = Scratch::new();
            let folder = private_dir(&base.0, uid()).expect("created");
            chown(&folder, Some(OTHER), None).expect("root can give the folder away");

            let result = bind_at(&base.0, uid(), ENDPOINT);

            let Err(IpcError::Io(error)) = result else {
                panic!("{result:?}");
            };
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            let text = error.to_string();
            assert!(text.contains(&folder.display().to_string()), "{text}");
            assert!(
                text.contains("belongs to another user (owner uid 12345, mode 700)"),
                "{text}"
            );
            assert_eq!(
                fs::read_dir(&folder).expect("the folder").count(),
                0,
                "nothing is created"
            );
        }

        #[test]
        fn a_socket_path_longer_than_103_bytes_is_refused() {
            let base = Scratch::new();
            let deep = base.0.join("x".repeat(90));
            fs::create_dir(&deep).expect("a long base");

            let result = bind_at(&deep, uid(), ENDPOINT);

            assert!(
                matches!(&result, Err(IpcError::Io(error)) if error.kind() == io::ErrorKind::InvalidInput),
                "{result:?}"
            );
            let folder = user_folder(&deep, uid());
            assert_eq!(
                fs::read_dir(folder).expect("the folder").count(),
                0,
                "nothing is created"
            );
        }
    }
}

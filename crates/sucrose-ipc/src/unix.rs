//! The Unix endpoint (06-CONTEXT D-48 item 1): a socket in a folder only its user can enter.
//!
//! The socket is `<user temp>/sucrose-<uid>/<hash of the endpoint name>.sock`. The folder is 0700 and is used only when
//! it is a real folder of that user, the socket is 0600, and a lock file beside it keeps one listener per endpoint, so
//! the socket a crashed service left behind is replaced by the next one. Each side of a connection also checks that the
//! other runs as the same user. A listener that runs for long keeps its files with an [`EndpointKeeper`], so that the
//! cleaning of the temporary folder finds nothing old and a lost socket comes back. The pure rules are also compiled
//! into the tests of a Windows build.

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

use crate::fnv1a64;
#[cfg(unix)]
use crate::{Checked, IpcError, Listener};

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

/// What a check finds of the lock of an endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LockFound {
    /// The file at the lock's path is the one this listener holds.
    Held,
    /// No file is there, or one this listener does not hold.
    Gone,
    /// Another file is there and another listener holds it.
    Others,
}

/// What a check does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The socket folder is made again.
    MakeFolder,
    /// A lock file is made and locked.
    TakeLock,
    /// The socket is bound again, under the lock that is held.
    Bind,
    /// Nothing is missing: the times of the files are renewed.
    Touch,
    /// The endpoint is another listener's: nothing of it is touched.
    Leave,
}

/// What a check does next, by whether the folder is there, what it finds of the lock and whether the socket at its path
/// is the listener's own. The lock comes before the socket: only its holder may replace what is at the socket's path.
fn next_step(folder: bool, lock: LockFound, socket: bool) -> Step {
    match lock {
        LockFound::Others => Step::Leave,
        _ if !folder => Step::MakeFolder,
        LockFound::Gone => Step::TakeLock,
        LockFound::Held if !socket => Step::Bind,
        LockFound::Held => Step::Touch,
    }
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

/// Which file a path or an open handle is: its device and inode. The number of an inode is not given out again while the
/// file is open or a socket is bound to it, so what is held here cannot be mistaken for a later file.
#[cfg(unix)]
fn identity(found: &fs::Metadata) -> (u64, u64) {
    (found.dev(), found.ino())
}

/// What is at `path` itself: `None` for nothing. A link is refused, so that no check ever follows one.
#[cfg(unix)]
fn found_at(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is not used: it is a link", path.display()),
        )),
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// A bound socket with its file. Dropping it removes the file only while it is still this socket's own: after the file
/// was lost and bound again, by this service or another, the path names another socket, which stays.
#[cfg(unix)]
#[derive(Debug)]
pub(crate) struct Socket {
    pub(crate) listener: interprocess::local_socket::Listener,
    path: PathBuf,
    id: (u64, u64),
}

#[cfg(unix)]
impl Drop for Socket {
    fn drop(&mut self) {
        // The listener is still bound here, so no later file can have its inode.
        if fs::symlink_metadata(&self.path).is_ok_and(|found| identity(&found) == self.id) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Listens for the endpoint under `base`. The returned file holds the lock and must live as long as the listener, and be
/// dropped after it.
#[cfg(unix)]
pub(crate) fn bind_at(base: &Path, uid: u32, endpoint: &str) -> Result<(Socket, File), IpcError> {
    let folder = private_dir(base, uid)?;
    let path = socket_path(base, uid, endpoint)?;
    let lock = take_lock(&folder.join(lock_file_name(endpoint)))?;
    Ok((listen_on(path)?, lock))
}

/// Binds the socket at `path`. Only the holder of the endpoint's lock calls this, so a socket file that is in the way was
/// left by a listener that is gone.
#[cfg(unix)]
fn listen_on(path: PathBuf) -> Result<Socket, IpcError> {
    let options = ListenerOptions::new()
        .name(path.as_path().to_fs_name::<GenericFilePath>()?)
        .try_overwrite(true)
        // [`Socket`] removes its file itself: the crate's own removal would take whatever is at the path by then.
        .reclaim_name(false);
    // Linux takes the mode before the socket file exists. interprocess refuses the option on macOS, where the mode is
    // only set below and the 0700 folder covers the moment in between.
    #[cfg(target_os = "linux")]
    let options = {
        use interprocess::os::unix::local_socket::ListenerOptionsExt as _;
        options.mode(0o600)
    };
    let listener = options.create_sync()?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let id = identity(&fs::symlink_metadata(&path)?);
    Ok(Socket { listener, path, id })
}

/// Keeps the files of a listener's endpoint while it runs ([`Listener::keeper`]): see [`EndpointKeeper::check`].
#[cfg(unix)]
#[derive(Debug)]
pub struct EndpointKeeper {
    /// The folder the socket folder lies in.
    base: PathBuf,
    uid: u32,
    socket: PathBuf,
    /// The socket at that path that answers for this service.
    socket_id: (u64, u64),
    lock: PathBuf,
    /// The lock file that is at `lock` now, by the last lock taken.
    lock_id: (u64, u64),
    /// The handles of every lock taken, held until the end, so that no earlier one is given up.
    locks: Vec<File>,
}

#[cfg(unix)]
impl EndpointKeeper {
    /// The keeper of the files of a listener that listens on `socket` and holds `lock`, under `uid`.
    pub(crate) fn of(socket: &Socket, lock: &File, uid: u32) -> io::Result<Self> {
        // The path is <base>/sucrose-<uid>/<hash>.sock, and the lock lies beside it.
        let base = socket
            .path
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("the socket has no folder"))?;
        Ok(Self {
            base: base.to_path_buf(),
            uid,
            socket: socket.path.clone(),
            socket_id: socket.id,
            lock: socket.path.with_extension("lock"),
            lock_id: identity(&lock.metadata()?),
            locks: vec![lock.try_clone()?],
        })
    }

    /// Looks at the folder, the lock and the socket of the endpoint, repairs what is lost and renews the access and
    /// modification times of all three, so that the cleaning of the temporary folder finds nothing old.
    ///
    /// A lost folder is made again, a lost or replaced lock file is made and locked anew, and a lost or replaced socket
    /// is bound again: the caller then accepts on the listener of [`Checked::Rebound`], and the earlier one stays as it
    /// is. When another listener holds the lock by then, nothing is touched ([`Checked::AnotherService`]).
    ///
    /// # Errors
    /// When the OS refuses a step, and `PermissionDenied` for a link in place of the folder, the lock or the socket. A
    /// check that bound the socket again answers [`Checked::Rebound`] also when the times cannot be renewed.
    pub fn check(&mut self) -> Result<Checked, IpcError> {
        self.check_with(sucrose_platform::touch)
    }

    /// [`EndpointKeeper::check`] with the call that renews the times of one file.
    fn check_with(&mut self, touch: impl Fn(&Path) -> io::Result<()>) -> Result<Checked, IpcError> {
        let folder = user_folder(&self.base, self.uid);
        let mut folder_there = found_at(&folder)?.is_some();
        let mut lock = match found_at(&self.lock)? {
            Some(found) if identity(&found) == self.lock_id => LockFound::Held,
            _ => LockFound::Gone,
        };
        let mut socket_there = found_at(&self.socket)?.is_some_and(|found| identity(&found) == self.socket_id);
        let mut renewed = false;
        let mut rebound = None;
        loop {
            match next_step(folder_there, lock, socket_there) {
                Step::MakeFolder => {
                    private_dir(&self.base, self.uid)?;
                    folder_there = true;
                }
                Step::TakeLock => match take_lock(&self.lock) {
                    Ok(taken) => {
                        self.lock_id = identity(&taken.metadata()?);
                        self.locks.push(taken);
                        lock = LockFound::Held;
                        renewed = true;
                    }
                    Err(IpcError::AlreadyRunning) => lock = LockFound::Others,
                    Err(error) => return Err(error),
                },
                Step::Bind => {
                    // The folder is checked again right before something is made in it.
                    private_dir(&self.base, self.uid)?;
                    let Some(held) = self.locks.last() else {
                        return Err(IpcError::Io(io::Error::other("no lock is held")));
                    };
                    let held = held.try_clone()?;
                    let inner = listen_on(self.socket.clone())?;
                    self.socket_id = inner.id;
                    rebound = Some(Listener {
                        inner,
                        _lock: held,
                        uid: self.uid,
                    });
                    socket_there = true;
                }
                Step::Touch => break,
                Step::Leave => return Ok(Checked::AnotherService),
            }
        }
        for path in [&self.socket, &self.lock, &folder] {
            if let Err(error) = touch(path) {
                // A listener that was just bound takes its socket file with it when it is dropped, so from here it has
                // to reach the caller.
                if rebound.is_none() {
                    return Err(error.into());
                }
                tracing::warn!(%error, "the times of a file of the service endpoint cannot be renewed");
            }
        }
        Ok(match rebound {
            Some(listener) => Checked::Rebound(listener),
            None if renewed => Checked::LockRenewed,
            None => Checked::Fresh,
        })
    }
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
    fn a_missing_lock_is_renewed_before_the_socket() {
        for socket in [false, true] {
            assert_eq!(next_step(true, LockFound::Gone, socket), Step::TakeLock);
            assert_eq!(next_step(false, LockFound::Gone, socket), Step::MakeFolder);
        }
        assert_eq!(next_step(true, LockFound::Held, false), Step::Bind);
    }

    #[test]
    fn nothing_missing_only_renews_the_times() {
        assert_eq!(next_step(true, LockFound::Held, true), Step::Touch);
    }

    #[test]
    fn a_foreign_lock_leaves_everything_alone() {
        for folder in [false, true] {
            for socket in [false, true] {
                assert_eq!(next_step(folder, LockFound::Others, socket), Step::Leave);
            }
        }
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
            process::Command,
            sync::{
                Barrier, Mutex, PoisonError,
                atomic::{AtomicU32, Ordering},
                mpsc,
            },
            thread,
            time::{Duration, SystemTime},
        };

        use super::*;
        use crate::Connection;

        const ENDPOINT: &str = "Sucrose.Service.test";

        /// Held by a test that starts a program and by one that expects a lock to be free again: between its fork and its
        /// exec a child holds every descriptor of this process, the lock files of the other tests among them.
        static STARTING_A_PROGRAM: Mutex<()> = Mutex::new(());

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
        fn talk(socket: Socket, base: &Path) {
            let server = thread::spawn(move || {
                let mut connection = Connection {
                    stream: accept_peer(&socket.listener, uid()).expect("accept"),
                };
                let asked: String = connection.recv().expect("the question");
                connection.send(&format!("{asked} pong")).expect("the answer");
                socket
            });

            let mut client = Connection {
                stream: connect_at(base, uid(), ENDPOINT).expect("connect"),
            };
            client.send(&"ping".to_owned()).expect("send");
            let answer: String = client.recv().expect("the answer");

            assert_eq!(answer, "ping pong");
            drop(server.join().expect("the server thread"));
        }

        /// The listener of `ENDPOINT` under `base`, and its keeper.
        fn kept(base: &Path) -> (Listener, EndpointKeeper) {
            let (inner, lock) = bind_at(base, uid(), ENDPOINT).expect("bind");
            let listener = Listener {
                inner,
                _lock: lock,
                uid: uid(),
            };
            let keeper = listener.keeper().expect("a keeper");
            (listener, keeper)
        }

        /// The folder, the lock and the socket of `ENDPOINT` under `base`.
        fn files(base: &Path) -> [PathBuf; 3] {
            let folder = user_folder(base, uid());
            let lock = folder.join(lock_file_name(ENDPOINT));
            let socket = folder.join(socket_file_name(ENDPOINT));
            [folder, lock, socket]
        }

        /// The access and modification time of `path`, in seconds before now.
        fn ages(path: &Path) -> [i64; 2] {
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .expect("a clock after 1970")
                .as_secs();
            let now = i64::try_from(now).expect("a time");
            let found = fs::symlink_metadata(path).expect("metadata");
            [now - found.atime(), now - found.mtime()]
        }

        /// The listener of [`Checked::Rebound`].
        fn rebound(checked: Result<Checked, IpcError>) -> Listener {
            match checked {
                Ok(Checked::Rebound(listener)) => listener,
                other => panic!("{other:?}"),
            }
        }

        #[test]
        #[allow(clippy::print_stderr, reason = "a failing run on a runner explains itself")]
        fn the_times_of_the_socket_the_lock_and_the_folder_are_renewed() {
            let base = Scratch::new();
            let (_listener, mut keeper) = kept(&base.0);
            let [folder, lock, socket] = files(&base.0);
            // The folder last: it is the one the others lie in. `touch -h -t` works on a socket and on a folder.
            {
                let _one = STARTING_A_PROGRAM.lock().unwrap_or_else(PoisonError::into_inner);
                for path in [&socket, &lock, &folder] {
                    let status = Command::new("/usr/bin/touch")
                        .args(["-h", "-t", "202601010000"])
                        .arg(path)
                        .status()
                        .expect("touch runs");
                    assert!(status.success(), "{status}");
                }
            }
            for path in [&socket, &lock, &folder] {
                let [read, changed] = ages(path);
                assert!(read > 86_400 && changed > 86_400, "old before: {read} {changed}");
            }

            let checked = keeper.check();

            assert!(matches!(checked, Ok(Checked::Fresh)), "{checked:?}");
            for (name, path) in [("socket", &socket), ("lock", &lock), ("folder", &folder)] {
                let [read, changed] = ages(path);
                eprintln!("the {name} after the check: read {read} s ago, changed {changed} s ago");
                assert!((-60..60).contains(&read) && (-60..60).contains(&changed), "{name}");
            }
        }

        #[test]
        fn a_removed_socket_is_bound_again_and_answers() {
            let base = Scratch::new();
            let (listener, mut keeper) = kept(&base.0);
            let [folder, _, socket] = files(&base.0);
            fs::remove_file(&socket).expect("the socket goes");

            let again = rebound(keeper.check());

            assert_eq!(mode_of(&socket), 0o600);
            // The end of the earlier listener leaves the new socket where it is.
            drop(listener);
            assert!(socket.exists(), "the new socket stays");
            assert!(
                matches!(bind_at(&base.0, uid(), ENDPOINT), Err(IpcError::AlreadyRunning)),
                "the lock is still held"
            );
            talk(again.inner, &base.0);
            assert!(!socket.exists(), "a listener removes its own socket");

            // The whole folder goes, as a person emptying the temporary folder would remove it.
            fs::remove_dir_all(&folder).expect("the folder goes");
            let again = rebound(keeper.check());
            assert_eq!(mode_of(&folder), 0o700);
            talk(again.inner, &base.0);
        }

        #[test]
        fn a_rebound_socket_stays_when_its_times_cannot_be_renewed() {
            let refuse = |_: &Path| Err(io::Error::from(io::ErrorKind::PermissionDenied));
            let base = Scratch::new();
            let (listener, mut keeper) = kept(&base.0);
            let [_, _, socket] = files(&base.0);
            fs::remove_file(&socket).expect("the socket goes");

            let again = rebound(keeper.check_with(refuse));

            drop(listener);
            assert!(socket.exists(), "the new socket stays");
            talk(again.inner, &base.0);

            // With nothing bound anew the refusal is the answer.
            let other = Scratch::new();
            let (_listener, mut keeper) = kept(&other.0);
            let checked = keeper.check_with(refuse);
            assert!(matches!(checked, Err(IpcError::Io(_))), "{checked:?}");
        }

        #[test]
        fn a_removed_lock_is_taken_again_and_a_second_service_is_refused() {
            let base = Scratch::new();
            let (listener, mut keeper) = kept(&base.0);
            let [_, lock, socket] = files(&base.0);
            fs::remove_file(&lock).expect("the lock goes");

            let checked = keeper.check();

            assert!(matches!(checked, Ok(Checked::LockRenewed)), "{checked:?}");
            let second = bind_at(&base.0, uid(), ENDPOINT);
            assert!(matches!(second, Err(IpcError::AlreadyRunning)), "{second:?}");
            assert!(matches!(keeper.check(), Ok(Checked::Fresh)));

            // Another service takes the endpoint before the next check: it is left alone, and only it answers.
            fs::remove_file(&lock).expect("the lock goes");
            let (other, _other_lock) = bind_at(&base.0, uid(), ENDPOINT).expect("the other service");
            let theirs = identity(&fs::symlink_metadata(&socket).expect("their socket"));
            let checked = keeper.check();
            assert!(matches!(checked, Ok(Checked::AnotherService)), "{checked:?}");
            drop(listener);
            assert_eq!(
                identity(&fs::symlink_metadata(&socket).expect("their socket stays")),
                theirs
            );
            talk(other, &base.0);
        }

        #[test]
        fn a_link_in_place_of_the_socket_is_refused() {
            let base = Scratch::new();
            let (_listener, mut keeper) = kept(&base.0);
            let [_, _, socket] = files(&base.0);
            let target = base.0.join("target");
            fs::write(&target, b"").expect("a file");
            fs::remove_file(&socket).expect("the socket goes");
            symlink(&target, &socket).expect("a link");

            let checked = keeper.check();

            assert!(
                matches!(&checked, Err(IpcError::Io(error)) if error.kind() == io::ErrorKind::PermissionDenied),
                "{checked:?}"
            );
            assert!(
                fs::symlink_metadata(&socket).is_ok_and(|found| found.file_type().is_symlink()),
                "nothing is replaced"
            );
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
            let _one = STARTING_A_PROGRAM.lock().unwrap_or_else(PoisonError::into_inner);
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
                let accepted = accept_peer(&listener.listener, uid()).expect("the client is accepted");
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
                let _ = returned.send(accept_peer(&listener.listener, uid().wrapping_add(1)).map(drop));
            });

            for _ in 0..2 {
                let mut stranger = UnixStream::connect(&path).expect("connect");
                // macOS refuses every socket option with EINVAL once the listener has hung up; the read below then ends at once.
                if let Err(error) = stranger.set_read_timeout(Some(Duration::from_secs(10))) {
                    assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "a read timeout: {error}");
                }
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

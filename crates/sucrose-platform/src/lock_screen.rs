//! The elevated side of the lock screen (DESK-10, D-17, D-18, D-069): what `lock-apply`, `lock-remove` and `lock-refresh` do to
//! the machine, as plain rules over [`LockMachine`].
//!
//! The helper (`sucrose-elevate.exe`) holds rights the service does not, so every step here is decided by pure code that runs
//! and is tested on every OS over an in-memory machine; the Windows side (`os_windows/lock_screen.rs`) only implements the
//! trait. The inputs of the elevated process are the closed verb, its own folder and the bytes of one named pipe: the medium
//! never travels as a path (D-069).
//!
//! The order of an Apply is the safety argument: nothing is written before the folders are known to be trusted; the DLL is checked
//! after it landed in the admin-only folder (native machine, signer equal to the helper's); the medium is checked while it arrives
//! (cap, magic, SHA-256); and the provider is registered last and read back, so no key ever points at a missing or unchecked DLL.

use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use sucrose_core::lock_screen::{
    CACHE_FOLDER, CONFIG_FILE, CONFIG_VERSION, CrashGuard, DLL_FILE, FramingError, GUARD_FILE, INSTALL_FOLDERS,
    LOG_FILE, LOGS_FOLDER, LockConfig, LockStatus, MAX_MEDIUM_BYTES, MEDIA_EXTENSIONS, MEDIA_FOLDER, MEDIUM_STEM,
    MediumHeader, PROVIDER_CLSID, PROVIDER_NAME, STATUS_FILE, magic_matches,
};

use crate::{
    PlatformError,
    userinit::{EXIT_DONE, EXIT_NOT_ELEVATED, EXIT_NOT_KEPT, EXIT_REFUSED, EXIT_REGISTRY, iso_utc},
};

/// The medium transfer failed or was refused (a broken pipe, a size over the cap, a wrong magic, a digest that differs).
pub const EXIT_MEDIUM: u8 = 6;
/// A file or folder step failed (the copy, the rename, a write, a delete).
pub const EXIT_FILES: u8 = 7;

/// The name the DLL has while it is checked, in the same folder as its final place.
pub const NEW_DLL_FILE: &str = "sucrose_lockscreen.new";
/// The name the medium has while it is checked, in [`MEDIA_FOLDER`].
pub const NEW_MEDIUM_FILE: &str = "Medium.new";
/// The beginning of the pipe name; the session id follows (one pipe per Apply, one session per user).
pub const PIPE_PREFIX: &str = r"\\.\pipe\Sucrose.LockScreen.";
/// How long the helper waits for bytes before it gives up (30 s).
pub const PIPE_IDLE_MS: u32 = 30_000;
/// The value of `ThreadingModel` the provider is registered with.
pub const THREADING_MODEL: &str = "Apartment";

/// The pipe name of the Apply of the session `session`.
#[must_use]
pub fn pipe_name(session: u32) -> String {
    format!("{PIPE_PREFIX}{session}")
}

/// The folder of the whole install under `%ProgramFiles%`: the one place the DLL, the protected copy, the config, the status
/// and the logs live (D-069).
#[must_use]
pub fn install_folder(program_files: &Path) -> PathBuf {
    INSTALL_FOLDERS
        .iter()
        .fold(program_files.to_path_buf(), |path, part| path.join(part))
}

/// The one final path of the provider DLL, and the only path `InprocServer32` ever names: `lock-refresh` replaces the file there
/// and `lock-remove` deletes it.
#[must_use]
pub fn installed_dll(program_files: &Path) -> PathBuf {
    install_folder(program_files).join(DLL_FILE)
}

/// The class key of the provider (HKLM, 64-bit view).
#[must_use]
pub fn class_key() -> String {
    format!(r"SOFTWARE\Classes\CLSID\{PROVIDER_CLSID}")
}

/// The `InprocServer32` key of the provider.
#[must_use]
pub fn inproc_key() -> String {
    format!(r"{}\InprocServer32", class_key())
}

/// The key LogonUI lists the provider under.
#[must_use]
pub fn provider_list_key() -> String {
    format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{PROVIDER_CLSID}")
}

/// The display name written to the two keys.
#[must_use]
pub const fn provider_name() -> &'static str {
    PROVIDER_NAME
}

/// The PE machine field of a file from its first bytes (the DOS header's `e_lfanew`, the `PE\0\0` signature, the machine
/// word); `None` for anything that is not a PE header in `head`.
#[must_use]
pub fn pe_machine_of(head: &[u8]) -> Option<u16> {
    if head.get(..2)? != b"MZ" {
        return None;
    }
    let offset = u32::from_le_bytes(head.get(0x3C..0x40)?.try_into().ok()?) as usize;
    if head.get(offset..offset + 4)? != b"PE\0\0" {
        return None;
    }
    Some(u16::from_le_bytes(head.get(offset + 4..offset + 6)?.try_into().ok()?))
}

/// An OS call of the machine side failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{context} failed with OS error {code}")]
pub struct LockError {
    /// What was being done.
    pub context: &'static str,
    /// The OS error code (0 where none is known).
    pub code: i32,
}

/// What the machine says about a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderState {
    /// There is no such folder.
    Missing,
    /// It is no reparse point, is owned by SYSTEM, Administrators or TrustedInstaller, and no one else may change it.
    Trusted,
    /// Anything else: a reparse point, a foreign owner or a write right for others.
    Untrusted,
}

/// The two provider registrations as read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderEntry {
    /// The default value of `InprocServer32`.
    pub dll: Option<String>,
    /// Its `ThreadingModel`.
    pub threading_model: Option<String>,
    /// Whether the provider key LogonUI lists exists.
    pub listed: bool,
}

/// Why a medium did not arrive or was refused.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum MediumError {
    /// The pipe or the file failed.
    #[error("the pipe or the file failed: {0}")]
    Io(LockError),
    /// The header is not one the contract accepts.
    #[error("the header is refused: {0}")]
    Header(FramingError),
    /// The medium is larger than the cap.
    #[error("the medium is larger than the cap")]
    TooLarge,
    /// The pipe ended before the size the header named.
    #[error("the medium has {got} bytes, the header said {declared}")]
    SizeMismatch {
        /// What the header said.
        declared: u64,
        /// What arrived.
        got: u64,
    },
    /// The first bytes do not fit the extension.
    #[error("the first bytes do not fit the extension")]
    BadMagic,
    /// The SHA-256 of the bytes is not the header's.
    #[error("the digest of the bytes differs from the header's")]
    DigestMismatch,
    /// No bytes came for [`PIPE_IDLE_MS`].
    #[error("no bytes came for 30 s")]
    TimedOut,
}

/// A medium as the machine received it into a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// The header the pipe started with.
    pub header: MediumHeader,
    /// How many medium bytes were written.
    pub bytes: u64,
    /// The SHA-256 of the written bytes, lower-case hex.
    pub sha256: String,
    /// The first bytes of the medium (up to 64), for the magic check.
    pub head: Vec<u8>,
}

/// Checks what arrived against what the header promised: the size, the cap, the magic and the digest.
///
/// # Errors
/// The first [`MediumError`] that applies.
pub fn verify_received(received: &Received) -> Result<(), MediumError> {
    let header = &received.header;
    if received.bytes > MAX_MEDIUM_BYTES || header.size > MAX_MEDIUM_BYTES {
        return Err(MediumError::TooLarge);
    }
    if received.bytes != header.size {
        return Err(MediumError::SizeMismatch {
            declared: header.size,
            got: received.bytes,
        });
    }
    if !magic_matches(&header.extension, &received.head) {
        return Err(MediumError::BadMagic);
    }
    if received.sha256 != header.sha256 {
        return Err(MediumError::DigestMismatch);
    }
    Ok(())
}

/// Everything the three verbs ask of the machine. The Windows side implements it on the real folders and registry; the tests
/// implement it in memory.
pub trait LockMachine {
    /// The 64-bit `%ProgramFiles%` folder; `None` when the system does not say.
    fn program_files(&self) -> Option<PathBuf>;
    /// True when this process runs under WOW64 (a 32-bit program on 64-bit Windows).
    fn is_wow64(&self) -> bool;
    /// The PE machine of the OS (what a DLL LogonUI loads must be).
    fn native_machine(&self) -> u16;
    /// Now, in seconds since the Unix epoch.
    fn now_secs(&self) -> u64;
    /// What is at `path` as a folder.
    fn folder_state(&mut self, path: &Path) -> FolderState;
    /// Makes the folder `path` (its parent exists); it inherits the ACL of the parent.
    ///
    /// # Errors
    /// [`LockError`] when the folder cannot be made.
    fn create_folder(&mut self, path: &Path) -> Result<(), LockError>;
    /// Copies the file `from` to `to`, replacing `to`.
    ///
    /// # Errors
    /// [`LockError`] when the copy fails.
    fn copy(&mut self, from: &Path, to: &Path) -> Result<(), LockError>;
    /// Replaces the content of `path` with `bytes` in one step (a temporary file and a rename).
    ///
    /// # Errors
    /// [`LockError`] when the write fails.
    fn write_atomic(&mut self, path: &Path, bytes: &[u8]) -> Result<(), LockError>;
    /// Creates `path` as an empty file unless it exists.
    ///
    /// # Errors
    /// [`LockError`] when the file cannot be made.
    fn create_empty_if_missing(&mut self, path: &Path) -> Result<(), LockError>;
    /// Moves `from` over `to`.
    ///
    /// # Errors
    /// [`LockError`] when the move fails.
    fn rename_over(&mut self, from: &Path, to: &Path) -> Result<(), LockError>;
    /// Deletes the file `path`; a file that is not there is success.
    ///
    /// # Errors
    /// [`LockError`] when the file exists and cannot be deleted.
    fn remove_file(&mut self, path: &Path) -> Result<(), LockError>;
    /// Deletes the folder `path` with everything in it without following a link; returns the files that could not be deleted
    /// because something holds them open.
    ///
    /// # Errors
    /// [`LockError`] for a failure that is not "in use".
    fn remove_tree(&mut self, path: &Path) -> Result<Vec<PathBuf>, LockError>;
    /// Deletes the folder `path` when it is empty; a folder that is missing or not empty is success.
    ///
    /// # Errors
    /// [`LockError`] for any other failure.
    fn remove_dir_if_empty(&mut self, path: &Path) -> Result<(), LockError>;
    /// Asks Windows to delete `path` at the next restart.
    ///
    /// # Errors
    /// [`LockError`] when the request cannot be recorded.
    fn delete_at_restart(&mut self, path: &Path) -> Result<(), LockError>;
    /// The signer Windows trusts for `path`; `None` for a file with no signature or one Windows does not trust.
    ///
    /// # Errors
    /// [`LockError`] when the answer cannot be had at all (the check fails closed).
    fn signer_of(&mut self, path: &Path) -> Result<Option<Signer>, LockError>;
    /// The PE machine of the file at `path`; `None` when it is not a PE file.
    fn pe_machine(&mut self, path: &Path) -> Option<u16>;
    /// Registers the provider for `dll`: the two keys, `InprocServer32` and `ThreadingModel`.
    ///
    /// # Errors
    /// [`LockError`] when a key cannot be written.
    fn set_provider(&mut self, dll: &Path) -> Result<(), LockError>;
    /// Reads the two keys back; `None` when neither exists.
    ///
    /// # Errors
    /// [`LockError`] when they cannot be read.
    fn read_provider(&mut self) -> Result<Option<ProviderEntry>, LockError>;
    /// Deletes exactly the two keys of the provider's CLSID (the list key first); keys that are not there are success.
    ///
    /// # Errors
    /// [`LockError`] when a key cannot be deleted.
    fn remove_provider(&mut self) -> Result<(), LockError>;
    /// Receives the medium from the pipe into the file `dest` (written while it arrives), with the header it started with.
    ///
    /// # Errors
    /// [`MediumError`] for a pipe, framing or file failure.
    fn receive_medium(&mut self, dest: &Path) -> Result<Received, MediumError>;
}

/// Who signed a file: the leaf certificate's common name and a fingerprint of its public key. The name alone is a display
/// text that other certificates can carry too; the key identifies the publisher, so parity needs both to be equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    /// The leaf certificate's common name.
    pub name: String,
    /// The SHA-256 of the leaf certificate's public key (algorithm and key bits), as lower-case hex.
    pub key: String,
}

/// The folders of the install, parent first.
fn folders(program_files: &Path) -> [PathBuf; 5] {
    let folder = install_folder(program_files);
    [
        program_files.join(INSTALL_FOLDERS[0]),
        folder.clone(),
        folder.join(MEDIA_FOLDER),
        folder.join(CACHE_FOLDER),
        folder.join(LOGS_FOLDER),
    ]
}

/// Copies the DLL beside the helper into the install folder and keeps it only when it fits: the OS's native machine and the
/// helper's own signature state (both trusted with the same publisher, or both untrusted). The copy is checked where it landed, in
/// the admin-only folder, so the bytes checked are the bytes that stay. A refused copy is deleted and the final path is untouched.
fn install_dll(machine: &mut impl LockMachine, helper: &Path, program_files: &Path) -> Result<(), u8> {
    let source = helper.with_file_name(DLL_FILE);
    let new = install_folder(program_files).join(NEW_DLL_FILE);
    let discard = |machine: &mut dyn LockMachine, code: u8| {
        let _ = machine.remove_file(&new);
        Err(code)
    };
    if machine.copy(&source, &new).is_err() {
        return discard(machine, EXIT_FILES);
    }
    if machine.pe_machine(&new) != Some(machine.native_machine()) {
        return discard(machine, EXIT_REFUSED);
    }
    let (Ok(ours), Ok(theirs)) = (machine.signer_of(helper), machine.signer_of(&new)) else {
        return discard(machine, EXIT_REFUSED);
    };
    // Both unsigned (a development build) match; two signed files need the same name and the same key (D-069).
    if ours != theirs {
        return discard(machine, EXIT_REFUSED);
    }
    if machine.rename_over(&new, &installed_dll(program_files)).is_err() {
        return discard(machine, EXIT_FILES);
    }
    Ok(())
}

fn discarded_medium(machine: &mut impl LockMachine, new: &Path) -> u8 {
    let _ = machine.remove_file(new);
    EXIT_MEDIUM
}

/// The work of `lock-apply`: folders, the checked DLL, the medium from the pipe, the config, and the registration last.
/// `helper` is the helper's own path (the DLL is the one beside it). A process that is not elevated touches nothing.
pub fn apply_with(elevated: bool, helper: &Path, machine: &mut impl LockMachine) -> u8 {
    if !elevated {
        return EXIT_NOT_ELEVATED;
    }
    // An x86 package on 64-bit Windows cannot serve LogonUI: refused before anything is read or written.
    if machine.is_wow64() {
        return EXIT_REFUSED;
    }
    let Some(program_files) = machine.program_files() else {
        return EXIT_REFUSED;
    };
    let all = folders(&program_files);
    // An existing folder that others could change refuses the Apply before anything is written.
    if all
        .iter()
        .any(|folder| machine.folder_state(folder) == FolderState::Untrusted)
    {
        return EXIT_REFUSED;
    }
    for folder in &all {
        if machine.folder_state(folder) == FolderState::Missing && machine.create_folder(folder).is_err() {
            return EXIT_FILES;
        }
        if machine.folder_state(folder) != FolderState::Trusted {
            return EXIT_REFUSED;
        }
    }
    if let Err(code) = install_dll(machine, helper, &program_files) {
        return code;
    }
    let folder = install_folder(&program_files);
    let media = folder.join(MEDIA_FOLDER);
    let new_medium = media.join(NEW_MEDIUM_FILE);
    let received = match machine.receive_medium(&new_medium) {
        Ok(received) => received,
        Err(_) => return discarded_medium(machine, &new_medium),
    };
    if verify_received(&received).is_err() {
        return discarded_medium(machine, &new_medium);
    }
    let extension = received.header.extension.trim_start_matches('.').to_ascii_lowercase();
    let medium_name = format!("{MEDIUM_STEM}.{extension}");
    if machine.rename_over(&new_medium, &media.join(&medium_name)).is_err() {
        let _ = machine.remove_file(&new_medium);
        return EXIT_FILES;
    }
    // A medium of another extension from an earlier Apply must not stay behind.
    for other in MEDIA_EXTENSIONS.iter().filter(|other| **other != extension) {
        let _ = machine.remove_file(&media.join(format!("{MEDIUM_STEM}.{other}")));
    }
    let header = &received.header;
    let config = LockConfig {
        version: CONFIG_VERSION,
        enabled: true,
        kind: header.kind,
        medium: Some(medium_name),
        fit: header.fit,
        muted: header.muted,
        theme: header.theme.clone(),
        extension,
        size: received.bytes,
        sha256: received.sha256.clone(),
        sync: header.sync,
        written: iso_utc(machine.now_secs()),
    };
    let (Ok(config_text), Ok(guard_text)) = (
        serde_json::to_string_pretty(&config),
        serde_json::to_string_pretty(&CrashGuard { strikes: 0 }),
    ) else {
        return EXIT_FILES;
    };
    if machine
        .write_atomic(&folder.join(CONFIG_FILE), config_text.as_bytes())
        .is_err()
        || machine
            .write_atomic(&folder.join(GUARD_FILE), guard_text.as_bytes())
            .is_err()
        || machine.create_empty_if_missing(&folder.join(STATUS_FILE)).is_err()
        || machine
            .create_empty_if_missing(&folder.join(LOGS_FOLDER).join(LOG_FILE))
            .is_err()
    {
        return EXIT_FILES;
    }
    register(machine, &installed_dll(&program_files))
}

/// Registers the provider and reads it back; a registration that does not read back as written is removed again.
fn register(machine: &mut impl LockMachine, dll: &Path) -> u8 {
    if machine.set_provider(dll).is_err() {
        let _ = machine.remove_provider();
        return EXIT_REGISTRY;
    }
    let wanted = ProviderEntry {
        dll: Some(dll.to_string_lossy().into_owned()),
        threading_model: Some(THREADING_MODEL.to_owned()),
        listed: true,
    };
    match machine.read_provider() {
        Ok(Some(read)) if read == wanted => EXIT_DONE,
        _ => {
            let _ = machine.remove_provider();
            EXIT_NOT_KEPT
        }
    }
}

/// The work of `lock-remove`: the two provider keys first (so no key outlives its DLL), then the whole install folder, then
/// `%ProgramFiles%\Sucrose` when it is empty. Nothing there is success; no other CLSID is touched. A file that is in use is
/// deleted at the next restart.
pub fn remove_with(elevated: bool, machine: &mut impl LockMachine) -> u8 {
    if !elevated {
        return EXIT_NOT_ELEVATED;
    }
    if machine.remove_provider().is_err() {
        // The keys stay, so the files stay: no key may point at a deleted DLL.
        return EXIT_REGISTRY;
    }
    let Some(program_files) = machine.program_files() else {
        return EXIT_REFUSED;
    };
    let folder = install_folder(&program_files);
    let parent = program_files.join(INSTALL_FOLDERS[0]);
    match machine.folder_state(&folder) {
        FolderState::Missing => {}
        // A folder others can change is never walked with elevated rights; the keys are gone, so nothing is loaded.
        FolderState::Untrusted => return EXIT_REFUSED,
        FolderState::Trusted => {
            let in_use = match machine.remove_tree(&folder) {
                Ok(in_use) => in_use,
                Err(_) => return EXIT_FILES,
            };
            if !in_use.is_empty() {
                let mut failed = false;
                for path in in_use {
                    failed |= machine.delete_at_restart(&path).is_err();
                }
                for leftover in [MEDIA_FOLDER, CACHE_FOLDER, LOGS_FOLDER] {
                    let _ = machine.delete_at_restart(&folder.join(leftover));
                }
                let _ = machine.delete_at_restart(&folder);
                let _ = machine.delete_at_restart(&parent);
                return if failed { EXIT_FILES } else { EXIT_DONE };
            }
        }
    }
    if machine.remove_dir_if_empty(&parent).is_err() {
        return EXIT_FILES;
    }
    EXIT_DONE
}

/// The work of `lock-refresh`: replaces only the DLL (the same machine and signature checks as an Apply), and only while the
/// provider is registered for the installed DLL. Nothing else is written.
pub fn refresh_with(elevated: bool, helper: &Path, machine: &mut impl LockMachine) -> u8 {
    if !elevated {
        return EXIT_NOT_ELEVATED;
    }
    if machine.is_wow64() {
        return EXIT_REFUSED;
    }
    let Some(program_files) = machine.program_files() else {
        return EXIT_REFUSED;
    };
    let dll = installed_dll(&program_files);
    let registered = matches!(
        machine.read_provider(),
        Ok(Some(entry)) if entry.listed
            && entry.dll.as_deref().is_some_and(|path| path.eq_ignore_ascii_case(&dll.to_string_lossy()))
    );
    if !registered || machine.folder_state(&install_folder(&program_files)) != FolderState::Trusted {
        return EXIT_REFUSED;
    }
    match install_dll(machine, helper, &program_files) {
        Ok(()) => EXIT_DONE,
        Err(code) => code,
    }
}

/// Where the medium of one Apply is served from and who may receive it.
#[derive(Debug, Clone)]
pub struct MediumServer {
    /// The full pipe name (see [`pipe_name`]).
    pub pipe: String,
    /// The medium file; its length must be the header's size.
    pub source: PathBuf,
    /// The header sent first (it carries the digest and the settings).
    pub header: MediumHeader,
    /// The helper executable the connected client's image must be.
    pub expected_client: PathBuf,
}

impl MediumServer {
    /// The server of the Apply of this user's session for the helper `helper`.
    #[must_use]
    pub fn for_this_session(source: PathBuf, header: MediumHeader, helper: &Path) -> Self {
        Self {
            pipe: pipe_name(current_session()),
            source,
            header,
            expected_client: helper.to_path_buf(),
        }
    }
}

/// How one [`serve_medium`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServeOutcome {
    /// The header, the medium and nothing else were written to the helper.
    Sent {
        /// The medium bytes written.
        bytes: u64,
    },
    /// The caller stopped the wait (the helper ended without connecting).
    Cancelled,
    /// A client connected whose image is not the expected helper; nothing was sent.
    ClientRefused,
}

/// The id of the session this process runs in (0 where there is none).
#[must_use]
pub fn current_session() -> u32 {
    crate::imp::current_session_id()
}

/// Serves the medium of one Apply to the helper over a one-shot named pipe: first instance only, remote clients rejected, a DACL
/// for the user, Administrators and SYSTEM. It checks that the connected client's image is `server.expected_client`, calls
/// `on_connected` once that holds, and stops waiting when `cancel` is set.
///
/// # Errors
/// [`PlatformError`] when the header or the source is wrong, the pipe cannot be made (a squatter owns the name) or a write fails.
pub fn serve_medium(
    server: &MediumServer,
    cancel: &AtomicBool,
    on_connected: &mut dyn FnMut(),
) -> Result<ServeOutcome, PlatformError> {
    crate::imp::serve_medium(server, cancel, on_connected)
}

/// Receives the medium of the session `session` into `dest`, as the elevated helper does.
///
/// # Errors
/// [`MediumError`] for a pipe, framing or file failure.
pub fn receive_medium(dest: &Path, session: u32) -> Result<Received, MediumError> {
    crate::imp::receive_medium(dest, session)
}

/// True when the provider keys exist and name a DLL; read only, never fakes (false where there is no such provider).
#[must_use]
pub fn provider_registered() -> bool {
    crate::imp::provider_registered()
}

/// The longest `Config.json` or `Status.json` the reader takes: the files are a few hundred bytes, so anything larger is not ours.
const MAX_STATE_FILE_BYTES: u64 = 64 * 1024;

/// What the install folder says, as the service reads it without elevation (05-115): the provider keys, `Config.json`,
/// `Status.json` and the SHA-256 of the installed DLL. Users may read `%ProgramFiles%\Sucrose\LockScreen`; nothing is written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstalledState {
    /// The provider keys exist and name a DLL.
    pub registered: bool,
    /// `Config.json`, when it exists and parses (a missing or unreadable file means the feature is off).
    pub config: Option<LockConfig>,
    /// `Status.json`, when the DLL wrote one (a zero-byte new file reads as none).
    pub status: Option<LockStatus>,
    /// The SHA-256 of the installed DLL in lower-case hex, when it exists.
    pub dll_sha256: Option<String>,
}

/// The lower-case hex SHA-256 of `bytes`.
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A file of at most [`MAX_STATE_FILE_BYTES`], regular and not a link; `None` for anything else.
fn read_small(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_STATE_FILE_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

/// Reads the state of the install folder below `program_files`; `registered` is what the keys said. Read only, never fails: a
/// piece that is missing or does not parse is `None`.
#[must_use]
pub fn read_installed_at(program_files: &Path, registered: bool) -> InstalledState {
    let folder = install_folder(program_files);
    let config = read_small(&folder.join(CONFIG_FILE))
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| LockConfig::parse(text.trim_start_matches('\u{FEFF}')).ok());
    let status =
        read_small(&folder.join(STATUS_FILE)).and_then(|bytes| serde_json::from_slice::<LockStatus>(&bytes).ok());
    // The DLL is read whole: it is a few megabytes at most, and a link or a folder under that name is no DLL.
    let dll_sha256 = installed_dll(program_files)
        .symlink_metadata()
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= 64 * 1024 * 1024)
        .and_then(|_| std::fs::read(installed_dll(program_files)).ok())
        .map(|bytes| sha256_hex(&bytes));
    InstalledState {
        registered,
        config,
        status,
        dll_sha256,
    }
}

/// The installed state of this machine, read without elevation (05-115). Where there is no `%ProgramFiles%` (macOS, Linux) it is
/// the default: nothing registered, no files.
#[must_use]
pub fn read_installed() -> InstalledState {
    let registered = provider_registered();
    crate::imp::program_files_dir().map_or_else(
        || InstalledState {
            registered,
            ..InstalledState::default()
        },
        |program_files| read_installed_at(&program_files, registered),
    )
}

/// The build number and the update build revision (`UBR`) of this Windows, read only; (0, 0) where there is none. The status the
/// DLL writes names the same two numbers, so a Windows update tries a failed build again (D-055).
#[must_use]
pub fn windows_build_and_ubr() -> (u32, u32) {
    (crate::os_build(), crate::imp::windows_ubr())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    use sucrose_core::lock_screen::{Fit, MediumKind};

    use super::*;

    const NATIVE: u16 = 0x8664;

    /// A machine in memory that records every call, in order.
    pub(crate) struct Fake {
        pub(crate) calls: Vec<String>,
        pub(crate) files: BTreeMap<PathBuf, Vec<u8>>,
        pub(crate) folders: BTreeMap<PathBuf, FolderState>,
        pub(crate) provider: Option<ProviderEntry>,
        wow64: bool,
        signers: HashMap<PathBuf, Option<Signer>>,
        machines: HashMap<PathBuf, u16>,
        received: Option<Result<Received, MediumError>>,
        in_use: BTreeSet<PathBuf>,
        drop_read_back: bool,
    }

    pub(crate) fn pf() -> PathBuf {
        PathBuf::from("ProgramFiles")
    }

    fn helper() -> PathBuf {
        PathBuf::from("App").join("sucrose-elevate.exe")
    }

    fn medium_header(extension: &str, size: u64) -> MediumHeader {
        MediumHeader {
            kind: MediumKind::for_extension(extension).expect("a media extension"),
            extension: extension.to_owned(),
            size,
            sha256: "ab".repeat(32),
            theme: "Theme One".to_owned(),
            fit: Fit::Center,
            muted: false,
            sync: true,
        }
    }

    fn gif_received() -> Received {
        Received {
            header: medium_header("gif", 12),
            bytes: 12,
            sha256: "ab".repeat(32),
            head: b"GIF89a\x01\x00\x01\x00".to_vec(),
        }
    }

    impl Fake {
        pub(crate) fn new() -> Self {
            let mut files = BTreeMap::new();
            files.insert(helper().with_file_name(DLL_FILE), b"dll".to_vec());
            let mut machines = HashMap::new();
            machines.insert(helper().with_file_name(DLL_FILE), NATIVE);
            machines.insert(install_folder(&pf()).join(NEW_DLL_FILE), NATIVE);
            Self {
                calls: Vec::new(),
                files,
                folders: BTreeMap::new(),
                provider: None,
                wow64: false,
                signers: HashMap::new(),
                machines,
                received: Some(Ok(gif_received())),
                in_use: BTreeSet::new(),
                drop_read_back: false,
            }
        }

        /// A machine with the whole install in place and the provider registered.
        pub(crate) fn installed() -> Self {
            let mut fake = Self::new();
            let folder = install_folder(&pf());
            for path in folders(&pf()) {
                fake.folders.insert(path, FolderState::Trusted);
            }
            for name in [DLL_FILE, CONFIG_FILE, GUARD_FILE, STATUS_FILE] {
                fake.files.insert(folder.join(name), name.as_bytes().to_vec());
            }
            fake.files
                .insert(folder.join(MEDIA_FOLDER).join("Medium.gif"), b"GIF89a".to_vec());
            fake.files.insert(folder.join(LOGS_FOLDER).join(LOG_FILE), Vec::new());
            fake.provider = Some(ProviderEntry {
                dll: Some(installed_dll(&pf()).to_string_lossy().into_owned()),
                threading_model: Some(THREADING_MODEL.to_owned()),
                listed: true,
            });
            fake
        }

        fn wrote(&self, what: &str) -> bool {
            self.calls.iter().any(|call| call.starts_with(what))
        }
    }

    impl LockMachine for Fake {
        fn program_files(&self) -> Option<PathBuf> {
            Some(pf())
        }
        fn is_wow64(&self) -> bool {
            self.wow64
        }
        fn native_machine(&self) -> u16 {
            NATIVE
        }
        fn now_secs(&self) -> u64 {
            1_800_000_000
        }
        fn folder_state(&mut self, path: &Path) -> FolderState {
            self.folders.get(path).copied().unwrap_or(FolderState::Missing)
        }
        fn create_folder(&mut self, path: &Path) -> Result<(), LockError> {
            self.calls.push(format!("create_folder {}", path.display()));
            self.folders.insert(path.to_path_buf(), FolderState::Trusted);
            Ok(())
        }
        fn copy(&mut self, from: &Path, to: &Path) -> Result<(), LockError> {
            self.calls.push(format!("copy {}", to.display()));
            let bytes = self.files.get(from).cloned().ok_or(LockError {
                context: "copy",
                code: 2,
            })?;
            self.files.insert(to.to_path_buf(), bytes);
            Ok(())
        }
        fn write_atomic(&mut self, path: &Path, bytes: &[u8]) -> Result<(), LockError> {
            self.calls.push(format!("write {}", path.display()));
            self.files.insert(path.to_path_buf(), bytes.to_vec());
            Ok(())
        }
        fn create_empty_if_missing(&mut self, path: &Path) -> Result<(), LockError> {
            self.calls.push(format!("create_empty {}", path.display()));
            self.files.entry(path.to_path_buf()).or_default();
            Ok(())
        }
        fn rename_over(&mut self, from: &Path, to: &Path) -> Result<(), LockError> {
            self.calls
                .push(format!("rename {} -> {}", from.display(), to.display()));
            let bytes = self.files.remove(from).ok_or(LockError {
                context: "rename",
                code: 2,
            })?;
            self.files.insert(to.to_path_buf(), bytes);
            Ok(())
        }
        fn remove_file(&mut self, path: &Path) -> Result<(), LockError> {
            self.calls.push(format!("remove_file {}", path.display()));
            self.files.remove(path);
            Ok(())
        }
        fn remove_tree(&mut self, path: &Path) -> Result<Vec<PathBuf>, LockError> {
            self.calls.push(format!("remove_tree {}", path.display()));
            let in_use: Vec<PathBuf> = self.in_use.iter().cloned().collect();
            self.files
                .retain(|file, _| !file.starts_with(path) || in_use.contains(file));
            self.folders
                .retain(|folder, _| !folder.starts_with(path) || !in_use.is_empty());
            Ok(in_use)
        }
        fn remove_dir_if_empty(&mut self, path: &Path) -> Result<(), LockError> {
            self.calls.push(format!("remove_dir_if_empty {}", path.display()));
            if !self.files.keys().any(|file| file.starts_with(path))
                && !self.folders.keys().any(|f| f != path && f.starts_with(path))
            {
                self.folders.remove(path);
            }
            Ok(())
        }
        fn delete_at_restart(&mut self, path: &Path) -> Result<(), LockError> {
            self.calls.push(format!("delete_at_restart {}", path.display()));
            Ok(())
        }
        fn signer_of(&mut self, path: &Path) -> Result<Option<Signer>, LockError> {
            Ok(self.signers.get(path).cloned().unwrap_or(None))
        }
        fn pe_machine(&mut self, path: &Path) -> Option<u16> {
            self.machines.get(path).copied()
        }
        fn set_provider(&mut self, dll: &Path) -> Result<(), LockError> {
            self.calls.push("set_provider".to_owned());
            self.provider = Some(ProviderEntry {
                dll: Some(dll.to_string_lossy().into_owned()),
                threading_model: Some(THREADING_MODEL.to_owned()),
                listed: true,
            });
            Ok(())
        }
        fn read_provider(&mut self) -> Result<Option<ProviderEntry>, LockError> {
            self.calls.push("read_provider".to_owned());
            if self.drop_read_back {
                return Ok(self
                    .provider
                    .clone()
                    .map(|entry| ProviderEntry { listed: false, ..entry }));
            }
            Ok(self.provider.clone())
        }
        fn remove_provider(&mut self) -> Result<(), LockError> {
            self.calls.push("remove_provider".to_owned());
            self.provider = None;
            Ok(())
        }
        fn receive_medium(&mut self, dest: &Path) -> Result<Received, MediumError> {
            self.calls.push(format!("receive_medium {}", dest.display()));
            let result = self.received.take().expect("one medium per Apply");
            if result.is_ok() {
                self.files.insert(dest.to_path_buf(), b"medium".to_vec());
            }
            result
        }
    }

    #[test]
    fn apply_installs_the_dll_copies_the_medium_writes_the_config_and_registers_last() {
        let mut fake = Fake::new();

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_DONE, "{:?}", fake.calls);

        let position = |what: &str| {
            fake.calls
                .iter()
                .position(|call| call.starts_with(what))
                .unwrap_or_else(|| panic!("no call {what}: {:?}", fake.calls))
        };
        assert!(position("create_folder") < position("copy"));
        assert!(
            position("copy") < position("rename"),
            "the DLL lands before it is moved into place"
        );
        assert!(position("rename") < position("receive_medium"));
        assert!(
            position("receive_medium")
                < position(&format!("write {}", install_folder(&pf()).join(CONFIG_FILE).display()))
        );
        assert_eq!(
            fake.calls.last().map(String::as_str),
            Some("read_provider"),
            "{:?}",
            fake.calls
        );
        assert_eq!(
            fake.calls[fake.calls.len() - 2],
            "set_provider",
            "the registration is the last write: {:?}",
            fake.calls
        );
        let folder = install_folder(&pf());
        let config =
            LockConfig::parse(&String::from_utf8_lossy(&fake.files[&folder.join(CONFIG_FILE)])).expect("a config");
        assert!(config.enabled && config.sync && !config.muted);
        assert_eq!(config.kind, MediumKind::Gif);
        assert_eq!(config.fit, Fit::Center);
        assert_eq!(config.medium.as_deref(), Some("Medium.gif"));
        assert_eq!(
            (config.theme.as_str(), config.extension.as_str(), config.size),
            ("Theme One", "gif", 12)
        );
        assert_eq!(config.sha256, "ab".repeat(32));
        assert_eq!(config.written, iso_utc(1_800_000_000));
        let guard: CrashGuard = serde_json::from_slice(&fake.files[&folder.join(GUARD_FILE)]).expect("a guard");
        assert_eq!(guard.strikes, 0);
        assert!(fake.files.contains_key(&folder.join(STATUS_FILE)));
        assert!(fake.files.contains_key(&folder.join(LOGS_FOLDER).join(LOG_FILE)));
        assert!(fake.files.contains_key(&folder.join(MEDIA_FOLDER).join("Medium.gif")));
        assert!(!fake.files.contains_key(&folder.join(NEW_DLL_FILE)), "no stray copy");
    }

    #[test]
    fn an_apply_over_an_older_one_resets_the_guard_and_drops_a_medium_of_another_extension() {
        let mut fake = Fake::installed();
        let folder = install_folder(&pf());
        fake.files
            .insert(folder.join(MEDIA_FOLDER).join("Medium.mp4"), b"old".to_vec());
        fake.files.insert(folder.join(GUARD_FILE), br#"{"strikes":2}"#.to_vec());
        fake.files.insert(folder.join(STATUS_FILE), b"keep".to_vec());
        fake.provider = None;

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_DONE);

        assert!(!fake.files.contains_key(&folder.join(MEDIA_FOLDER).join("Medium.mp4")));
        assert_eq!(
            fake.files[&folder.join(STATUS_FILE)],
            b"keep",
            "an existing status stays"
        );
        let guard: CrashGuard = serde_json::from_slice(&fake.files[&folder.join(GUARD_FILE)]).expect("a guard");
        assert_eq!(guard.strikes, 0);
    }

    #[test]
    fn the_registered_dll_is_the_one_final_path() {
        let mut fake = Fake::new();
        let final_path = installed_dll(&pf());
        assert_eq!(final_path, pf().join("Sucrose").join("LockScreen").join(DLL_FILE));

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_DONE);

        assert_eq!(
            fake.provider.as_ref().and_then(|entry| entry.dll.clone()),
            Some(final_path.to_string_lossy().into_owned()),
            "InprocServer32 names the final path"
        );
        let new = install_folder(&pf()).join(NEW_DLL_FILE);
        assert!(
            fake.calls
                .contains(&format!("rename {} -> {}", new.display(), final_path.display()))
        );
        assert!(fake.files.contains_key(&final_path));

        assert_eq!(remove_with(true, &mut fake), EXIT_DONE);
        assert!(!fake.files.contains_key(&final_path), "remove deletes the same path");
    }

    #[test]
    fn a_dll_whose_signer_differs_from_the_helper_is_refused_and_removed() {
        let mut fake = Fake::installed();
        fake.provider = None;
        fake.signers
            .insert(helper(), Some(signer("Sucrose Publisher", "key-a")));
        let new = install_folder(&pf()).join(NEW_DLL_FILE);
        fake.signers.insert(new.clone(), Some(signer("Someone Else", "key-b")));
        let before = fake.files[&installed_dll(&pf())].clone();

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_REFUSED);

        assert!(!fake.files.contains_key(&new), "the refused copy is deleted");
        assert_eq!(fake.files[&installed_dll(&pf())], before, "the final path is as it was");
        assert!(!fake.wrote("set_provider") && !fake.wrote("receive_medium"));

        // A signed helper with an unsigned DLL is refused too; two unsigned files (a development build) are a match.
        fake.signers.insert(new.clone(), None);
        fake.received = Some(Ok(gif_received()));
        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_REFUSED);
        fake.signers.insert(helper(), None);
        fake.received = Some(Ok(gif_received()));
        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_DONE);
        // The same publisher passes.
        fake.signers.insert(helper(), Some(signer("P", "key-a")));
        fake.signers.insert(new, Some(signer("P", "key-a")));
        fake.received = Some(Ok(gif_received()));
        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_DONE);
    }

    fn signer(name: &str, key: &str) -> Signer {
        Signer {
            name: name.to_owned(),
            key: key.to_owned(),
        }
    }

    #[test]
    fn a_dll_with_the_same_signer_name_but_another_key_is_refused_and_removed() {
        let mut fake = Fake::installed();
        fake.provider = None;
        let new = install_folder(&pf()).join(NEW_DLL_FILE);
        fake.signers
            .insert(helper(), Some(signer("SignPath Foundation", "key-ours")));
        fake.signers
            .insert(new.clone(), Some(signer("SignPath Foundation", "key-theirs")));
        let before = fake.files[&installed_dll(&pf())].clone();

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_REFUSED);

        assert!(!fake.files.contains_key(&new), "the refused copy is deleted");
        assert_eq!(fake.files[&installed_dll(&pf())], before, "the final path is as it was");
        assert!(!fake.wrote("set_provider") && !fake.wrote("receive_medium"));
    }

    #[test]
    fn a_dll_of_another_architecture_is_refused() {
        let mut fake = Fake::new();
        fake.machines.insert(install_folder(&pf()).join(NEW_DLL_FILE), 0x014C);

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_REFUSED);

        assert!(!fake.files.contains_key(&install_folder(&pf()).join(NEW_DLL_FILE)));
        assert!(!fake.files.contains_key(&installed_dll(&pf())));
        assert!(fake.provider.is_none());
        // Not a PE file at all.
        let mut other = Fake::new();
        other.machines.remove(&install_folder(&pf()).join(NEW_DLL_FILE));
        assert_eq!(apply_with(true, &helper(), &mut other), EXIT_REFUSED);
    }

    #[test]
    fn the_pe_machine_is_read_from_the_header_bytes() {
        let mut head = vec![0_u8; 256];
        head[..2].copy_from_slice(b"MZ");
        head[0x3C..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        head[0x80..0x84].copy_from_slice(b"PE\0\0");
        head[0x84..0x86].copy_from_slice(&0x8664_u16.to_le_bytes());
        assert_eq!(pe_machine_of(&head), Some(0x8664));
        assert_eq!(pe_machine_of(&head[..0x85]), None, "cut off");
        assert_eq!(pe_machine_of(b"GIF89a"), None);
        head[0x80] = b'X';
        assert_eq!(pe_machine_of(&head), None);
    }

    #[test]
    fn a_wow64_helper_is_refused_before_anything_is_written() {
        let mut fake = Fake::new();
        fake.wow64 = true;

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_REFUSED);
        assert_eq!(
            refresh_with(
                true,
                &helper(),
                &mut Fake {
                    wow64: true,
                    ..Fake::installed()
                }
            ),
            EXIT_REFUSED
        );

        assert!(fake.calls.is_empty(), "{:?}", fake.calls);
    }

    #[test]
    fn an_untrusted_existing_folder_is_refused_before_anything_is_written() {
        for bad in [1, 2, 4] {
            let mut fake = Fake::new();
            let all = folders(&pf());
            fake.folders.insert(all[0].clone(), FolderState::Trusted);
            fake.folders.insert(all[bad].clone(), FolderState::Untrusted);

            assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_REFUSED, "{bad}");

            assert!(fake.calls.is_empty(), "{bad}: {:?}", fake.calls);
        }
        // An Untrusted one under refresh and remove: refresh refuses; remove deletes the keys and never walks the folder.
        let mut fake = Fake::installed();
        fake.folders.insert(install_folder(&pf()), FolderState::Untrusted);
        assert_eq!(refresh_with(true, &helper(), &mut fake), EXIT_REFUSED);
        assert_eq!(remove_with(true, &mut fake), EXIT_REFUSED);
        assert!(fake.provider.is_none(), "the keys are gone");
        assert!(
            !fake.wrote("remove_tree"),
            "a folder others can change is never walked with elevated rights"
        );
    }

    #[test]
    fn a_medium_over_the_cap_or_with_a_wrong_magic_is_refused_and_nothing_is_registered() {
        let new_medium = install_folder(&pf()).join(MEDIA_FOLDER).join(NEW_MEDIUM_FILE);
        let mut cases: Vec<(&str, Result<Received, MediumError>)> = Vec::new();
        cases.push(("pipe", Err(MediumError::TimedOut)));
        cases.push(("framing", Err(MediumError::Header(FramingError::TooLarge))));
        let mut over = gif_received();
        over.header.size = MAX_MEDIUM_BYTES + 1;
        over.bytes = MAX_MEDIUM_BYTES + 1;
        cases.push(("over the cap", Ok(over)));
        let mut wrong = gif_received();
        wrong.head = b"MZ\x90\x00 not a gif".to_vec();
        cases.push(("magic", Ok(wrong)));
        let mut digest = gif_received();
        digest.sha256 = "cd".repeat(32);
        cases.push(("digest", Ok(digest)));
        let mut short = gif_received();
        short.bytes = 5;
        cases.push(("size", Ok(short)));
        for (what, result) in cases {
            let mut fake = Fake::new();
            fake.received = Some(result);

            assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_MEDIUM, "{what}");

            assert!(
                !fake.files.contains_key(&new_medium),
                "{what}: the partial file is deleted"
            );
            assert!(fake.provider.is_none(), "{what}: nothing is registered");
            assert!(
                !fake.wrote("set_provider") && !fake.wrote("write "),
                "{what}: {:?}",
                fake.calls
            );
        }
        assert_eq!(
            verify_received(&Received {
                bytes: MAX_MEDIUM_BYTES + 1,
                ..gif_received()
            }),
            Err(MediumError::TooLarge)
        );
    }

    #[test]
    fn a_registration_that_does_not_read_back_is_removed_again() {
        let mut fake = Fake::new();
        fake.drop_read_back = true;

        assert_eq!(apply_with(true, &helper(), &mut fake), EXIT_NOT_KEPT);

        assert!(fake.provider.is_none(), "the keys are removed again");
        assert_eq!(fake.calls.last().map(String::as_str), Some("remove_provider"));
    }

    #[test]
    fn a_process_that_is_not_elevated_touches_nothing() {
        let mut fake = Fake::installed();

        assert_eq!(apply_with(false, &helper(), &mut fake), EXIT_NOT_ELEVATED);
        assert_eq!(remove_with(false, &mut fake), EXIT_NOT_ELEVATED);
        assert_eq!(refresh_with(false, &helper(), &mut fake), EXIT_NOT_ELEVATED);

        assert!(fake.calls.is_empty(), "{:?}", fake.calls);
        assert!(fake.provider.is_some());
    }

    #[test]
    fn remove_deletes_both_keys_then_the_folder_and_is_idempotent() {
        let mut fake = Fake::installed();

        assert_eq!(remove_with(true, &mut fake), EXIT_DONE);

        assert_eq!(fake.calls[0], "remove_provider", "the keys go first: {:?}", fake.calls);
        assert_eq!(
            fake.calls[1],
            format!("remove_tree {}", install_folder(&pf()).display())
        );
        assert!(fake.provider.is_none());
        assert!(
            fake.files.keys().all(|file| !file.starts_with(pf())),
            "nothing of the install is left: {:?}",
            fake.files.keys()
        );
        assert!(
            fake.folders.is_empty(),
            "the folder and the empty Sucrose folder are gone: {:?}",
            fake.folders
        );
        // Nothing there: still done, and still no other key is touched.
        let mut again = Fake::new();
        assert_eq!(remove_with(true, &mut again), EXIT_DONE);
        assert_eq!(
            again.calls,
            [
                "remove_provider",
                format!("remove_dir_if_empty {}", pf().join("Sucrose").display()).as_str()
            ]
        );
        // A Sucrose folder with something else in it stays.
        let mut other = Fake::installed();
        other.files.insert(pf().join("Sucrose").join("Other.txt"), Vec::new());
        assert_eq!(remove_with(true, &mut other), EXIT_DONE);
        assert!(
            other.folders.contains_key(&pf().join("Sucrose"))
                || other.files.contains_key(&pf().join("Sucrose").join("Other.txt"))
        );
    }

    #[test]
    fn a_file_in_use_is_deleted_at_the_next_restart() {
        let mut fake = Fake::installed();
        fake.in_use.insert(installed_dll(&pf()));

        assert_eq!(remove_with(true, &mut fake), EXIT_DONE);

        assert!(fake.provider.is_none(), "no key points at the DLL any more");
        assert!(
            fake.calls
                .contains(&format!("delete_at_restart {}", installed_dll(&pf()).display())),
            "{:?}",
            fake.calls
        );
    }

    #[test]
    fn refresh_replaces_only_the_dll_and_only_when_registered() {
        let mut unregistered = Fake::installed();
        unregistered.provider = None;
        assert_eq!(refresh_with(true, &helper(), &mut unregistered), EXIT_REFUSED);
        assert!(!unregistered.wrote("copy"), "{:?}", unregistered.calls);

        let mut other = Fake::installed();
        other.provider = Some(ProviderEntry {
            dll: Some("Somewhere\\Else.dll".to_owned()),
            threading_model: None,
            listed: true,
        });
        assert_eq!(
            refresh_with(true, &helper(), &mut other),
            EXIT_REFUSED,
            "another DLL is not ours to replace"
        );

        let mut fake = Fake::installed();
        let before: BTreeMap<_, _> = fake.files.clone();
        fake.files
            .insert(helper().with_file_name(DLL_FILE), b"newer dll".to_vec());
        assert_eq!(refresh_with(true, &helper(), &mut fake), EXIT_DONE, "{:?}", fake.calls);
        let dll = installed_dll(&pf());
        assert_eq!(fake.files[&dll], b"newer dll");
        for (path, bytes) in &before {
            if *path != dll && *path != helper().with_file_name(DLL_FILE) {
                assert_eq!(fake.files.get(path), Some(bytes), "{} is untouched", path.display());
            }
        }
        for call in &fake.calls {
            assert!(
                call.starts_with("copy")
                    || call.starts_with("rename")
                    || call == "read_provider"
                    || call.starts_with("remove_file"),
                "refresh does only DLL work: {call}"
            );
        }
        assert!(fake.provider.is_some());
    }

    #[test]
    fn the_pipe_name_carries_the_session_and_the_keys_are_the_legacy_layout() {
        assert_eq!(pipe_name(3), r"\\.\pipe\Sucrose.LockScreen.3");
        assert_eq!(
            class_key(),
            r"SOFTWARE\Classes\CLSID\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}"
        );
        assert_eq!(inproc_key(), format!(r"{}\InprocServer32", class_key()));
        assert!(provider_list_key().ends_with(r"Credential Providers\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}"));
        assert_eq!(provider_name(), "Sucrose Lock Screen");
    }

    /// A per-process scratch folder below the target folder, removed when it drops.
    struct ScratchProgramFiles(PathBuf);

    impl ScratchProgramFiles {
        fn new(tag: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target")
                .join(format!("lock-installed-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(install_folder(&root)).expect("scratch folder");
            Self(root)
        }
    }

    impl Drop for ScratchProgramFiles {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_installed_state_reads_config_status_and_the_dll_hash_and_a_bad_file_reads_as_none() {
        let scratch = ScratchProgramFiles::new("read");
        let folder = install_folder(&scratch.0);
        let config = LockConfig {
            enabled: true,
            theme: "Theme One".to_owned(),
            sha256: "ab".repeat(32),
            ..LockConfig::default()
        };
        std::fs::write(
            folder.join(CONFIG_FILE),
            serde_json::to_vec_pretty(&config).expect("json"),
        )
        .expect("config");
        std::fs::write(folder.join(STATUS_FILE), b"").expect("status");
        std::fs::write(installed_dll(&scratch.0), b"abc").expect("dll");

        let state = read_installed_at(&scratch.0, true);
        assert!(state.registered);
        assert_eq!(state.config, Some(config));
        assert_eq!(state.status, None, "a zero-byte new Status.json is no status");
        assert_eq!(
            state.dll_sha256.as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            "the SHA-256 of abc"
        );

        std::fs::write(folder.join(CONFIG_FILE), b"not json").expect("config");
        std::fs::write(
            folder.join(STATUS_FILE),
            br#"{"build":26100,"ubr":3,"elements":"found"}"#,
        )
        .expect("status");
        let state = read_installed_at(&scratch.0, false);
        assert!(!state.registered);
        assert_eq!(
            state.config, None,
            "a config that does not parse means the feature is off"
        );
        assert_eq!(state.status.map(|status| status.build), Some(26100));
    }

    #[test]
    fn an_empty_install_folder_reads_as_nothing_installed() {
        let scratch = ScratchProgramFiles::new("empty");
        assert_eq!(read_installed_at(&scratch.0, false), InstalledState::default());
        let missing = scratch.0.join("nowhere");
        assert_eq!(read_installed_at(&missing, false), InstalledState::default());
    }

    #[test]
    fn the_real_machine_state_is_read_without_writing_and_agrees_with_the_provider_keys() {
        // Reads only (05-115): the keys, the install folder below Program Files and the Windows build; nothing is asserted about
        // whether the provider is installed on the machine that runs the test.
        let state = read_installed();
        assert_eq!(state.registered, provider_registered());
        let (build, _ubr) = windows_build_and_ubr();
        assert_eq!(
            build > 0,
            cfg!(target_os = "windows"),
            "a build number exactly where there is a Windows"
        );
    }
}

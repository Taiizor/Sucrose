//! The Windows side of the lock screen verbs (DESK-10, D-17, D-18, D-069): the real folders, registry and pipe behind
//! [`crate::lock_screen::LockMachine`], and the one-shot pipe that carries the medium from the service to the elevated helper.
//!
//! What may be done, and in which order, is decided by [`crate::lock_screen`]; this file only does it. The elevated helper imports
//! only KnownDLLs (D-054): `wintrust.dll` and `crypt32.dll` are not among them, so [`RuntimeTrust`] loads both from System32 at run
//! time and takes their functions with `GetProcAddress`; nothing here links either library.

use std::{
    ffi::c_void,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt, io::AsRawHandle},
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use sucrose_core::lock_screen::{decode_header, encode_header};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING, ERROR_MORE_DATA, ERROR_NO_DATA,
            ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, ERROR_SUCCESS, HANDLE, HLOCAL, HMODULE,
            HWND, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0, WIN32_ERROR,
        },
        Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, ACL,
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
                SE_FILE_OBJECT,
            },
            Cryptography::CERT_CONTEXT,
            DACL_SECURITY_INFORMATION, GetAce, GetSidIdentifierAuthority, GetSidSubAuthority, GetSidSubAuthorityCount,
            INHERIT_ONLY_ACE, IsValidSid, IsWellKnownSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
            SECURITY_ATTRIBUTES, WinBuiltinAdministratorsSid, WinLocalSystemSid,
            WinTrust::{
                CRYPT_PROVIDER_CERT, CRYPT_PROVIDER_DATA, CRYPT_PROVIDER_SGNR, WINTRUST_ACTION_GENERIC_VERIFY_V2,
                WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE,
                WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
            },
        },
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
            FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_SHARE_NONE, FlushFileBuffers,
            MOVEFILE_DELAY_UNTIL_REBOOT, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW, OPEN_EXISTING,
            PIPE_ACCESS_OUTBOUND, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
        },
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
                PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
            },
            Registry::{
                HKEY, HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE,
                KEY_WOW64_64KEY, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey,
                RegCreateKeyExW, RegDeleteKeyExW, RegDeleteTreeW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
            },
            RemoteDesktop::ProcessIdToSessionId,
            SystemInformation::IMAGE_FILE_MACHINE,
            Threading::{
                CreateEventW, GetCurrentProcess, GetCurrentProcessId, IsWow64Process2, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, ResetEvent, WaitForSingleObject,
            },
        },
        UI::Shell::FOLDERID_ProgramFiles,
    },
    core::{BOOL, GUID, PCWSTR, PWSTR},
};

use super::{current_user_sid, known_folders::folder_path};
use crate::{
    PlatformError,
    lock_screen::{
        FolderState, LockError, LockMachine, MediumError, MediumServer, PIPE_IDLE_MS, ProviderEntry, Received,
        ServeOutcome, Signer, THREADING_MODEL, class_key, inproc_key, install_folder, pe_machine_of, pipe_name,
        provider_list_key, provider_name,
    },
};

/// Closes a handle when dropped.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful call that hands over ownership and is closed exactly once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn lock_error(context: &'static str, error: &windows::core::Error) -> LockError {
    LockError {
        context,
        code: error.code().0,
    }
}

fn io_error(context: &'static str, error: &std::io::Error) -> LockError {
    LockError {
        context,
        code: error.raw_os_error().unwrap_or(0),
    }
}

fn status_error(context: &'static str, status: WIN32_ERROR) -> LockError {
    LockError {
        context,
        code: windows::core::HRESULT::from_win32(status.0).0,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The folder rule (mirrors the DLL's own check, 05-109): no reparse point, an owner of SYSTEM, Administrators or
// TrustedInstaller, and no allow entry that lets anyone else change the folder.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Principal {
    System,
    Administrators,
    TrustedInstaller,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Ace {
    principal: Principal,
    allows: bool,
    mask: u32,
    inherit_only: bool,
}

/// Write data (0x2), append (0x4), write extended attributes (0x10), delete child (0x40), write attributes (0x100), delete,
/// change the DACL, change the owner, generic all and generic write.
const CHANGE_RIGHTS: u32 = 0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;

const TRUSTED_INSTALLER_SUBAUTHORITIES: [u32; 6] = [
    80,
    956_008_885,
    3_418_522_649,
    1_831_038_044,
    1_853_292_631,
    2_271_478_464,
];

fn is_trusted(owner: Principal, dacl: Option<&[Ace]>, is_reparse_point: bool) -> bool {
    let Some(aces) = dacl else {
        return false;
    };
    !is_reparse_point
        && owner != Principal::Other
        && aces.iter().all(|ace| {
            !ace.allows || ace.inherit_only || ace.principal != Principal::Other || ace.mask & CHANGE_RIGHTS == 0
        })
}

fn is_trusted_installer(sid: PSID) -> bool {
    // SAFETY: `sid` points into a security descriptor or an ACE the caller keeps alive; every pointer the SID functions return
    // points into that SID and is checked for null before it is read.
    unsafe {
        if !IsValidSid(sid).as_bool() {
            return false;
        }
        let authority = GetSidIdentifierAuthority(sid);
        let count = GetSidSubAuthorityCount(sid);
        if authority.is_null() || count.is_null() || usize::from(*count) != TRUSTED_INSTALLER_SUBAUTHORITIES.len() {
            return false;
        }
        if (*authority).Value != [0, 0, 0, 0, 0, 5] {
            return false;
        }
        TRUSTED_INSTALLER_SUBAUTHORITIES
            .iter()
            .enumerate()
            .all(|(index, wanted)| {
                let part = GetSidSubAuthority(sid, index as u32);
                !part.is_null() && *part == *wanted
            })
    }
}

fn principal(sid: PSID) -> Principal {
    if sid.is_invalid() {
        return Principal::Other;
    }
    // SAFETY: `sid` points into a security descriptor or an ACE that the caller keeps alive for these calls.
    let (system, administrators) = unsafe {
        (
            IsWellKnownSid(sid, WinLocalSystemSid).as_bool(),
            IsWellKnownSid(sid, WinBuiltinAdministratorsSid).as_bool(),
        )
    };
    if system {
        Principal::System
    } else if administrators {
        Principal::Administrators
    } else if is_trusted_installer(sid) {
        Principal::TrustedInstaller
    } else {
        Principal::Other
    }
}

/// The entries of `acl`; an entry this cannot read counts as every right granted to someone else.
fn aces(acl: *const ACL) -> Option<Vec<Ace>> {
    if acl.is_null() {
        return None;
    }
    let unreadable = Ace {
        principal: Principal::Other,
        allows: true,
        mask: u32::MAX,
        inherit_only: false,
    };
    // SAFETY: `acl` is a non-null DACL inside a security descriptor that the caller keeps alive.
    let count = unsafe { (*acl).AceCount };
    let mut list = Vec::with_capacity(usize::from(count));
    for index in 0..u32::from(count) {
        let mut entry: *mut c_void = ptr::null_mut();
        // SAFETY: `index` is below the ACL's entry count; GetAce writes a pointer into the same ACL.
        if unsafe { GetAce(acl, index, &raw mut entry) }.is_err() || entry.is_null() {
            list.push(unreadable);
            continue;
        }
        // SAFETY: every ACE starts with an ACE_HEADER; GetAce returned a pointer to one inside the live ACL.
        let header = unsafe { *(entry.cast::<ACE_HEADER>()) };
        let inherit_only = u32::from(header.AceFlags) & INHERIT_ONLY_ACE.0 != 0;
        if [1_u8, 6, 10, 12].contains(&header.AceType) {
            list.push(Ace {
                allows: false,
                inherit_only,
                ..unreadable
            });
        } else if header.AceType == 0 || header.AceType == 9 {
            // SAFETY: both ACE types are laid out as ACCESS_ALLOWED_ACE (header, mask, then the SID at SidStart).
            let allowed = unsafe { &*(entry.cast::<ACCESS_ALLOWED_ACE>()) };
            list.push(Ace {
                principal: principal(PSID((&raw const allowed.SidStart).cast_mut().cast())),
                allows: true,
                mask: allowed.Mask,
                inherit_only,
            });
        } else {
            list.push(Ace {
                inherit_only,
                ..unreadable
            });
        }
    }
    Some(list)
}

/// The owner and the DACL of the folder at `path` in the rule's terms; `None` when they cannot be read.
fn security_of_path(path: &Path) -> Option<(Principal, Option<Vec<Ace>>)> {
    let name = wide_path(path);
    let (mut owner, mut dacl, mut descriptor) =
        (PSID::default(), ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default());
    // SAFETY: `name` is NUL-terminated and outlives the call; the out pointers are valid locals; the descriptor is freed below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&raw mut owner),
            None,
            Some(&raw mut dacl),
            None,
            &raw mut descriptor,
        )
    };
    let security = (status == ERROR_SUCCESS).then(|| (principal(owner), aces(dacl)));
    if !descriptor.is_invalid() {
        // SAFETY: the descriptor was allocated by the system for the caller and is freed once; nothing points into it afterwards.
        unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    }
    security
}

fn folder_state_of(path: &Path) -> FolderState {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return FolderState::Missing;
    };
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 || !meta.is_dir() {
        return FolderState::Untrusted;
    }
    match security_of_path(path) {
        Some((owner, dacl)) if is_trusted(owner, dacl.as_deref(), false) => FolderState::Trusted,
        _ => FolderState::Untrusted,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The signer, read without linking wintrust.dll or crypt32.dll.

/// What `GetProcAddress` returns.
type Raw = unsafe extern "system" fn() -> isize;
type WinVerifyTrustFn = unsafe extern "system" fn(HWND, *mut GUID, *mut c_void) -> i32;
type ProvDataFn = unsafe extern "system" fn(HANDLE) -> *mut CRYPT_PROVIDER_DATA;
type SignerFn = unsafe extern "system" fn(*mut CRYPT_PROVIDER_DATA, u32, BOOL, u32) -> *mut CRYPT_PROVIDER_SGNR;
type CertFn = unsafe extern "system" fn(*mut CRYPT_PROVIDER_SGNR, u32) -> *mut CRYPT_PROVIDER_CERT;
type NameFn = unsafe extern "system" fn(*const CERT_CONTEXT, u32, u32, *const c_void, *mut u16, u32) -> u32;

/// The WinVerifyTrust codes that mean "revocation could not be looked up" (the check is repeated without it).
const REVOCATION_UNKNOWN: [u32; 2] = [0x8009_2012, 0x8009_2013];
/// `CERT_NAME_ATTR_TYPE`.
const CERT_NAME_ATTR: u32 = 3;
/// `szOID_COMMON_NAME`.
const COMMON_NAME_OID: &[u8] = b"2.5.4.3\0";

/// The signer check of the elevated helper: the same answer as `os_windows::trust::authenticode_publisher`, with the two libraries
/// loaded from System32 at run time so that neither is in the helper's import table (D-054, D-069).
pub(super) struct RuntimeTrust {
    verify: WinVerifyTrustFn,
    prov_data: ProvDataFn,
    signer: SignerFn,
    cert: CertFn,
    name: NameFn,
}

impl RuntimeTrust {
    /// Loads both libraries and takes the five functions; `None` when any is missing (the check then fails closed).
    pub(super) fn load() -> Option<Self> {
        let system32 = |name: PCWSTR| -> Option<HMODULE> {
            // SAFETY: `name` is a constant NUL-terminated library name; LOAD_LIBRARY_SEARCH_SYSTEM32 restricts the search to
            // System32, so no folder of the user or of the App is consulted.
            unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()
        };
        let wintrust = system32(windows::core::w!("wintrust.dll"))?;
        let crypt32 = system32(windows::core::w!("crypt32.dll"))?;
        // SAFETY: each name is a constant NUL-terminated ASCII string and each module is loaded; the function types are the ones
        // the SDK documents for these exports, so the transmutes only give the pointers their real types.
        unsafe {
            Some(Self {
                verify: std::mem::transmute::<Raw, WinVerifyTrustFn>(GetProcAddress(
                    wintrust,
                    windows::core::s!("WinVerifyTrust"),
                )?),
                prov_data: std::mem::transmute::<Raw, ProvDataFn>(GetProcAddress(
                    wintrust,
                    windows::core::s!("WTHelperProvDataFromStateData"),
                )?),
                signer: std::mem::transmute::<Raw, SignerFn>(GetProcAddress(
                    wintrust,
                    windows::core::s!("WTHelperGetProvSignerFromChain"),
                )?),
                cert: std::mem::transmute::<Raw, CertFn>(GetProcAddress(
                    wintrust,
                    windows::core::s!("WTHelperGetProvCertFromChain"),
                )?),
                name: std::mem::transmute::<Raw, NameFn>(GetProcAddress(
                    crypt32,
                    windows::core::s!("CertGetNameStringW"),
                )?),
            })
        }
    }

    /// The leaf signer's common name of `path` when Windows trusts the signature; `None` for no signature or one it does not trust.
    #[cfg(test)]
    pub(super) fn publisher(&self, path: &Path) -> Result<Option<String>, LockError> {
        Ok(self.signer(path)?.map(|signer| signer.name))
    }

    /// The leaf signer of `path` (common name and public key fingerprint) when Windows trusts the signature; `None` for no
    /// signature or one it does not trust.
    pub(super) fn signer(&self, path: &Path) -> Result<Option<Signer>, LockError> {
        let file = File::open(path).map_err(|error| io_error("opening the file to check its signature", &error))?;
        let name = wide_path(path);
        let first = self.run(&file, &name, WTD_REVOKE_WHOLECHAIN);
        Ok(match first {
            Run::RevocationUnknown => match self.run(&file, &name, WTD_REVOKE_NONE) {
                Run::Signer(signer) => Some(signer),
                Run::Refused | Run::RevocationUnknown => None,
            },
            Run::Signer(signer) => Some(signer),
            Run::Refused => None,
        })
    }

    fn run(
        &self,
        file: &File,
        name: &[u16],
        revocation: windows::Win32::Security::WinTrust::WINTRUST_DATA_REVOCATION_CHECKS,
    ) -> Run {
        let mut file_info = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(name.as_ptr()),
            hFile: HANDLE(file.as_raw_handle()),
            pgKnownSubject: ptr::null_mut(),
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: revocation,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 {
                pFile: &raw mut file_info,
            },
            dwStateAction: WTD_STATEACTION_VERIFY,
            ..WINTRUST_DATA::default()
        };
        let no_window = HWND(-1_isize as *mut c_void);
        let mut action: GUID = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        // SAFETY: `data` is fully initialised; its file info and the NUL-terminated path in `name` live until after the CLOSE call
        // below; the handle belongs to `file`, which the caller keeps open.
        let status = unsafe { (self.verify)(no_window, &raw mut action, (&raw mut data).cast()) };
        let subject = if status == 0 {
            // SAFETY: the verification succeeded and its state is not closed yet.
            unsafe { self.signer_of_state(&data) }
        } else {
            None
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        // SAFETY: the CLOSE action only releases the state the verify call allocated; `data` and `action` are still valid.
        unsafe { (self.verify)(no_window, &raw mut action, (&raw mut data).cast()) };
        if status == 0 {
            return subject.map_or(Run::Refused, Run::Signer);
        }
        #[allow(clippy::cast_sign_loss, reason = "the SDK lists these HRESULTs as unsigned numbers")]
        if REVOCATION_UNKNOWN.contains(&(status as u32)) {
            Run::RevocationUnknown
        } else {
            Run::Refused
        }
    }

    /// # Safety
    /// `data` must be a WINTRUST_DATA whose verification just succeeded and whose state has not been closed.
    unsafe fn signer_of_state(&self, data: &WINTRUST_DATA) -> Option<Signer> {
        // SAFETY: per the contract the state handle is valid; each helper returns null for what it cannot find, which is checked
        // before use, and the structures it returns belong to the state, which is open for the whole call.
        unsafe {
            let provider = (self.prov_data)(data.hWVTStateData);
            if provider.is_null() {
                return None;
            }
            let signer = (self.signer)(provider, 0, BOOL(0), 0);
            if signer.is_null() {
                return None;
            }
            let leaf = (self.cert)(signer, 0);
            if leaf.is_null() || (*leaf).pCert.is_null() {
                return None;
            }
            let mut text = [0_u16; 256];
            let written = (self.name)(
                (*leaf).pCert,
                CERT_NAME_ATTR,
                0,
                COMMON_NAME_OID.as_ptr().cast(),
                text.as_mut_ptr(),
                text.len() as u32,
            );
            let length = (written as usize).saturating_sub(1).min(text.len());
            let name = String::from_utf16_lossy(&text[..length]);
            // The key of the leaf: its algorithm identifier and public key bits, which no other certificate shares.
            let info = (*(*leaf).pCert).pCertInfo;
            if info.is_null() {
                return None;
            }
            let public = &(*info).SubjectPublicKeyInfo;
            let algorithm = if public.Algorithm.pszObjId.is_null() {
                &[][..]
            } else {
                public.Algorithm.pszObjId.as_bytes()
            };
            let blob = |data: *const u8, length: u32| -> &[u8] {
                if data.is_null() || length == 0 {
                    &[]
                } else {
                    std::slice::from_raw_parts(data, length as usize)
                }
            };
            let parameters = blob(public.Algorithm.Parameters.pbData, public.Algorithm.Parameters.cbData);
            let bits = blob(public.PublicKey.pbData, public.PublicKey.cbData);
            if bits.is_empty() {
                return None;
            }
            Some(Signer {
                name,
                key: key_fingerprint(algorithm, parameters, bits, public.PublicKey.cUnusedBits),
            })
        }
    }
}

/// The SHA-256 of a public key as lower-case hex: the algorithm identifier, its parameters, the key bits and the count of
/// unused bits, each part with its length in front so that no two different keys can give the same input.
fn key_fingerprint(algorithm: &[u8], parameters: &[u8], bits: &[u8], unused_bits: u32) -> String {
    let mut hash = Sha256::new();
    for part in [algorithm, parameters, bits] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    hash.update(unused_bits.to_le_bytes());
    hex(&hash.finalize())
}

enum Run {
    Signer(Signer),
    Refused,
    RevocationUnknown,
}

// ---------------------------------------------------------------------------------------------------------------------
// The machine.

/// The real machine: the folders under `%ProgramFiles%`, HKLM and the pipe. Only the elevated helper's verbs call its writers.
pub(crate) struct WindowsLockMachine {
    trust: Option<RuntimeTrust>,
}

impl WindowsLockMachine {
    pub(crate) fn new() -> Self {
        Self { trust: None }
    }
}

fn os_native_machine() -> u16 {
    let mut process = IMAGE_FILE_MACHINE::default();
    let mut native = IMAGE_FILE_MACHINE::default();
    // SAFETY: both out pointers are valid locals and the pseudo handle of the current process needs no closing.
    let _ = unsafe { IsWow64Process2(GetCurrentProcess(), &raw mut process, Some(&raw mut native)) };
    native.0
}

fn is_wow64_process() -> bool {
    let mut process = IMAGE_FILE_MACHINE::default();
    let mut native = IMAGE_FILE_MACHINE::default();
    // SAFETY: both out pointers are valid locals and the pseudo handle of the current process needs no closing.
    if unsafe { IsWow64Process2(GetCurrentProcess(), &raw mut process, Some(&raw mut native)) }.is_err() {
        // Unknown counts as WOW64: the verb refuses rather than serving LogonUI a DLL of the wrong width.
        return true;
    }
    process.0 != 0
}

fn move_file(
    from: &Path,
    to: Option<&Path>,
    flags: windows::Win32::Storage::FileSystem::MOVE_FILE_FLAGS,
    context: &'static str,
) -> Result<(), LockError> {
    let from = wide_path(from);
    let to = to.map(wide_path);
    // SAFETY: both names are NUL-terminated and outlive the call; a null target with DELAY_UNTIL_REBOOT asks for a delete.
    unsafe {
        MoveFileExW(
            PCWSTR(from.as_ptr()),
            to.as_ref().map_or(PCWSTR::null(), |to| PCWSTR(to.as_ptr())),
            flags,
        )
    }
    .map_err(|error| lock_error(context, &error))
}

/// Removes what is below `folder` and the folder, without following any link; files that something holds open are returned.
fn remove_tree_collect(folder: &Path, in_use: &mut Vec<PathBuf>) -> Result<(), LockError> {
    let entries = fs::read_dir(folder).map_err(|error| io_error("listing a folder to delete", &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error("listing a folder to delete", &error))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|error| io_error("reading a file to delete", &error))?;
        let link = meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
        if meta.is_dir() && !link {
            remove_tree_collect(&path, in_use)?;
            continue;
        }
        let removed = if meta.is_dir() {
            fs::remove_dir(&path)
        } else {
            fs::remove_file(&path)
        };
        if let Err(error) = removed {
            match error.raw_os_error() {
                // Access denied and a sharing violation are what a loaded DLL answers.
                Some(5 | 32) => in_use.push(path),
                _ => return Err(io_error("deleting a file", &error)),
            }
        }
    }
    match fs::remove_dir(folder) {
        Ok(()) => Ok(()),
        // Not empty: files in use are still in it.
        Err(error) if error.raw_os_error() == Some(145) => Ok(()),
        Err(error) => Err(io_error("deleting a folder", &error)),
    }
}

impl LockMachine for WindowsLockMachine {
    fn program_files(&self) -> Option<PathBuf> {
        folder_path(&FOLDERID_ProgramFiles)
    }

    fn is_wow64(&self) -> bool {
        is_wow64_process()
    }

    fn native_machine(&self) -> u16 {
        os_native_machine()
    }

    fn now_secs(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    }

    fn folder_state(&mut self, path: &Path) -> FolderState {
        folder_state_of(path)
    }

    fn create_folder(&mut self, path: &Path) -> Result<(), LockError> {
        fs::create_dir(path).map_err(|error| io_error("making a folder", &error))
    }

    fn copy(&mut self, from: &Path, to: &Path) -> Result<(), LockError> {
        fs::copy(from, to)
            .map(|_| ())
            .map_err(|error| io_error("copying the DLL", &error))
    }

    fn write_atomic(&mut self, path: &Path, bytes: &[u8]) -> Result<(), LockError> {
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temporary)
            .map_err(|error| io_error("writing a file", &error))?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| io_error("writing a file", &error))?;
        drop(file);
        move_file(
            &temporary,
            Some(path),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            "replacing a file",
        )
    }

    fn create_empty_if_missing(&mut self, path: &Path) -> Result<(), LockError> {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(_) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(io_error("making a file", &error)),
        }
    }

    fn rename_over(&mut self, from: &Path, to: &Path) -> Result<(), LockError> {
        move_file(
            from,
            Some(to),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            "moving a file into place",
        )
    }

    fn remove_file(&mut self, path: &Path) -> Result<(), LockError> {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error("deleting a file", &error)),
        }
    }

    fn remove_tree(&mut self, path: &Path) -> Result<Vec<PathBuf>, LockError> {
        let mut in_use = Vec::new();
        remove_tree_collect(path, &mut in_use)?;
        Ok(in_use)
    }

    fn remove_dir_if_empty(&mut self, path: &Path) -> Result<(), LockError> {
        match fs::remove_dir(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(145) => Ok(()),
            Err(error) => Err(io_error("deleting a folder", &error)),
        }
    }

    fn delete_at_restart(&mut self, path: &Path) -> Result<(), LockError> {
        move_file(path, None, MOVEFILE_DELAY_UNTIL_REBOOT, "deleting at the next restart")
    }

    fn signer_of(&mut self, path: &Path) -> Result<Option<Signer>, LockError> {
        if self.trust.is_none() {
            self.trust = RuntimeTrust::load();
        }
        match &self.trust {
            Some(trust) => trust.signer(path),
            None => Err(LockError {
                context: "loading the signature check",
                code: 0,
            }),
        }
    }

    fn pe_machine(&mut self, path: &Path) -> Option<u16> {
        let mut head = vec![0_u8; 4096];
        let read = File::open(path).and_then(|mut file| file.read(&mut head)).ok()?;
        pe_machine_of(&head[..read])
    }

    fn set_provider(&mut self, dll: &Path) -> Result<(), LockError> {
        let name = provider_name();
        set_string(&class_key(), "", name)?;
        let inproc = inproc_key();
        set_string(&inproc, "", &dll.to_string_lossy())?;
        set_string(&inproc, "ThreadingModel", THREADING_MODEL)?;
        set_string(&provider_list_key(), "", name)
    }

    fn read_provider(&mut self) -> Result<Option<ProviderEntry>, LockError> {
        Ok(read_entry())
    }

    fn remove_provider(&mut self) -> Result<(), LockError> {
        delete_tree(&provider_list_key())?;
        delete_tree(&class_key())
    }

    fn receive_medium(&mut self, dest: &Path) -> Result<Received, MediumError> {
        receive_medium(dest, current_session_id())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The registry (HKLM, 64-bit view).

fn reg_sz_bytes(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn set_string(subkey: &str, name: &str, value: &str) -> Result<(), LockError> {
    let (subkey, name) = (wide(subkey), wide(name));
    let mut key = HKEY::default();
    // SAFETY: the names are NUL-terminated and outlive the calls; `key` is a valid out pointer; the handle is closed below.
    unsafe {
        let status = RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE | KEY_WOW64_64KEY,
            None,
            &raw mut key,
            None,
        );
        if status != ERROR_SUCCESS {
            return Err(status_error("RegCreateKeyExW", status));
        }
        let status = RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&reg_sz_bytes(value)));
        let _ = RegCloseKey(key);
        if status != ERROR_SUCCESS {
            return Err(status_error("RegSetValueExW", status));
        }
    }
    Ok(())
}

fn get_string(subkey: &str, name: &str) -> Option<String> {
    let (subkey, name) = (wide(subkey), wide(name));
    let mut size = 0_u32;
    // SAFETY: the first call only asks for the size; the second writes at most `size` bytes into a buffer of that many bytes;
    // every pointer is valid for its call.
    unsafe {
        let probe = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ | windows::Win32::System::Registry::RRF_SUBKEY_WOW6464KEY,
            None,
            None,
            Some(&raw mut size),
        );
        if (probe != ERROR_SUCCESS && probe != ERROR_MORE_DATA) || size == 0 {
            return None;
        }
        let mut buffer = vec![0_u16; (size as usize).div_ceil(2)];
        let mut bytes = u32::try_from(buffer.len() * 2).ok()?;
        let read = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ | windows::Win32::System::Registry::RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut bytes),
        );
        if read != ERROR_SUCCESS {
            return None;
        }
        let units = (bytes as usize / 2).min(buffer.len());
        let end = buffer[..units].iter().position(|unit| *unit == 0).unwrap_or(units);
        Some(String::from_utf16_lossy(&buffer[..end]))
    }
}

fn key_exists(subkey: &str) -> bool {
    let subkey = wide(subkey);
    let mut key = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated; `key` is a valid out pointer; a handle that opened is closed right away.
    unsafe {
        let status = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_READ | KEY_WOW64_64KEY,
            &raw mut key,
        );
        if status == ERROR_SUCCESS {
            let _ = RegCloseKey(key);
        }
        status == ERROR_SUCCESS
    }
}

/// Deletes the key and everything below it in the 64-bit view; a key that is not there is success.
fn delete_tree(subkey: &str) -> Result<(), LockError> {
    let name = wide(subkey);
    let mut key = HKEY::default();
    // SAFETY: `name` is NUL-terminated and outlives the calls; `key` is a valid out pointer and is closed before the key itself
    // is deleted.
    unsafe {
        let opened = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(name.as_ptr()),
            None,
            KEY_WOW64_64KEY
                | KEY_ENUMERATE_SUB_KEYS
                | KEY_QUERY_VALUE
                | KEY_SET_VALUE
                | windows::Win32::System::Registry::KEY_READ,
            &raw mut key,
        );
        if opened == ERROR_FILE_NOT_FOUND || opened == windows::Win32::Foundation::ERROR_PATH_NOT_FOUND {
            return Ok(());
        }
        if opened != ERROR_SUCCESS {
            return Err(status_error("RegOpenKeyExW", opened));
        }
        let tree = RegDeleteTreeW(key, PCWSTR::null());
        let _ = RegCloseKey(key);
        if tree != ERROR_SUCCESS {
            return Err(status_error("RegDeleteTreeW", tree));
        }
        let deleted = RegDeleteKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(name.as_ptr()), KEY_WOW64_64KEY.0, None);
        if deleted != ERROR_SUCCESS && deleted != ERROR_FILE_NOT_FOUND {
            return Err(status_error("RegDeleteKeyExW", deleted));
        }
    }
    Ok(())
}

fn read_entry() -> Option<ProviderEntry> {
    let inproc = inproc_key();
    let dll = get_string(&inproc, "");
    let listed = key_exists(&provider_list_key());
    if dll.is_none() && !listed {
        return None;
    }
    Some(ProviderEntry {
        threading_model: get_string(&inproc, "ThreadingModel"),
        dll,
        listed,
    })
}

/// See [`crate::lock_screen::provider_registered`]: read only.
pub(crate) fn provider_registered() -> bool {
    read_entry().is_some_and(|entry| entry.listed && entry.dll.is_some())
}

/// Whether the lock screen is installed: any key of the provider exists or its install folder does. Read only and needs no
/// elevation, so the uninstaller asks for its prompt only when something is there (05-113).
pub(crate) fn lock_screen_installed() -> bool {
    read_entry().is_some()
        || folder_path(&FOLDERID_ProgramFiles)
            .is_some_and(|program_files| fs::symlink_metadata(install_folder(&program_files)).is_ok())
}

/// The `%ProgramFiles%` folder, where the lock screen installs (read only).
pub(crate) fn program_files_dir() -> Option<PathBuf> {
    folder_path(&FOLDERID_ProgramFiles)
}

/// Whether this process can serve LogonUI a DLL of its own width: it is not a WOW64 process (an x86 package on 64-bit Windows
/// cannot, D-002). Unknown counts as not live.
pub(crate) fn lock_screen_live() -> bool {
    !is_wow64_process()
}

/// The update build revision (`UBR`) of this Windows, read only from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`; 0 when
/// the value cannot be read.
pub(crate) fn windows_ubr() -> u32 {
    let subkey = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let name = wide("UBR");
    let mut value = 0_u32;
    let mut size = 4_u32;
    // SAFETY: both names are NUL-terminated and outlive the call; `value` is a valid four-byte buffer and `size` says so.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(name.as_ptr()),
            windows::Win32::System::Registry::RRF_RT_REG_DWORD
                | windows::Win32::System::Registry::RRF_SUBKEY_WOW6464KEY,
            None,
            Some((&raw mut value).cast::<c_void>()),
            Some(&raw mut size),
        )
    };
    if status == ERROR_SUCCESS { value } else { 0 }
}

/// The id of the session this process runs in; 0 when it cannot be told.
pub(crate) fn current_session_id() -> u32 {
    let mut session = 0_u32;
    // SAFETY: `session` is a valid out pointer.
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &raw mut session) };
    session
}

// ---------------------------------------------------------------------------------------------------------------------
// The medium pipe.

/// How the helper opens the pipe: for identification only, so the user-owned server can never impersonate the elevated client
/// (T-05-313).
const CLIENT_OPEN_FLAGS: FILE_FLAGS_AND_ATTRIBUTES =
    FILE_FLAGS_AND_ATTRIBUTES(FILE_FLAG_OVERLAPPED.0 | SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0);

/// One chunk of the transfer.
const CHUNK: usize = 64 * 1024;

/// How an overlapped call ended.
enum IoEnd {
    Done(u32),
    Broken,
    Timeout,
    Cancelled,
    Failed(i32),
}

/// Starts an overlapped call with `start` and waits for it: until it completes, `idle_ms` pass, or `cancel` is set (checked every
/// 100 ms). A call that did not finish is cancelled and waited for, so the buffer is never written after this returns.
fn overlapped(
    handle: HANDLE,
    event: HANDLE,
    idle_ms: u32,
    cancel: Option<&AtomicBool>,
    start: impl FnOnce(*mut OVERLAPPED, *mut u32) -> windows::core::Result<()>,
) -> IoEnd {
    let mut operation = OVERLAPPED {
        hEvent: event,
        ..OVERLAPPED::default()
    };
    let mut done = 0_u32;
    // SAFETY: `event` is a valid event handle owned by the caller.
    let _ = unsafe { ResetEvent(event) };
    match start(&raw mut operation, &raw mut done) {
        Ok(()) => return IoEnd::Done(done),
        Err(error) if error.code() == windows::core::HRESULT::from_win32(ERROR_IO_PENDING.0) => {}
        Err(error) if is_broken(&error) => return IoEnd::Broken,
        Err(error) => return IoEnd::Failed(error.code().0),
    }
    let started = Instant::now();
    let stop = loop {
        // SAFETY: `event` is a valid event handle.
        if unsafe { WaitForSingleObject(event, 100) } == WAIT_OBJECT_0 {
            break None;
        }
        if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            break Some(IoEnd::Cancelled);
        }
        if started.elapsed() >= Duration::from_millis(u64::from(idle_ms)) {
            break Some(IoEnd::Timeout);
        }
    };
    if let Some(end) = stop {
        // SAFETY: `operation` is the pending operation of `handle`; after the cancel it is waited for, so it is no longer in use
        // when this function returns.
        unsafe {
            let _ = CancelIoEx(handle, Some(&raw const operation));
            let _ = GetOverlappedResult(handle, &raw const operation, &raw mut done, true);
        }
        return end;
    }
    // SAFETY: the operation completed (the event is signalled); `operation` and `done` are valid.
    match unsafe { GetOverlappedResult(handle, &raw const operation, &raw mut done, false) } {
        Ok(()) => IoEnd::Done(done),
        Err(error) if is_broken(&error) => IoEnd::Broken,
        Err(error) => IoEnd::Failed(error.code().0),
    }
}

fn is_broken(error: &windows::core::Error) -> bool {
    [ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_PIPE_NOT_CONNECTED]
        .iter()
        .any(|code| error.code() == windows::core::HRESULT::from_win32(code.0))
}

fn new_event() -> Result<Handle, LockError> {
    // SAFETY: a manual-reset, unnamed event with default security.
    unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map(Handle)
        .map_err(|error| lock_error("CreateEventW", &error))
}

fn process_image(pid: u32) -> Option<PathBuf> {
    // SAFETY: only the limited query right is asked for, which a process of the same user may hold on an elevated one; the
    // handle is closed by the guard.
    let process = Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    let mut buffer = vec![0_u16; 1024];
    let mut size = buffer.len() as u32;
    // SAFETY: `buffer` holds `size` UTF-16 units and `size` is a valid in/out pointer.
    unsafe {
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &raw mut size).ok()?;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..size as usize])))
}

/// Two executable paths name the same file: compared after resolving, without letter case.
fn same_image(a: &Path, b: &Path) -> bool {
    let plain = |path: &Path| {
        let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let text = resolved.to_string_lossy().into_owned();
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_lowercase()
    };
    plain(a) == plain(b)
}

/// The DACL of the pipe: the user, Administrators and SYSTEM (an elevated client of the same user or of an administrator).
fn pipe_attributes() -> Result<(SECURITY_ATTRIBUTES, PSECURITY_DESCRIPTOR), PlatformError> {
    let user = current_user_sid()?;
    let sddl = wide(&format!("D:(A;;GA;;;{user})(A;;GA;;;BA)(A;;GA;;;SY)"));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is NUL-terminated and outlives the call; `descriptor` is a valid out pointer; the caller frees it once.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &raw mut descriptor,
            None,
        )
    }
    .map_err(|error| PlatformError::Os {
        context: "the pipe's security descriptor",
        code: error.code().0,
    })?;
    Ok((
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        },
        descriptor,
    ))
}

/// See [`crate::lock_screen::serve_medium`].
pub(crate) fn serve_medium(
    server: &MediumServer,
    cancel: &AtomicBool,
    on_connected: &mut dyn FnMut(),
) -> Result<ServeOutcome, PlatformError> {
    serve_with_probe(server, cancel, on_connected, &mut |_| {})
}

fn os_failure(context: &'static str, code: i32) -> PlatformError {
    PlatformError::Os { context, code }
}

/// [`serve_medium`] with a probe that sees the connected pipe (the tests check what the client allowed).
fn serve_with_probe(
    server: &MediumServer,
    cancel: &AtomicBool,
    on_connected: &mut dyn FnMut(),
    probe: &mut dyn FnMut(HANDLE),
) -> Result<ServeOutcome, PlatformError> {
    let frame = encode_header(&server.header).map_err(|error| PlatformError::Failed {
        context: "the medium header",
        message: error.to_string(),
    })?;
    let mut source = File::open(&server.source).map_err(|error| PlatformError::Failed {
        context: "opening the medium",
        message: error.to_string(),
    })?;
    let length = source.metadata().map_err(|error| PlatformError::Failed {
        context: "reading the medium's size",
        message: error.to_string(),
    })?;
    if length.len() != server.header.size {
        return Err(PlatformError::Failed {
            context: "the medium",
            message: "its size is not the header's".to_owned(),
        });
    }
    let (attributes, descriptor) = pipe_attributes()?;
    let name = wide(&server.pipe);
    // SAFETY: `name` is NUL-terminated; `attributes` points at a descriptor that stays allocated until after the call. First
    // instance only: a squatter that owns the name makes the call fail, never succeed.
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(
                PIPE_ACCESS_OUTBOUND.0 | FILE_FLAG_OVERLAPPED.0 | FILE_FLAG_FIRST_PIPE_INSTANCE.0,
            ),
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            CHUNK as u32,
            CHUNK as u32,
            0,
            Some(&raw const attributes),
        )
    };
    // SAFETY: the descriptor was allocated by the conversion call and is freed once; the pipe copied what it needs.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    if pipe == INVALID_HANDLE_VALUE {
        return Err(os_failure(
            "CreateNamedPipeW",
            windows::core::Error::from_thread().code().0,
        ));
    }
    let pipe = Handle(pipe);
    let event = new_event().map_err(|error| os_failure(error.context, error.code))?;
    // Wait for the helper: until it connects or the caller stops the wait.
    let connected = overlapped(pipe.0, event.0, u32::MAX, Some(cancel), |operation, _| {
        // SAFETY: `operation` points at the OVERLAPPED that `overlapped` keeps alive until the call is complete or cancelled.
        match unsafe { ConnectNamedPipe(pipe.0, Some(operation)) } {
            Err(error) if error.code() == windows::core::HRESULT::from_win32(ERROR_PIPE_CONNECTED.0) => Ok(()),
            other => other,
        }
    });
    match connected {
        IoEnd::Done(_) => {}
        IoEnd::Cancelled => return Ok(ServeOutcome::Cancelled),
        IoEnd::Timeout | IoEnd::Broken => return Err(os_failure("ConnectNamedPipe", 0)),
        IoEnd::Failed(code) => return Err(os_failure("ConnectNamedPipe", code)),
    }
    let mut pid = 0_u32;
    // SAFETY: `pipe` is a connected server end and `pid` a valid out pointer.
    unsafe { GetNamedPipeClientProcessId(pipe.0, &raw mut pid) }
        .map_err(|error| os_failure("GetNamedPipeClientProcessId", error.code().0))?;
    if !process_image(pid).is_some_and(|image| same_image(&image, &server.expected_client)) {
        // SAFETY: `pipe` is a connected server end.
        let _ = unsafe { DisconnectNamedPipe(pipe.0) };
        return Ok(ServeOutcome::ClientRefused);
    }
    probe(pipe.0);
    on_connected();
    let write = |bytes: &[u8]| -> Result<(), PlatformError> {
        match overlapped(pipe.0, event.0, PIPE_IDLE_MS, Some(cancel), |operation, done| {
            // SAFETY: `bytes` outlives the call; `overlapped` keeps `operation` and `done` alive until it is complete or
            // cancelled.
            unsafe { WriteFile(pipe.0, Some(bytes), Some(done), Some(operation)) }
        }) {
            IoEnd::Done(written) if written as usize == bytes.len() => Ok(()),
            IoEnd::Done(_) | IoEnd::Broken => Err(os_failure("WriteFile", ERROR_BROKEN_PIPE.0 as i32)),
            IoEnd::Timeout | IoEnd::Cancelled => Err(os_failure("WriteFile", 0)),
            IoEnd::Failed(code) => Err(os_failure("WriteFile", code)),
        }
    };
    write(&frame)?;
    let mut buffer = vec![0_u8; CHUNK];
    let mut sent = 0_u64;
    while sent < server.header.size {
        let want = usize::try_from((server.header.size - sent).min(CHUNK as u64)).unwrap_or(CHUNK);
        source
            .read_exact(&mut buffer[..want])
            .map_err(|error| PlatformError::Failed {
                context: "reading the medium",
                message: error.to_string(),
            })?;
        write(&buffer[..want])?;
        sent += want as u64;
    }
    // SAFETY: `pipe` is a connected server end; the flush returns once the helper has read what was written, or fails when it ended.
    let _ = unsafe { FlushFileBuffers(pipe.0) };
    Ok(ServeOutcome::Sent { bytes: sent })
}

fn read_into(handle: &Handle, event: &Handle, buffer: &mut [u8]) -> Result<usize, MediumError> {
    match overlapped(handle.0, event.0, PIPE_IDLE_MS, None, |operation, done| {
        // SAFETY: `buffer` outlives the call; `overlapped` keeps `operation` and `done` alive until it is complete or cancelled.
        unsafe { ReadFile(handle.0, Some(buffer), Some(done), Some(operation)) }
    }) {
        IoEnd::Done(read) => Ok(read as usize),
        IoEnd::Broken => Ok(0),
        IoEnd::Timeout => Err(MediumError::TimedOut),
        IoEnd::Cancelled => Err(MediumError::TimedOut),
        IoEnd::Failed(code) => Err(MediumError::Io(LockError {
            context: "ReadFile",
            code,
        })),
    }
}

/// Reads exactly `buffer.len()` bytes; a pipe that ends first is a short read.
fn read_exact(handle: &Handle, event: &Handle, buffer: &mut [u8]) -> Result<bool, MediumError> {
    let mut filled = 0;
    while filled < buffer.len() {
        let read = read_into(handle, event, &mut buffer[filled..])?;
        if read == 0 {
            return Ok(false);
        }
        filled += read;
    }
    Ok(true)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// See [`crate::lock_screen::receive_medium`].
pub(crate) fn receive_medium(dest: &Path, session: u32) -> Result<Received, MediumError> {
    receive_from(&pipe_name(session), dest, PIPE_IDLE_MS)
}

/// Opens `pipe` for identification only, waiting up to `wait_ms` for the server to exist.
fn open_client(pipe: &str, wait_ms: u32) -> Result<Handle, MediumError> {
    let name = wide(pipe);
    let started = Instant::now();
    loop {
        // SAFETY: `name` is NUL-terminated and outlives the call. SECURITY_SQOS_PRESENT with SECURITY_IDENTIFICATION lets the
        // server see who connected and never act as this process.
        let opened = unsafe {
            CreateFileW(
                PCWSTR(name.as_ptr()),
                FILE_GENERIC_READ.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                CLIENT_OPEN_FLAGS,
                None,
            )
        };
        match opened {
            Ok(handle) => return Ok(Handle(handle)),
            Err(error)
                if [ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY]
                    .iter()
                    .any(|code| error.code() == windows::core::HRESULT::from_win32(code.0)) =>
            {
                if started.elapsed() >= Duration::from_millis(u64::from(wait_ms)) {
                    return Err(MediumError::TimedOut);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                return Err(MediumError::Io(LockError {
                    context: "opening the medium pipe",
                    code: error.code().0,
                }));
            }
        }
    }
}

/// The receiving end: [`receive_medium`] on a named pipe (the tests use their own name).
fn receive_from(pipe: &str, dest: &Path, idle_ms: u32) -> Result<Received, MediumError> {
    let handle = open_client(pipe, idle_ms)?;
    let event = new_event().map_err(MediumError::Io)?;
    let result = receive_body(&handle, &event, dest);
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}

fn receive_body(handle: &Handle, event: &Handle, dest: &Path) -> Result<Received, MediumError> {
    let short = |got: u64, declared: u64| MediumError::SizeMismatch { declared, got };
    let mut frame = vec![0_u8; 8];
    if !read_exact(handle, event, &mut frame)? {
        return Err(short(0, 0));
    }
    let length = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize;
    // A length over the cap is refused by the decoder below; never allocate for it first.
    if length <= sucrose_core::lock_screen::MAX_HEADER_BYTES {
        frame.resize(8 + length, 0);
        if !read_exact(handle, event, &mut frame[8..])? {
            return Err(short(0, 0));
        }
    }
    let (header, _) = decode_header(&frame).map_err(MediumError::Header)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(dest)
        .map_err(|error| MediumError::Io(io_error("opening the medium file", &error)))?;
    let mut digest = Sha256::new();
    let mut head = Vec::with_capacity(64);
    let mut buffer = vec![0_u8; CHUNK];
    let mut total = 0_u64;
    while total < header.size {
        let want = usize::try_from((header.size - total).min(CHUNK as u64)).unwrap_or(CHUNK);
        let read = read_into(handle, event, &mut buffer[..want])?;
        if read == 0 {
            return Err(short(total, header.size));
        }
        digest.update(&buffer[..read]);
        if head.len() < 64 {
            head.extend_from_slice(&buffer[..read.min(64 - head.len())]);
        }
        file.write_all(&buffer[..read])
            .map_err(|error| MediumError::Io(io_error("writing the medium file", &error)))?;
        total += read as u64;
    }
    file.sync_all()
        .map_err(|error| MediumError::Io(io_error("writing the medium file", &error)))?;
    Ok(Received {
        header,
        bytes: total,
        sha256: hex(digest.finalize().as_slice()),
        head,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use windows::Win32::{
        Security::{GetTokenInformation, RevertToSelf, TOKEN_QUERY, TokenImpersonationLevel},
        System::{
            Pipes::ImpersonateNamedPipeClient,
            Threading::{GetCurrentThread, OpenThreadToken},
        },
    };

    use sucrose_core::lock_screen::{Fit, MediumHeader, MediumKind};

    use super::*;
    use crate::lock_screen::verify_received;

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    /// A per-process scratch folder under `target/` that is removed when it drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").join(format!(
                "lock-pipe-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("a scratch folder");
            Self(root)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Waits until a server has made the pipe (a listening instance exists), at most 10 s.
    fn wait_for_pipe(pipe: &str) {
        let name = wide(pipe);
        let started = Instant::now();
        // SAFETY: `name` is NUL-terminated and outlives the call; a wait of 1 ms only asks whether an instance listens.
        while !unsafe { windows::Win32::System::Pipes::WaitNamedPipeW(PCWSTR(name.as_ptr()), 1) }.as_bool() {
            assert!(started.elapsed() < Duration::from_secs(10), "no server made the pipe");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn unique_pipe() -> String {
        format!(
            r"\\.\pipe\Sucrose.LockScreen.test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )
    }

    /// A GIF header followed by pseudo-random padding: several chunks, a real magic.
    fn gif_bytes() -> Vec<u8> {
        let mut bytes = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;".to_vec();
        let mut state = 0x9E37_79B9_u32;
        for _ in 0..200_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            bytes.push((state >> 24) as u8);
        }
        bytes
    }

    fn server_for(scratch: &Scratch, bytes: &[u8], expected: PathBuf) -> MediumServer {
        let source = scratch.0.join("source.gif");
        fs::write(&source, bytes).expect("the source");
        MediumServer {
            pipe: unique_pipe(),
            source,
            header: MediumHeader {
                kind: MediumKind::Gif,
                extension: "gif".to_owned(),
                size: bytes.len() as u64,
                sha256: hex(Sha256::digest(bytes).as_slice()),
                theme: "Theme".to_owned(),
                fit: Fit::Fill,
                muted: false,
                sync: true,
            },
            expected_client: expected,
        }
    }

    /// The impersonation level the server sees on the connected pipe (1 is identification).
    fn client_level(pipe: HANDLE) -> Option<i32> {
        // SAFETY: `pipe` is the connected server end; the impersonation is reverted before this function returns.
        unsafe {
            ImpersonateNamedPipeClient(pipe).ok()?;
            let mut token = HANDLE::default();
            let level = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &raw mut token)
                .ok()
                .and_then(|()| {
                    let mut level = 0_i32;
                    let mut returned = 0_u32;
                    let read = GetTokenInformation(
                        token,
                        TokenImpersonationLevel,
                        Some((&raw mut level).cast()),
                        size_of::<i32>() as u32,
                        &raw mut returned,
                    );
                    let _ = CloseHandle(token);
                    read.ok().map(|()| level)
                });
            let _ = RevertToSelf();
            level
        }
    }

    #[test]
    fn the_medium_crosses_a_real_pipe_with_identification_only() {
        let scratch = Scratch::new();
        let bytes = gif_bytes();
        let server = server_for(&scratch, &bytes, std::env::current_exe().expect("this test executable"));
        let pipe = server.pipe.clone();
        let dest = scratch.0.join("Medium.new");
        let cancel = AtomicBool::new(false);
        let level = std::sync::Mutex::new(None);
        let connected = std::sync::atomic::AtomicBool::new(false);

        let (outcome, received) = std::thread::scope(|scope| {
            let serving = scope.spawn(|| {
                serve_with_probe(
                    &server,
                    &cancel,
                    &mut || connected.store(true, Ordering::Release),
                    &mut |pipe| *level.lock().expect("the level") = client_level(pipe),
                )
            });
            let received = receive_from(&pipe, &dest, 30_000);
            (serving.join().expect("the server thread"), received)
        });

        assert_eq!(
            outcome,
            Ok(ServeOutcome::Sent {
                bytes: bytes.len() as u64
            })
        );
        let received = received.expect("the medium arrives");
        assert!(connected.load(Ordering::Acquire), "on_connected ran");
        assert_eq!(received.bytes, bytes.len() as u64);
        assert_eq!(received.header, server.header);
        assert_eq!(verify_received(&received), Ok(()));
        assert_eq!(fs::read(&dest).expect("the received file"), bytes);
        assert_eq!(
            *level.lock().expect("the level"),
            Some(1),
            "the client opened the pipe for identification only (SecurityIdentification)"
        );
        assert_eq!(
            CLIENT_OPEN_FLAGS.0 & SECURITY_IDENTIFICATION.0,
            SECURITY_IDENTIFICATION.0
        );
        assert_eq!(CLIENT_OPEN_FLAGS.0 & SECURITY_SQOS_PRESENT.0, SECURITY_SQOS_PRESENT.0);
    }

    #[test]
    fn a_client_that_is_not_the_expected_image_is_refused() {
        let scratch = Scratch::new();
        let bytes = gif_bytes();
        let server = server_for(&scratch, &bytes, PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        let pipe = server.pipe.clone();
        let dest = scratch.0.join("Medium.new");
        let cancel = AtomicBool::new(false);

        let (outcome, received) = std::thread::scope(|scope| {
            let serving = scope.spawn(|| serve_medium(&server, &cancel, &mut || {}));
            let received = receive_from(&pipe, &dest, 30_000);
            (serving.join().expect("the server thread"), received)
        });

        assert_eq!(outcome, Ok(ServeOutcome::ClientRefused));
        assert!(received.is_err(), "nothing arrived: {received:?}");
        assert!(!dest.exists(), "a refused transfer leaves no file");
    }

    #[test]
    fn the_server_stops_waiting_when_the_helper_has_ended() {
        let scratch = Scratch::new();
        let bytes = gif_bytes();
        let server = server_for(&scratch, &bytes, std::env::current_exe().expect("this test executable"));
        let cancel = AtomicBool::new(false);

        let outcome = std::thread::scope(|scope| {
            let serving = scope.spawn(|| serve_medium(&server, &cancel, &mut || {}));
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Release);
            serving.join().expect("the server thread")
        });

        assert_eq!(outcome, Ok(ServeOutcome::Cancelled));
    }

    #[test]
    fn a_second_server_on_the_same_name_is_refused() {
        let scratch = Scratch::new();
        let bytes = gif_bytes();
        let first = server_for(&scratch, &bytes, std::env::current_exe().expect("this test executable"));
        let second = MediumServer {
            pipe: first.pipe.clone(),
            ..first.clone()
        };
        let cancel = AtomicBool::new(false);

        let refused = std::thread::scope(|scope| {
            let serving = scope.spawn(|| serve_medium(&first, &cancel, &mut || {}));
            wait_for_pipe(&first.pipe);
            let refused = serve_medium(&second, &AtomicBool::new(false), &mut || {});
            cancel.store(true, Ordering::Release);
            let _ = serving.join();
            refused
        });

        assert!(
            refused.is_err(),
            "a squatter on the name makes the second Apply fail: {refused:?}"
        );
    }

    #[test]
    fn the_key_fingerprint_tells_keys_apart() {
        let base = key_fingerprint(b"1.2.840.113549.1.1.1", &[5, 0], &[1, 2, 3], 0);
        assert_eq!(base.len(), 64);
        assert_eq!(base, key_fingerprint(b"1.2.840.113549.1.1.1", &[5, 0], &[1, 2, 3], 0));
        assert_ne!(base, key_fingerprint(b"1.2.840.113549.1.1.1", &[5, 0], &[1, 2, 4], 0));
        assert_ne!(base, key_fingerprint(b"1.2.840.10045.2.1", &[5, 0], &[1, 2, 3], 0));
        assert_ne!(base, key_fingerprint(b"1.2.840.113549.1.1.1", &[5, 0], &[1, 2, 3], 1));
        // Moving a byte from one part to the next changes the input.
        assert_ne!(
            key_fingerprint(b"ab", b"c", &[1], 0),
            key_fingerprint(b"a", b"bc", &[1], 0)
        );
    }

    #[test]
    fn runtime_trust_reads_the_same_signer_as_the_static_check() {
        let unsigned = scratch_file("unsigned");
        let trust = RuntimeTrust::load().expect("wintrust.dll and crypt32.dll load from System32");
        let mut paths = vec![unsigned.0.clone()];
        let signed = PathBuf::from(r"C:\Windows\System32\vcruntime140.dll");
        if signed.exists() {
            paths.push(signed.clone());
        }
        for path in &paths {
            let runtime = trust.publisher(path).expect("the runtime check answers");
            let fixed = super::super::trust::authenticode_publisher(path).expect("the static check answers");
            assert_eq!(runtime, fixed, "{}", path.display());
        }
        assert_eq!(trust.publisher(&unsigned.0), Ok(None));
        if signed.exists() {
            let name = trust
                .publisher(&signed)
                .expect("answers")
                .expect("a signed file names its publisher");
            assert!(name.starts_with("Microsoft"), "{name}");
        }
    }

    struct TempFile(PathBuf);

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn scratch_file(tag: &str) -> TempFile {
        let path = std::env::temp_dir().join(format!("sucrose-lock-{tag}-{}.exe", std::process::id()));
        fs::write(&path, b"MZ this is not a signed program").expect("the test file");
        TempFile(path)
    }

    #[test]
    fn the_provider_read_is_consistent_and_read_only() {
        let registered = provider_registered();
        assert_eq!(
            registered,
            read_entry().is_some_and(|entry| entry.listed && entry.dll.is_some())
        );
        #[allow(
            clippy::print_stderr,
            reason = "the answer on this machine is part of the run's evidence"
        )]
        {
            eprintln!("provider_registered on this machine: {registered}");
        }
    }

    #[test]
    fn the_folder_rule_and_the_machine_words() {
        let scratch = Scratch::new();
        // A folder the user made is owned by the user: not trusted. A missing one is missing.
        assert_eq!(folder_state_of(&scratch.0), FolderState::Untrusted);
        assert_eq!(folder_state_of(&scratch.0.join("nothing")), FolderState::Missing);
        let program_files = folder_path(&FOLDERID_ProgramFiles).expect("the Program Files folder");
        assert_eq!(folder_state_of(&program_files), FolderState::Trusted);
        assert!(
            !is_trusted(Principal::Administrators, None, false),
            "a null DACL is never trusted"
        );
        assert!(!is_trusted(Principal::Other, Some(&[]), false));
        assert!(
            !is_trusted(Principal::System, Some(&[]), true),
            "a reparse point never is"
        );
        let writable = Ace {
            principal: Principal::Other,
            allows: true,
            mask: 0x2,
            inherit_only: false,
        };
        assert!(!is_trusted(Principal::System, Some(&[writable]), false));
        assert!(is_trusted(
            Principal::System,
            Some(&[Ace {
                inherit_only: true,
                ..writable
            }]),
            false
        ));
        assert!(os_native_machine() != 0);
    }
}

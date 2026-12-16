//! The DLL's own guard for its folder (D-17, T-05-300): before it reads its config or its medium, it checks that the folder
//! it was loaded from is the protected one the elevated helper made, not one a user could write to.
//!
//! LogonUI runs as SYSTEM, so whatever the DLL reads steers SYSTEM code. The DLL therefore trusts a folder or a file only
//! when it is no reparse point, its owner is SYSTEM, Administrators or TrustedInstaller, and no entry for any other SID
//! lets anyone write, append, delete or change the DACL or the owner ([`is_trusted`]). `%ProgramFiles%` gives its children
//! inherited TrustedInstaller full control, so a folder the helper made there passes; a DLL loaded from `target/` or from
//! any user folder does not, and stays inert. The checks on the opened handle (attributes, owner, DACL, final path) close
//! the gap between checking a path and opening it.
//!
//! The rule is a pure function over plain data; the Windows calls below only read owners, DACLs and attributes.
//!
//! Derived in part from the Round A spike (`exp/LockScreen/Sucrose.LockScreenSpike/src/trust.rs`); modified: TrustedInstaller
//! as a trusted principal, the folder itself instead of a walk up from `%ProgramData%` (D-19).

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, GetSecurityInfo, SE_FILE_OBJECT};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, GetAce, GetSidIdentifierAuthority,
    GetSidSubAuthority, GetSidSubAuthorityCount, INHERIT_ONLY_ACE, IsValidSid, IsWellKnownSid,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, WinBuiltinAdministratorsSid, WinLocalSystemSid,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, GETFINALPATHNAMEBYHANDLE_FLAGS,
    GetFinalPathNameByHandleW, VOLUME_NAME_DOS,
};
use windows::core::HSTRING;

/// Who an owner or an ACE is, as far as the rule cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Principal {
    /// `NT AUTHORITY\SYSTEM` (S-1-5-18).
    System,
    /// `BUILTIN\Administrators` (S-1-5-32-544).
    Administrators,
    /// `NT SERVICE\TrustedInstaller` (S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464), the owner of
    /// `%ProgramFiles%` and the principal with full control that its children inherit.
    TrustedInstaller,
    /// Anyone else (a user, `Users`, `CREATOR OWNER`, an unreadable entry).
    Other,
}

/// One entry of a DACL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ace {
    /// Whom it is for.
    pub principal: Principal,
    /// True for an entry that grants rights (an access-denied entry only takes rights away).
    pub allows: bool,
    /// The access mask.
    pub mask: u32,
    /// True for an inherit-only entry: it applies to children created later, not to the object itself.
    pub inherit_only: bool,
}

/// The rights that let someone change a folder or a file, what it holds, or who may: write data or add a file (0x2),
/// append data or add a folder (0x4), write extended attributes (0x10), delete a child (0x40), write attributes (0x100),
/// delete (0x1_0000), change the DACL (0x4_0000) or the owner (0x8_0000), and generic all (0x1000_0000) and generic write
/// (0x4000_0000).
pub const CHANGE_RIGHTS: u32 =
    0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;

/// The rule: true when the object is no reparse point, SYSTEM, Administrators or TrustedInstaller own it, and no entry
/// that applies to it grants anyone else a change right. `dacl` is `None` for a null DACL (everyone may do everything).
#[must_use]
pub fn is_trusted(owner: Principal, dacl: Option<&[Ace]>, is_reparse_point: bool) -> bool {
    let Some(aces) = dacl else {
        return false;
    };
    !is_reparse_point
        && owner != Principal::Other
        && aces.iter().all(|ace| {
            !ace.allows || ace.inherit_only || ace.principal != Principal::Other || ace.mask & CHANGE_RIGHTS == 0
        })
}

/// The owner and the DACL of an object, in the rule's terms.
#[derive(Debug)]
pub struct Security {
    /// The owner.
    pub owner: Principal,
    /// The entries of the DACL; `None` for a null DACL.
    pub dacl: Option<Vec<Ace>>,
}

/// ACE types (winnt.h): the two whose body is the mask and the SID, and the four that deny.
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 9;
const DENY_ACE_TYPES: [u8; 4] = [1, 6, 10, 12];

/// The sub-authorities of the TrustedInstaller SID after the NT authority.
const TRUSTED_INSTALLER_SUBAUTHORITIES: [u32; 6] = [
    80,
    956_008_885,
    3_418_522_649,
    1_831_038_044,
    1_853_292_631,
    2_271_478_464,
];

fn is_trusted_installer(sid: PSID) -> bool {
    // SAFETY: `sid` points into a security descriptor or an ACE that the caller keeps alive for these calls; every pointer
    // the SID functions return points into that SID and is checked for null before it is read.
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

/// The entries of `acl`; an entry this cannot read counts as a grant of every right to someone else.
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
        let mut entry: *mut c_void = std::ptr::null_mut();
        // SAFETY: `index` is below the ACL's entry count; GetAce writes a pointer into the same ACL.
        if unsafe { GetAce(acl, index, &mut entry) }.is_err() || entry.is_null() {
            list.push(unreadable);
            continue;
        }
        // SAFETY: every ACE starts with an ACE_HEADER; GetAce returned a pointer to one inside the live ACL.
        let header = unsafe { *(entry as *const ACE_HEADER) };
        let inherit_only = u32::from(header.AceFlags) & INHERIT_ONLY_ACE.0 != 0;
        if DENY_ACE_TYPES.contains(&header.AceType) {
            list.push(Ace {
                allows: false,
                inherit_only,
                ..unreadable
            });
        } else if header.AceType == ACCESS_ALLOWED_ACE_TYPE || header.AceType == ACCESS_ALLOWED_CALLBACK_ACE_TYPE {
            // SAFETY: both ACE types are laid out as ACCESS_ALLOWED_ACE (header, mask, then the SID at SidStart).
            let allowed = unsafe { &*(entry as *const ACCESS_ALLOWED_ACE) };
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

/// Reads the owner and the DACL out of a security descriptor the system allocated, and frees it.
fn take_security(
    status: windows::Win32::Foundation::WIN32_ERROR,
    owner: PSID,
    dacl: *mut ACL,
    descriptor: PSECURITY_DESCRIPTOR,
) -> Option<Security> {
    let security = (status == ERROR_SUCCESS).then(|| Security {
        owner: principal(owner),
        dacl: aces(dacl),
    });
    if !descriptor.is_invalid() {
        // SAFETY: the descriptor was allocated by the system for the caller, which frees it once with LocalFree; the owner
        // and DACL pointers into it are not used after this.
        unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    }
    security
}

/// The owner and DACL of the folder or file at `path` (following links); `None` when they cannot be read.
#[must_use]
pub fn security_of_path(path: &Path) -> Option<Security> {
    let name = HSTRING::from(path);
    let (mut owner, mut dacl, mut descriptor) = (
        PSID::default(),
        std::ptr::null_mut::<ACL>(),
        PSECURITY_DESCRIPTOR::default(),
    );
    // SAFETY: `name` is a NUL-terminated wide string; the out pointers are valid locals; the descriptor is freed by
    // `take_security`.
    let status = unsafe {
        GetNamedSecurityInfoW(
            &name,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut dacl),
            None,
            &mut descriptor,
        )
    };
    take_security(status, owner, dacl, descriptor)
}

fn security_of_file(file: &File) -> Option<Security> {
    let (mut owner, mut dacl, mut descriptor) = (
        PSID::default(),
        std::ptr::null_mut::<ACL>(),
        PSECURITY_DESCRIPTOR::default(),
    );
    // SAFETY: the handle belongs to `file`, which outlives the call and was opened with READ_CONTROL (part of both generic
    // read and the append access); the out pointers are valid locals; the descriptor is freed by `take_security`.
    let status = unsafe {
        GetSecurityInfo(
            HANDLE(file.as_raw_handle()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut dacl),
            None,
            Some(&mut descriptor),
        )
    };
    take_security(status, owner, dacl, descriptor)
}

/// True when `path` itself is a junction or a symbolic link (or another reparse point).
#[must_use]
pub fn is_reparse_point(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0)
}

/// The rule applied to the existing folder `path` itself (no walk up to its parents: `%ProgramFiles%` is protected by the
/// system); false when it is missing, a reparse point or unreadable.
#[must_use]
pub fn folder_is_trusted(path: &Path) -> bool {
    path.is_dir()
        && !is_reparse_point(path)
        && security_of_path(path).is_some_and(|security| is_trusted(security.owner, security.dacl.as_deref(), false))
}

/// The path of the object behind `file`, as the system resolved it (no `\\?\` prefix).
fn final_path(file: &File) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    // SAFETY: the handle belongs to `file`, which outlives the call; the buffer is valid for writes of its length.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            HANDLE(file.as_raw_handle()),
            &mut buffer,
            GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0),
        )
    } as usize;
    if length == 0 || length >= buffer.len() {
        return None;
    }
    let text = String::from_utf16_lossy(&buffer[..length]);
    Some(PathBuf::from(text.strip_prefix("\\\\?\\").unwrap_or(&text)))
}

/// True when the opened `file` is a plain file at `expected` that passes the rule.
fn file_is_trusted(file: &File, expected: &Path) -> bool {
    let plain = file
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0);
    plain
        && security_of_file(file).is_some_and(|security| is_trusted(security.owner, security.dacl.as_deref(), false))
        && final_path(file)
            .is_some_and(|actual| actual.to_string_lossy().to_lowercase() == expected.to_string_lossy().to_lowercase())
}

/// Opens an existing file without following a reparse point, to read it (`write` false) or to append to it (`write` true),
/// and returns it only when the opened handle's owner, DACL, attributes and final path pass the rule. Never creates
/// anything.
#[must_use]
pub fn open_trusted_existing(path: &Path, write: bool) -> Option<File> {
    let file = OpenOptions::new()
        .read(!write)
        .append(write)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    file_is_trusted(&file, path).then_some(file)
}

/// Opens an existing file to replace its content in place (read and write, no truncation yet, no reparse point followed) and
/// returns it only when the opened handle passes the rule; the caller then truncates and writes. Never creates anything,
/// and never truncates a file before it is known to be the right one.
#[must_use]
pub fn open_trusted_existing_for_replace(path: &Path) -> Option<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    file_is_trusted(&file, path).then_some(file)
}

/// How the DLL opens one of its own files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    /// To read.
    Read,
    /// To append to.
    Append,
    /// To replace the content in place.
    Replace,
}

/// The trust check the DLL's record and config code goes through, so a test can use a folder of its own while the
/// production code keeps the unchanged protected-folder rule.
pub trait Trust {
    /// True when `folder` is a protected folder.
    fn folder_is_trusted(&self, folder: &Path) -> bool;
    /// Opens an existing file the way `how` says and returns it only when it is trusted; never creates anything.
    fn open_existing(&self, path: &Path, how: Open) -> Option<File>;
    /// Creates a new file at `path` (it must not exist) in a protected folder and opens it to write; never replaces or
    /// follows anything that is already there.
    fn create_new(&self, path: &Path) -> Option<File>;
}

/// The production check: [`folder_is_trusted`] and the opens of this module, unchanged.
#[derive(Debug, Clone, Copy)]
pub struct Protected;

/// The one production [`Protected`] value.
pub const PROTECTED: Protected = Protected;

impl Trust for Protected {
    fn folder_is_trusted(&self, folder: &Path) -> bool {
        folder_is_trusted(folder)
    }

    fn open_existing(&self, path: &Path, how: Open) -> Option<File> {
        match how {
            Open::Read => open_trusted_existing(path, false),
            Open::Append => open_trusted_existing(path, true),
            Open::Replace => open_trusted_existing_for_replace(path),
        }
    }

    fn create_new(&self, path: &Path) -> Option<File> {
        if !path.parent().is_some_and(folder_is_trusted) {
            return None;
        }
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
            .ok()
    }
}

/// A stand-in for tests: trusts one folder (the test's own temporary folder) and the files below it, and opens them as
/// asked without creating anything. It exists only in test builds; [`folder_is_trusted`] is never weakened.
#[cfg(test)]
#[derive(Debug, Clone)]
pub struct TestOwnFolder {
    folder: PathBuf,
}

#[cfg(test)]
impl TestOwnFolder {
    /// Trusts `folder` only.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }
}

#[cfg(test)]
impl Trust for TestOwnFolder {
    fn folder_is_trusted(&self, folder: &Path) -> bool {
        folder == self.folder
    }

    fn open_existing(&self, path: &Path, how: Open) -> Option<File> {
        if !path.starts_with(&self.folder) {
            return None;
        }
        let mut options = OpenOptions::new();
        match how {
            Open::Read => options.read(true),
            Open::Append => options.append(true),
            Open::Replace => options.read(true).write(true),
        };
        options.open(path).ok()
    }

    fn create_new(&self, path: &Path) -> Option<File> {
        if !path.starts_with(&self.folder) {
            return None;
        }
        OpenOptions::new().write(true).create_new(true).open(path).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: u32 = 0x1F_01FF;
    const READ_EXECUTE: u32 = 0x12_00A9;

    fn allow(principal: Principal, mask: u32) -> Ace {
        Ace {
            principal,
            allows: true,
            mask,
            inherit_only: false,
        }
    }

    /// What a folder made under `%ProgramFiles%` inherits: TrustedInstaller, SYSTEM and Administrators full control, Users
    /// and the application packages read and execute, and CREATOR OWNER full control for children only.
    fn program_files_inheritance() -> Vec<Ace> {
        vec![
            allow(Principal::TrustedInstaller, FULL),
            allow(Principal::System, FULL),
            allow(Principal::Administrators, FULL),
            allow(Principal::Other, READ_EXECUTE),
            allow(Principal::Other, READ_EXECUTE),
            Ace {
                inherit_only: true,
                ..allow(Principal::Other, 0x1000_0000)
            },
        ]
    }

    #[test]
    fn program_files_inheritance_is_trusted_and_a_user_owned_folder_is_not() {
        let aces = program_files_inheritance();
        for owner in [
            Principal::Administrators,
            Principal::System,
            Principal::TrustedInstaller,
        ] {
            assert!(is_trusted(owner, Some(&aces), false), "{owner:?}");
        }
        assert!(
            !is_trusted(Principal::Other, Some(&aces), false),
            "a folder a standard user made is owned by that user"
        );
        // %ProgramData%\Sucrose as a user's process left it: the user with full control, Users may add files and folders.
        let mut user_writable = aces.clone();
        user_writable.push(allow(Principal::Other, 0x2 | 0x4 | 0x10 | 0x100));
        assert!(
            !is_trusted(Principal::Administrators, Some(&user_writable), false),
            "an admin owner does not help while Users may write"
        );
        for bit in (0..32)
            .map(|shift| 1u32 << shift)
            .filter(|bit| CHANGE_RIGHTS & bit != 0)
        {
            let mut one = aces.clone();
            one.push(allow(Principal::Other, bit));
            assert!(
                !is_trusted(Principal::TrustedInstaller, Some(&one), false),
                "right {bit:#x}"
            );
        }
        // Deny entries and inherit-only entries are not grants.
        let mut denied = aces;
        denied.push(Ace {
            allows: false,
            ..allow(Principal::Other, FULL)
        });
        assert!(is_trusted(Principal::TrustedInstaller, Some(&denied), false));
    }

    #[test]
    fn a_reparse_point_or_a_null_dacl_is_refused() {
        assert!(
            !is_trusted(Principal::Administrators, Some(&program_files_inheritance()), true),
            "a junction in its place"
        );
        assert!(
            !is_trusted(Principal::Administrators, None, false),
            "a null DACL lets everyone write"
        );
    }

    #[test]
    fn the_real_program_files_folder_is_trusted_and_a_scratch_folder_the_user_made_is_not() {
        // Reads ACLs only. The folder of the Program Files known folder belongs to TrustedInstaller.
        let program_files = PathBuf::from(std::env::var_os("ProgramFiles").expect("the ProgramFiles variable"));
        let security = security_of_path(&program_files).expect("the ACL of Program Files is readable");
        assert_eq!(security.owner, Principal::TrustedInstaller);
        assert!(folder_is_trusted(&program_files));

        let folder = std::env::temp_dir().join(format!("sucrose-lockscreen-trust-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder in the temp folder");
        let path = folder.join("Config.json");
        std::fs::write(&path, "{}").expect("a scratch file");
        let verdict = (
            folder_is_trusted(&folder),
            open_trusted_existing(&path, false).is_none(),
        );
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(verdict, (false, true), "user-owned and user-writable");
        assert!(!folder_is_trusted(&folder), "a folder that does not exist");
    }

    #[test]
    fn the_replace_open_refuses_a_user_file_and_leaves_its_content_alone() {
        let folder = std::env::temp_dir().join(format!("sucrose-lockscreen-replace-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder in the temp folder");
        let path = folder.join("Status.json");
        std::fs::write(&path, "{\"build\":1}").expect("a scratch file");
        let refused = PROTECTED.open_existing(&path, Open::Replace).is_none()
            && PROTECTED.open_existing(&path, Open::Append).is_none()
            && PROTECTED.open_existing(&path, Open::Read).is_none();
        let content = std::fs::read_to_string(&path).expect("the scratch file");
        let missing = PROTECTED
            .open_existing(&folder.join("Nothing.json"), Open::Replace)
            .is_none();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(refused, "a file a user made is not trusted, however it is opened");
        assert_eq!(content, "{\"build\":1}", "nothing was truncated");
        assert!(missing, "and nothing is created");
    }
}

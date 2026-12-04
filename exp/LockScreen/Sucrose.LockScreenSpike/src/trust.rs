//! The DLL's own guard for its data folder (D-17, T-05-37): before it reads its config or appends to its log, it checks
//! that what it opens is still the protected folder the installer made, not one a user swapped in.
//!
//! `%ProgramData%\Sucrose` can exist before the spike and be the user's (the legacy C# app writes its `LockScreen` folder
//! there unelevated, and the creator of a folder under `%ProgramData%` gets full control of it). Whoever controls that
//! parent can rename `LockScreenSpike` away and put a folder or a junction of their own in its place; the installer cannot
//! re-protect the parent without taking the legacy folder's rights away. So the DLL trusts a folder or a file only when
//! it is no reparse point, its owner is SYSTEM or Administrators, and no ACE for any other SID grants a right that changes
//! it ([`is_trusted`]). A folder a standard user creates is owned by that user, and a junction is a reparse point, so
//! the DLL refuses both: it stays disarmed and writes nothing. It never creates a folder or a file either: the log file
//! is made by the installer. The checks on the opened handle (attributes, owner, DACL, final path) close the gap
//! between checking a path and opening it.
//!
//! The rule is a pure function over plain data; the Windows calls below only read owners, DACLs and attributes.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, GetSecurityInfo, SE_FILE_OBJECT};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, GetAce, INHERIT_ONLY_ACE, IsWellKnownSid,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, WinBuiltinAdministratorsSid, WinLocalSystemSid,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, GETFINALPATHNAMEBYHANDLE_FLAGS,
    GetFinalPathNameByHandleW, VOLUME_NAME_DOS,
};
use windows::core::HSTRING;

use crate::config::{self, SpikeConfig};
use crate::paths;

/// Who an owner or an ACE is, as far as the rule cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Principal {
    /// `NT AUTHORITY\SYSTEM` (S-1-5-18).
    System,
    /// `BUILTIN\Administrators` (S-1-5-32-544).
    Administrators,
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

/// The rule: true when the object is no reparse point, SYSTEM or Administrators own it, and no entry that applies to it
/// grants anyone else a change right. `dacl` is `None` for a null DACL (everyone may do everything).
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

fn principal(sid: PSID) -> Principal {
    if sid.is_invalid() {
        return Principal::Other;
    }
    // SAFETY: `sid` points into a security descriptor or an ACE that the caller keeps alive for these calls.
    unsafe {
        if IsWellKnownSid(sid, WinLocalSystemSid).as_bool() {
            Principal::System
        } else if IsWellKnownSid(sid, WinBuiltinAdministratorsSid).as_bool() {
            Principal::Administrators
        } else {
            Principal::Other
        }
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
    // SAFETY: the handle belongs to `file`, which outlives the call and was opened with READ_CONTROL (part of both
    // generic read and the append access); the out pointers are valid locals; the descriptor is freed by `take_security`.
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

/// The rule applied to an existing folder (or file) by path; false when it is missing or unreadable.
#[must_use]
pub fn path_is_trusted(path: &Path) -> bool {
    !is_reparse_point(path)
        && security_of_path(path).is_some_and(|security| is_trusted(security.owner, security.dacl.as_deref(), false))
}

/// True when the folders from `%ProgramData%` down to `folder` are no reparse points and `folder` and every folder
/// between the data folder and it pass the rule. `folder` must be the data folder or lie inside it.
fn folders_trusted(folder: &Path) -> bool {
    let (Some(program_data), Some(data)) = (paths::program_data(), paths::data_dir()) else {
        return false;
    };
    let Ok(relative) = folder.strip_prefix(&program_data) else {
        return false;
    };
    if !folder.starts_with(&data) {
        return false;
    }
    let mut current = program_data;
    for component in relative.components() {
        current.push(component);
        if is_reparse_point(&current) || (current.starts_with(&data) && !path_is_trusted(&current)) {
            return false;
        }
    }
    true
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
#[must_use]
pub fn file_is_trusted(file: &File, expected: &Path) -> bool {
    let plain = file
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0);
    plain
        && security_of_file(file).is_some_and(|security| is_trusted(security.owner, security.dacl.as_deref(), false))
        && final_path(file)
            .is_some_and(|actual| actual.to_string_lossy().to_lowercase() == expected.to_string_lossy().to_lowercase())
}

/// Opens an existing file of the data folder to read (`append` false) or to append (`append` true), only when the
/// folders that lead to it and the file itself pass the rule. Never creates anything.
fn open_trusted(path: &Path, append: bool) -> Option<File> {
    if !folders_trusted(path.parent()?) {
        return None;
    }
    let file = OpenOptions::new()
        .read(!append)
        .append(append)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    file_is_trusted(&file, path).then_some(file)
}

/// The config, read only from the protected data folder (`None` means disarmed).
#[must_use]
pub fn load_config() -> Option<SpikeConfig> {
    config::read_from(open_trusted(&paths::config_file()?, false)?)
}

/// The log file opened for appending, only when it and the folders above it are the protected ones.
#[must_use]
pub fn open_log() -> Option<File> {
    open_trusted(&paths::log_file()?, true)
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

    /// What `spike.exe install` gives the data folder: SYSTEM and Administrators full control, Users read only.
    fn installed() -> Vec<Ace> {
        vec![
            allow(Principal::System, FULL),
            allow(Principal::Administrators, FULL),
            allow(Principal::Other, READ_EXECUTE),
        ]
    }

    #[test]
    fn the_installers_folder_owned_by_administrators_or_system_is_trusted() {
        assert!(is_trusted(Principal::Administrators, Some(&installed()), false));
        assert!(is_trusted(Principal::System, Some(&installed()), false));
    }

    #[test]
    fn a_folder_a_user_owns_is_refused_even_with_the_installers_entries() {
        // A standard user who renamed the protected folder away and made a new one owns the new one.
        assert!(!is_trusted(Principal::Other, Some(&installed()), false));
    }

    #[test]
    fn a_user_owned_parent_with_user_write_entries_is_refused() {
        // %ProgramData%\Sucrose as a user's process left it: the user with full control (from CREATOR OWNER), Users may add
        // files and folders, CREATOR OWNER inherit-only.
        let parent = vec![
            allow(Principal::System, FULL),
            allow(Principal::Administrators, FULL),
            allow(Principal::Other, FULL),
            Ace {
                inherit_only: true,
                ..allow(Principal::Other, 0x1000_0000)
            },
            allow(Principal::Other, READ_EXECUTE),
            allow(Principal::Other, 0x2 | 0x4 | 0x10 | 0x100),
        ];
        assert!(!is_trusted(Principal::Other, Some(&parent), false));
        assert!(
            !is_trusted(Principal::Administrators, Some(&parent), false),
            "an admin owner does not help while Users may write"
        );
    }

    #[test]
    fn every_change_right_for_someone_else_is_refused_and_read_rights_are_not() {
        for bit in (0..32)
            .map(|shift| 1u32 << shift)
            .filter(|bit| CHANGE_RIGHTS & bit != 0)
        {
            let mut aces = installed();
            aces.push(allow(Principal::Other, bit));
            assert!(
                !is_trusted(Principal::Administrators, Some(&aces), false),
                "right {bit:#x}"
            );
        }
        let mut aces = installed();
        aces.push(allow(Principal::Other, READ_EXECUTE));
        assert!(is_trusted(Principal::Administrators, Some(&aces), false));
    }

    #[test]
    fn a_reparse_point_or_a_null_dacl_is_refused() {
        assert!(
            !is_trusted(Principal::Administrators, Some(&installed()), true),
            "a junction in its place"
        );
        assert!(
            !is_trusted(Principal::Administrators, None, false),
            "a null DACL lets everyone write"
        );
    }

    #[test]
    fn deny_entries_and_inherit_only_entries_do_not_count_as_grants() {
        let mut aces = installed();
        aces.push(Ace {
            allows: false,
            ..allow(Principal::Other, FULL)
        });
        aces.push(Ace {
            inherit_only: true,
            ..allow(Principal::Other, FULL)
        });
        assert!(is_trusted(Principal::Administrators, Some(&aces), false));
    }

    #[test]
    fn the_real_program_data_folder_reads_as_system_and_administrators_but_is_not_trusted() {
        // Reads the ACL only. %ProgramData% lets Users create folders, which is why the spike needs its own folder.
        let program_data = paths::program_data().expect("ProgramData resolves");
        let security = security_of_path(&program_data).expect("the ACL of %ProgramData% is readable");
        let aces = security.dacl.expect("a DACL");
        assert!(aces.iter().any(|ace| ace.principal == Principal::System && ace.allows));
        assert!(
            aces.iter()
                .any(|ace| ace.principal == Principal::Administrators && ace.allows)
        );
        assert!(!path_is_trusted(&program_data));
    }

    #[test]
    fn a_folder_and_a_file_the_user_made_are_refused_and_nothing_outside_the_data_folder_is_opened() {
        let folder = std::env::temp_dir().join(format!("sucrose-spike-trust-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder in the temp folder");
        let path = folder.join("config.json");
        std::fs::write(&path, "{ \"enabled\": true, \"valid_until\": 1 }").expect("a scratch file");
        let file = File::open(&path).expect("open");
        let verdict = (
            path_is_trusted(&folder),
            file_is_trusted(&file, &path),
            open_trusted(&path, false).is_none(),
        );
        drop(file);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(
            verdict,
            (false, false, true),
            "user-owned, user-writable and outside the data folder"
        );
    }
}

//! The checks a downloaded update package must pass before anything runs (SVC-03, D-11).
//!
//! RED stub of plan 05-80: the signatures are final, the bodies come with the implementation.

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::{
    keys::{KeyRole, TrustedKey},
    signature::{Arch, SigError, UpdateSignature},
};

/// The first 7 bytes of every 7z archive: the signature header's magic and its major version.
pub const SEVEN_Z_MAGIC: [u8; 7] = [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0x00];

/// Why a signature file or a package is refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VerifyError {
    /// The signature file is not valid or not signed by a trusted key.
    #[error("the update signature is refused: {0}")]
    Signature(#[from] SigError),
    /// The signature is for another release than the one chosen.
    #[error("the signature is for release {signed}, not {expected}")]
    ReleaseMismatch {
        /// The release the file names.
        signed: String,
        /// The release that was chosen.
        expected: String,
    },
    /// The signature is for another architecture than this build's.
    #[error("the signature is for another architecture")]
    ArchMismatch,
    /// The file's name is not one of the signed assets.
    #[error("{0} is not a signed package")]
    NotSigned(String),
    /// The file's size is not the signed size.
    #[error("the package has {found} bytes, the signature says {signed}")]
    Size {
        /// The signed size.
        signed: u64,
        /// The size on disk.
        found: u64,
    },
    /// The file's SHA-256 is not the signed one.
    #[error("the SHA-256 of the package is not the signed one")]
    Digest,
    /// A `.7z` file that does not start with the 7z magic.
    #[error("the file is not a 7z archive")]
    NotSevenZip,
    /// The archive does not hold exactly the signed installer.
    #[error("the archive is refused: {0}")]
    Archive(String),
    /// The file could not be read or written.
    #[error("the package could not be read: {0}")]
    Io(String),
}

/// A package that passed [`verify_package`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// The file that runs: the `.exe`, or the one extracted from the `.7z` next to it.
    pub installer: PathBuf,
    /// The SHA-256 of that file as the signature names it.
    pub sha256: String,
}

/// Checks the bytes of a `.sig` file before any package byte is requested.
///
/// # Errors
///
/// A [`VerifyError`] that says which check refused it.
pub fn check_signature(
    bytes: &[u8],
    keys: &[TrustedKey],
    release: &str,
    arch: Arch,
) -> Result<(UpdateSignature, KeyRole), VerifyError> {
    let _ = (bytes, keys, release, arch);
    Err(VerifyError::Io("not implemented".to_owned()))
}

/// Checks a downloaded package against the signature that was already accepted.
///
/// # Errors
///
/// A [`VerifyError`] that says which check refused it.
pub fn verify_package(signature: &UpdateSignature, path: &Path) -> Result<Verified, VerifyError> {
    let _ = (signature, path);
    Err(VerifyError::Io("not implemented".to_owned()))
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicU32, Ordering},
    };

    use sha2::{Digest, Sha256};

    use super::*;
    use crate::{
        hex_lower,
        keys::{TEST_KEYS, test_seed},
        signature::{SignedAsset, sign},
    };

    const RELEASE: &str = "26.12.1.1";
    const EXE: &str = "Sucrose_Bundle_.NET_Framework_4.8_x64_26.12.1.1.exe";
    const SEVEN_Z: &str = "Sucrose_Bundle_.NET_Framework_4.8_x64_26.12.1.1.7z";

    /// A per-process scratch folder, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "sucrose-update-verify-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("the scratch folder can be created");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn digest(bytes: &[u8]) -> String {
        hex_lower(Sha256::digest(bytes).as_slice())
    }

    fn asset(name: &str, bytes: &[u8]) -> SignedAsset {
        SignedAsset {
            name: name.to_owned(),
            size: bytes.len() as u64,
            sha256: digest(bytes),
        }
    }

    fn signed(assets: Vec<SignedAsset>) -> UpdateSignature {
        sign(&test_seed(KeyRole::Active), RELEASE, Arch::X64, assets)
    }

    fn exe_bytes() -> Vec<u8> {
        (0..2_000_u32).map(|index| (index % 253) as u8).collect()
    }

    /// A 7z archive that holds the given files (name, bytes), made by the library itself.
    fn seven_z(folder: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let source = folder.join("source");
        fs::create_dir_all(&source).expect("the source folder");
        for (name, bytes) in files {
            fs::write(source.join(name), bytes).expect("a file for the archive");
        }
        let archive = folder.join(SEVEN_Z);
        sevenz_rust2::compress_to_path(&source, &archive).expect("the fixture archive");
        archive
    }

    #[test]
    fn a_test_signed_exe_verifies() {
        let scratch = Scratch::new();
        let bytes = exe_bytes();
        let signature = signed(vec![asset(EXE, &bytes)]);
        let (parsed, role) = check_signature(signature.to_json().as_bytes(), &*TEST_KEYS, RELEASE, Arch::X64)
            .expect("the signature is accepted");
        assert_eq!(role, KeyRole::Active);
        let path = scratch.0.join(EXE);
        fs::write(&path, &bytes).expect("the package");

        let verified = verify_package(&parsed, &path).expect("a package of exactly the signed size and digest passes");

        assert_eq!(verified.installer, path);
        assert_eq!(verified.sha256, digest(&bytes));
    }

    #[test]
    fn one_changed_byte_fails_on_the_digest() {
        let scratch = Scratch::new();
        let mut bytes = exe_bytes();
        let signature = signed(vec![asset(EXE, &bytes)]);
        bytes[700] ^= 1;
        let path = scratch.0.join(EXE);
        fs::write(&path, &bytes).expect("the package");

        assert_eq!(verify_package(&signature, &path), Err(VerifyError::Digest));
    }

    #[test]
    fn a_size_one_byte_off_fails() {
        let scratch = Scratch::new();
        let bytes = exe_bytes();
        let signature = signed(vec![asset(EXE, &bytes)]);
        let path = scratch.0.join(EXE);

        let mut longer = bytes.clone();
        longer.push(0);
        fs::write(&path, &longer).expect("a package one byte longer");
        assert_eq!(
            verify_package(&signature, &path),
            Err(VerifyError::Size {
                signed: 2_000,
                found: 2_001
            })
        );

        fs::write(&path, &bytes[..1_999]).expect("a package one byte shorter");
        assert_eq!(
            verify_package(&signature, &path),
            Err(VerifyError::Size {
                signed: 2_000,
                found: 1_999
            })
        );

        let other = scratch.0.join("Sucrose_Bundle_other.exe");
        fs::write(&other, &bytes).expect("a package with an unsigned name");
        assert!(matches!(verify_package(&signature, &other), Err(VerifyError::NotSigned(_))));
    }

    #[test]
    fn a_7z_without_the_magic_is_refused() {
        let scratch = Scratch::new();
        let bytes = b"this is plain text with the right size and digest".to_vec();
        let signature = signed(vec![asset(SEVEN_Z, &bytes), asset(EXE, &exe_bytes())]);
        let path = scratch.0.join(SEVEN_Z);
        fs::write(&path, &bytes).expect("the package");

        assert_eq!(verify_package(&signature, &path), Err(VerifyError::NotSevenZip));
    }

    #[test]
    fn the_exe_inside_the_7z_must_be_the_signed_exe() {
        let scratch = Scratch::new();
        let bytes = exe_bytes();
        let archive = seven_z(&scratch.0, &[(EXE, &bytes)]);
        let packed = fs::read(&archive).expect("the archive");
        assert_eq!(packed[..7], SEVEN_Z_MAGIC);

        let signature = signed(vec![asset(SEVEN_Z, &packed), asset(EXE, &bytes)]);
        let verified = verify_package(&signature, &archive).expect("the signed exe inside the archive passes");
        assert_eq!(verified.installer, scratch.0.join(EXE));
        assert_eq!(fs::read(&verified.installer).expect("the extracted exe"), bytes);
        fs::remove_file(&verified.installer).expect("clean up");

        // The archive is the signed one but the exe inside is not the signed exe.
        let mut other = bytes.clone();
        other[10] ^= 1;
        let signature = signed(vec![asset(SEVEN_Z, &packed), asset(EXE, &other)]);
        assert_eq!(verify_package(&signature, &archive), Err(VerifyError::Digest));
        assert!(!scratch.0.join(EXE).exists(), "a refused exe is not left behind");

        // A signature that names no exe for the archive.
        let signature = signed(vec![asset(SEVEN_Z, &packed)]);
        assert!(matches!(verify_package(&signature, &archive), Err(VerifyError::Archive(_))));
    }

    #[test]
    fn an_archive_with_another_entry_or_two_entries_is_refused() {
        let scratch = Scratch::new();
        let bytes = exe_bytes();
        for files in [
            vec![("Other.exe", bytes.as_slice())],
            vec![(EXE, bytes.as_slice()), ("Extra.txt", b"x".as_slice())],
        ] {
            let folder = Scratch::new();
            let archive = seven_z(&folder.0, &files);
            let packed = fs::read(&archive).expect("the archive");
            let signature = signed(vec![asset(SEVEN_Z, &packed), asset(EXE, &bytes)]);
            assert!(
                matches!(verify_package(&signature, &archive), Err(VerifyError::Archive(_))),
                "{files:?}"
            );
            assert!(!folder.0.join(EXE).exists());
        }
        drop(scratch);
    }

    #[test]
    fn another_release_or_architecture_is_refused() {
        let bytes = exe_bytes();
        let file = signed(vec![asset(EXE, &bytes)]).to_json();

        assert!(matches!(
            check_signature(file.as_bytes(), &*TEST_KEYS, "26.12.2.1", Arch::X64),
            Err(VerifyError::ReleaseMismatch { .. })
        ));
        assert_eq!(
            check_signature(file.as_bytes(), &*TEST_KEYS, RELEASE, Arch::X86).err(),
            Some(VerifyError::ArchMismatch)
        );
        assert_eq!(
            check_signature(file.as_bytes(), &[], RELEASE, Arch::X64).err(),
            Some(VerifyError::Signature(SigError::NoTrustedKey))
        );
        assert!(matches!(
            check_signature(b"not json", &*TEST_KEYS, RELEASE, Arch::X64),
            Err(VerifyError::Signature(SigError::Malformed(_)))
        ));
    }

    #[test]
    fn a_signed_size_above_one_gib_is_refused() {
        let mut big = asset(EXE, &exe_bytes());
        big.size = crate::signature::MAX_PACKAGE_BYTES + 1;
        let file = signed(vec![big]).to_json();

        assert!(matches!(
            check_signature(file.as_bytes(), &*TEST_KEYS, RELEASE, Arch::X64),
            Err(VerifyError::Signature(SigError::Malformed(_)))
        ));
    }
}

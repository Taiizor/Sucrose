//! The package of a Sucrose release and its overlay format (SVC-04, 05-86): stubs for the tests that come first.

use std::io::{self, Cursor, Read, Seek, Write};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::hex_lower;

/// The first 16 bytes of the trailer.
pub const TRAILER_MAGIC: [u8; 16] = *b"SUCROSE-PAYLOAD\0";
/// The trailer length.
pub const TRAILER_LEN: usize = 64;
/// The name of the file list inside the payload.
pub const MANIFEST_NAME: &str = "files.json";

/// Why a package cannot be read or is refused.
#[derive(Debug, Error)]
pub enum PackageError {
    /// The file could not be read.
    #[error("cannot read the package: {0}")]
    Io(#[from] io::Error),
    /// The file has no trailer.
    #[error("the file holds no package trailer")]
    NoTrailer,
    /// The trailer is not valid.
    #[error("the package trailer is not valid: {0}")]
    BadTrailer(&'static str),
    /// The digest differs.
    #[error("the payload does not match the digest in its trailer")]
    Digest,
    /// The archive is not valid.
    #[error("the payload is not a valid archive: {0}")]
    Archive(String),
    /// The file list is not valid.
    #[error("the file list of the package is not valid: {0}")]
    Manifest(String),
    /// A file the list does not name.
    #[error("the payload holds {0}, which the file list does not name")]
    Unlisted(String),
    /// A listed file the payload lacks.
    #[error("the file list names {0}, which the payload does not hold")]
    Missing(String),
    /// A size differs.
    #[error("{path} has {found} bytes, the file list says {listed}")]
    Size {
        /// The path.
        path: String,
        /// The listed size.
        listed: u64,
        /// The size found.
        found: u64,
    },
    /// A digest of a file differs.
    #[error("the SHA-256 of {0} is not the listed one")]
    FileDigest(String),
}

/// One file of a package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// The relative path.
    pub path: String,
    /// The size.
    pub size: u64,
    /// The SHA-256.
    pub sha256: String,
}

/// `files.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageManifest {
    /// The version.
    pub version: String,
    /// The architecture.
    pub arch: String,
    /// The files.
    pub files: Vec<FileEntry>,
}

impl PackageManifest {
    /// The file list of the files.
    #[must_use]
    pub fn describe(version: &str, arch: &str, _files: &[(&str, &[u8])]) -> Self {
        Self {
            version: version.to_owned(),
            arch: arch.to_owned(),
            files: Vec::new(),
        }
    }

    /// Checks the list.
    ///
    /// # Errors
    /// Never yet.
    pub fn validate(&self) -> Result<(), PackageError> {
        Ok(())
    }

    /// The text.
    ///
    /// # Errors
    /// Never yet.
    pub fn to_json(&self) -> Result<String, PackageError> {
        Ok(String::new())
    }

    /// Reads the text.
    ///
    /// # Errors
    /// Always yet.
    pub fn from_json(_bytes: &[u8]) -> Result<Self, PackageError> {
        Err(PackageError::Manifest("not yet".to_owned()))
    }
}

/// The payload.
///
/// # Errors
/// Never yet.
pub fn write_payload(_version: &str, _arch: &str, _files: &[(&str, &[u8])]) -> Result<Vec<u8>, PackageError> {
    Ok(Vec::new())
}

/// The payload with the list as given.
///
/// # Errors
/// Never yet.
pub fn write_payload_with(_manifest: &PackageManifest, _files: &[(&str, &[u8])]) -> Result<Vec<u8>, PackageError> {
    Ok(Vec::new())
}

/// The stub with the payload.
#[must_use]
pub fn append_payload(stub: &[u8], _payload: &[u8]) -> Vec<u8> {
    stub.to_vec()
}

/// Where the payload is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trailer {
    /// The offset.
    pub offset: u64,
    /// The length.
    pub len: u64,
    /// The SHA-256.
    pub sha256: [u8; 32],
}

/// Reads the trailer.
///
/// # Errors
/// Always yet.
pub fn read_trailer<R: Read + Seek>(_source: &mut R) -> Result<Trailer, PackageError> {
    Err(PackageError::NoTrailer)
}

/// A checked payload.
#[derive(Debug)]
pub struct Package<R: Read + Seek> {
    source: R,
    manifest: PackageManifest,
}

/// Opens the payload.
///
/// # Errors
/// Always yet.
pub fn open_payload<R: Read + Seek>(_source: R, _trailer: &Trailer) -> Result<Package<R>, PackageError> {
    Err(PackageError::NoTrailer)
}

impl<R: Read + Seek> Package<R> {
    /// The file list.
    #[must_use]
    pub fn manifest(&self) -> &PackageManifest {
        let _ = &self.source;
        &self.manifest
    }

    /// Copies a file.
    ///
    /// # Errors
    /// Always yet.
    pub fn copy_file(&mut self, path: &str, _sink: &mut impl Write) -> Result<(), PackageError> {
        Err(PackageError::Unlisted(path.to_owned()))
    }
}

/// The size and SHA-256 of what the reader yields.
///
/// # Errors
/// A read error.
pub fn sha256_of(reader: &mut impl Read) -> io::Result<(u64, String)> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64, hex_lower(Sha256::digest(&bytes).as_slice())))
}

/// Whether the path is safe.
#[must_use]
pub fn is_safe_relative_path(path: &str) -> bool {
    !path.is_empty()
}

fn _unused(_: Cursor<Vec<u8>>) {}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn sample() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("sucrose.exe", b"service bytes".to_vec()),
            ("Data/readme.txt", b"abc".to_vec()),
            ("sucrose-portal.exe", vec![7_u8; 100_000]),
        ]
    }

    fn borrowed<'a>(files: &'a [(&'static str, Vec<u8>)]) -> Vec<(&'static str, &'a [u8])> {
        files.iter().map(|(path, data)| (*path, data.as_slice())).collect()
    }

    fn payload_of(files: &[(&'static str, Vec<u8>)]) -> Vec<u8> {
        write_payload("26.12.15.1", "x64", &borrowed(files)).expect("a payload")
    }

    /// A PE image header of `0x400` bytes with 16 data directories, none of them filled.
    fn pe_stub(pe32_plus: bool) -> Vec<u8> {
        let mut image = vec![0_u8; 0x400];
        image[..2].copy_from_slice(b"MZ");
        image[0x3C..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        image[0x80..0x84].copy_from_slice(b"PE\0\0");
        let optional = 0x80 + 24;
        let (magic, count_at) = if pe32_plus { (0x20B_u16, 108) } else { (0x10B_u16, 92) };
        image[optional..optional + 2].copy_from_slice(&magic.to_le_bytes());
        image[optional + count_at..optional + count_at + 4].copy_from_slice(&16_u32.to_le_bytes());
        image
    }

    fn set_certificate_table(image: &mut [u8], pe32_plus: bool, offset: usize, size: usize) {
        let at = 0x80 + 24 + if pe32_plus { 112 } else { 96 } + 4 * 8;
        image[at..at + 4].copy_from_slice(&(offset as u32).to_le_bytes());
        image[at + 4..at + 8].copy_from_slice(&(size as u32).to_le_bytes());
    }

    #[test]
    fn a_payload_appended_to_a_stub_is_found_again() {
        let files = sample();
        let payload = payload_of(&files);
        let stub = b"not a PE image, an odd length stub".to_vec();
        let image = append_payload(&stub, &payload);
        assert_eq!(image.len() % 8, 0, "the file ends on a multiple of 8");
        assert_eq!(&image[..stub.len()], stub.as_slice());

        let mut cursor = Cursor::new(image);
        let trailer = read_trailer(&mut cursor).expect("the trailer is found at the end of the file");
        assert!(trailer.offset >= stub.len() as u64);
        assert_eq!(trailer.len, payload.len() as u64);

        let mut package = open_payload(cursor, &trailer).expect("the payload opens");
        assert_eq!(package.manifest().version, "26.12.15.1");
        assert_eq!(package.manifest().arch, "x64");
        for (path, data) in &files {
            let mut copy = Vec::new();
            package.copy_file(path, &mut copy).expect("a listed file is copied");
            assert_eq!(&copy, data, "{path}");
        }
        let mut sink = Vec::new();
        assert!(matches!(
            package.copy_file("not-listed.txt", &mut sink),
            Err(PackageError::Unlisted(_))
        ));
    }

    #[test]
    fn a_file_without_a_trailer_has_none() {
        let mut cursor = Cursor::new(b"some executable without an overlay".to_vec());
        assert!(matches!(read_trailer(&mut cursor), Err(PackageError::NoTrailer)));
        let mut empty = Cursor::new(Vec::new());
        assert!(matches!(read_trailer(&mut empty), Err(PackageError::NoTrailer)));
    }

    #[test]
    fn the_trailer_is_found_before_a_certificate_table() {
        let payload = payload_of(&sample());
        for pe32_plus in [false, true] {
            for signing_pad in [0_usize, 3, 7] {
                let stub = pe_stub(pe32_plus);
                let mut image = append_payload(&stub, &payload);
                let overlay_end = image.len();
                image.extend(std::iter::repeat_n(0_u8, signing_pad));
                let blob = vec![0xAB_u8; 40];
                set_certificate_table(&mut image, pe32_plus, overlay_end + signing_pad, blob.len());
                image.extend_from_slice(&blob);

                let mut cursor = Cursor::new(image.clone());
                let trailer = read_trailer(&mut cursor)
                    .unwrap_or_else(|error| panic!("pe32_plus={pe32_plus} pad={signing_pad}: {error}"));
                assert!(trailer.offset >= stub.len() as u64);
                assert_eq!(trailer.len, payload.len() as u64);
                open_payload(cursor, &trailer).expect("the payload of a signed file opens");

                // The same bytes without the directory entry: nothing names the table, so the end of the file is read.
                set_certificate_table(&mut image, pe32_plus, 0, 0);
                let mut unsigned = Cursor::new(image);
                assert!(matches!(read_trailer(&mut unsigned), Err(PackageError::NoTrailer)));
            }
        }
    }

    #[test]
    fn a_changed_payload_byte_fails_the_digest() {
        let payload = payload_of(&sample());
        let mut image = append_payload(b"stub", &payload);
        let trailer = read_trailer(&mut Cursor::new(image.clone())).expect("the trailer");
        let middle = (trailer.offset + trailer.len / 2) as usize;
        image[middle] ^= 0x01;
        let mut cursor = Cursor::new(image);
        let trailer = read_trailer(&mut cursor).expect("the trailer is unchanged");
        assert!(matches!(open_payload(cursor, &trailer), Err(PackageError::Digest)));
    }

    #[test]
    fn a_trailer_that_names_a_payload_outside_the_file_is_refused() {
        let payload = payload_of(&sample());
        let mut image = append_payload(b"stub", &payload);
        let length_at = image.len() - TRAILER_LEN + 24;
        image[length_at..length_at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(
            read_trailer(&mut Cursor::new(image)),
            Err(PackageError::BadTrailer(_))
        ));
    }

    #[test]
    fn the_manifest_lists_every_file_with_size_and_sha256() {
        let files = sample();
        let manifest = PackageManifest::describe("26.12.15.1", "x64", &borrowed(&files));
        assert_eq!(manifest.files.len(), files.len());
        for (entry, (path, data)) in manifest.files.iter().zip(&files) {
            assert_eq!(entry.path, *path);
            assert_eq!(entry.size, data.len() as u64);
            assert_eq!(entry.sha256, hex_lower(Sha256::digest(data).as_slice()), "{path}");
        }
        let readme = manifest
            .files
            .iter()
            .find(|entry| entry.path == "Data/readme.txt")
            .expect("listed");
        assert_eq!(readme.sha256, ABC_SHA256, "the SHA-256 of abc");
        manifest.validate().expect("a valid list");

        // The list inside the payload is the one that describe made, and it reads back the same.
        let payload = payload_of(&files);
        let mut image = append_payload(b"stub", &payload);
        let mut cursor = Cursor::new(std::mem::take(&mut image));
        let trailer = read_trailer(&mut cursor).expect("the trailer");
        let package = open_payload(cursor, &trailer).expect("opens");
        assert_eq!(package.manifest(), &manifest);
        let text = manifest.to_json().expect("text");
        assert_eq!(
            PackageManifest::from_json(text.as_bytes()).expect("reads back"),
            manifest
        );
    }

    #[test]
    fn a_list_with_an_unsafe_or_repeated_path_is_refused() {
        let entry = |path: &str| FileEntry {
            path: path.to_owned(),
            size: 1,
            sha256: ABC_SHA256.to_owned(),
        };
        let list = |paths: &[&str]| PackageManifest {
            version: "1".to_owned(),
            arch: "x64".to_owned(),
            files: paths.iter().map(|path| entry(path)).collect(),
        };
        assert!(list(&["sucrose.exe", "Data/a.txt"]).validate().is_ok());
        for bad in [
            "../x.exe",
            "a/../x.exe",
            "/x.exe",
            "C:/x.exe",
            "C:x.exe",
            "a\\b.exe",
            "a//b.exe",
            "./x.exe",
            "x.exe.",
            "x.exe ",
            "a:b",
            "files.json",
            "Files.JSON",
            "",
        ] {
            assert!(list(&[bad]).validate().is_err(), "{bad:?} must be refused");
        }
        assert!(
            list(&["a.exe", "A.EXE"]).validate().is_err(),
            "a name that differs by case only"
        );
        assert!(
            list(&["a", "a/b.txt"]).validate().is_err(),
            "a file that is also a folder"
        );
        assert!(list(&[]).validate().is_err(), "an empty list");
        let mut bad_hash = list(&["a.exe"]);
        bad_hash.files[0].sha256 = ABC_SHA256.to_uppercase();
        assert!(bad_hash.validate().is_err(), "upper-case hex");
    }

    #[test]
    fn a_payload_that_differs_from_its_list_is_refused_or_caught_on_copy() {
        let files = sample();
        let manifest = PackageManifest::describe("26.12.15.1", "x64", &borrowed(&files));
        let open = |manifest: &PackageManifest, files: &[(&'static str, Vec<u8>)]| {
            let payload = write_payload_with(manifest, &borrowed(files)).expect("a payload");
            let mut cursor = Cursor::new(append_payload(b"stub", &payload));
            let trailer = read_trailer(&mut cursor).expect("the trailer");
            open_payload(cursor, &trailer)
        };

        // A file the list does not name.
        let mut extra = sample();
        extra.push(("extra.dll", b"x".to_vec()));
        assert!(matches!(open(&manifest, &extra), Err(PackageError::Unlisted(name)) if name == "extra.dll"));

        // A listed file the payload does not hold.
        let fewer: Vec<_> = sample()
            .into_iter()
            .filter(|(path, _)| *path != "sucrose.exe")
            .collect();
        assert!(matches!(open(&manifest, &fewer), Err(PackageError::Missing(name)) if name == "sucrose.exe"));

        // A changed file: the list opens, the copy catches it.
        let mut changed = sample();
        changed[0].1 = b"service bytez".to_vec();
        let mut package = open(&manifest, &changed).expect("the list matches the names");
        let mut sink = Vec::new();
        assert!(matches!(
            package.copy_file("sucrose.exe", &mut sink),
            Err(PackageError::FileDigest(_))
        ));

        // A longer file and a shorter file: the size is checked before the digest.
        let mut longer = sample();
        longer[0].1.extend_from_slice(b" and more");
        let mut package = open(&manifest, &longer).expect("opens");
        assert!(matches!(
            package.copy_file("sucrose.exe", &mut Vec::new()),
            Err(PackageError::Size {
                listed: 13,
                found: 14,
                ..
            })
        ));
        let mut shorter = sample();
        shorter[0].1.truncate(5);
        let mut package = open(&manifest, &shorter).expect("opens");
        assert!(matches!(
            package.copy_file("sucrose.exe", &mut Vec::new()),
            Err(PackageError::Size {
                listed: 13,
                found: 5,
                ..
            })
        ));
    }
}

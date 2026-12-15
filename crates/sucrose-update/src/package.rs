//! The package of a Sucrose release and its overlay format (SVC-04, 05-86).
//!
//! A package is the setup stub `sucrose-setup.exe` with an overlay: a zip *payload* (deflate) that holds every program file and
//! `files.json` (the [`PackageManifest`]: version, architecture and each file's relative path, size and SHA-256), then a
//! 64-byte *trailer* (`SUCROSE-PAYLOAD\0`, the payload's offset and length as u64 little-endian, the SHA-256 of the payload).
//!
//! [`read_trailer`] looks for the trailer right before the Authenticode certificate table when the PE's data directory 4 names
//! one (a signing tool appends that table, after at most seven zero bytes of alignment padding, behind the overlay), and at the
//! end of the file otherwise, so signing after the overlay was appended keeps the payload readable. A file that is not a PE
//! image (the ELF stub of a Linux build) has no certificate table. The PE walk reads only the DOS header, the PE signature,
//! the optional header's magic and its data directory count and entry 4, each bounds-checked; the module holds no `unsafe`.
//!
//! Nothing in a package is trusted before [`open_payload`] has checked the payload against the digest of the trailer and the
//! zip's file list against `files.json`, and [`Package::copy_file`] checks every file against its listed size and SHA-256
//! while it copies it.

use std::{
    collections::HashSet,
    io::{self, Cursor, Read, Seek, SeekFrom, Write},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{decode_hex, hex_lower};

/// The first 16 bytes of the trailer.
pub const TRAILER_MAGIC: [u8; 16] = *b"SUCROSE-PAYLOAD\0";
/// The trailer: the magic (16), the payload offset (8), the payload length (8) and the payload's SHA-256 (32).
pub const TRAILER_LEN: usize = 64;
/// The name of the file list inside the payload; no listed file may use it.
pub const MANIFEST_NAME: &str = "files.json";

/// The file list is read with this cap; a larger one is not a file list.
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
/// The file ends on a multiple of this, so a signing tool adds no padding behind the trailer.
const ALIGNMENT: usize = 8;
/// A signing tool aligns the certificate table to 8 bytes: up to this many zero bytes may sit between trailer and table.
const MAX_SIGNING_PAD: u64 = 7;
/// The number of the certificate table in the PE data directories.
const CERTIFICATE_DIRECTORY: usize = 4;
/// The read buffer of the digest and of the file copy.
const CHUNK: usize = 64 * 1024;

/// Why a package cannot be read or is refused.
#[derive(Debug, Error)]
pub enum PackageError {
    /// The file could not be read.
    #[error("cannot read the package: {0}")]
    Io(#[from] io::Error),
    /// The file has no trailer where one is expected.
    #[error("the file holds no package trailer")]
    NoTrailer,
    /// The trailer is there but does not describe a payload inside the file.
    #[error("the package trailer is not valid: {0}")]
    BadTrailer(&'static str),
    /// The payload is not the one the trailer's digest names.
    #[error("the payload does not match the digest in its trailer")]
    Digest,
    /// The payload is not a readable zip archive.
    #[error("the payload is not a valid archive: {0}")]
    Archive(String),
    /// The file list is not valid.
    #[error("the file list of the package is not valid: {0}")]
    Manifest(String),
    /// The payload holds a file the file list does not name.
    #[error("the payload holds {0}, which the file list does not name")]
    Unlisted(String),
    /// The file list names a file the payload does not hold.
    #[error("the file list names {0}, which the payload does not hold")]
    Missing(String),
    /// A file has another size than listed.
    #[error("{path} has {found} bytes, the file list says {listed}")]
    Size {
        /// The listed relative path.
        path: String,
        /// The listed size.
        listed: u64,
        /// The size found.
        found: u64,
    },
    /// A file has another SHA-256 than listed.
    #[error("the SHA-256 of {0} is not the listed one")]
    FileDigest(String),
}

fn archive_error(error: &zip::result::ZipError) -> PackageError {
    PackageError::Archive(error.to_string())
}

/// One file of a package: its relative path (forward slashes), size and SHA-256 (lower-case hex).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// The path below the install folder, `/` separated.
    pub path: String,
    /// The size in bytes.
    pub size: u64,
    /// The SHA-256 of the content, 64 lower-case hex characters.
    pub sha256: String,
}

/// `files.json`: what a package holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageManifest {
    /// The version the package installs (the legacy four-number text, for example `26.12.15.1`).
    pub version: String,
    /// The architecture the programs are built for (`x64`, `x86` or `ARM64`).
    pub arch: String,
    /// Every program file; nothing else is installed.
    pub files: Vec<FileEntry>,
}

/// The size and SHA-256 (lower-case hex) of everything `reader` yields.
///
/// # Errors
/// A read error.
pub fn sha256_of(reader: &mut impl Read) -> io::Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; CHUNK];
    let mut total = 0_u64;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((total, hex_lower(hasher.finalize().as_slice())))
}

/// Whether `path` is a plain relative path that can be extracted below a folder: parts separated by `/`, none empty, `.`
/// or `..`, none with a drive colon, a backslash, a control character or another character Windows refuses in a name, and
/// none ending in a space or a dot.
#[must_use]
pub fn is_safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.ends_with([' ', '.'])
                && !part
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        })
}

impl PackageManifest {
    /// The file list of `files` (path and content): each file's size and SHA-256.
    #[must_use]
    pub fn describe(version: &str, arch: &str, files: &[(&str, &[u8])]) -> Self {
        Self {
            version: version.to_owned(),
            arch: arch.to_owned(),
            files: files
                .iter()
                .map(|(path, data)| FileEntry {
                    path: (*path).to_owned(),
                    size: data.len() as u64,
                    sha256: hex_lower(Sha256::digest(data).as_slice()),
                })
                .collect(),
        }
    }

    /// Checks the list: a version and an architecture, at least one file, every path safe ([`is_safe_relative_path`]) and
    /// unique without regard to letter case, none named `files.json`, no file that is also a folder of another, every SHA-256
    /// 64 lower-case hex characters.
    ///
    /// # Errors
    /// [`PackageError::Manifest`] naming the first problem.
    pub fn validate(&self) -> Result<(), PackageError> {
        let refuse = |text: String| Err(PackageError::Manifest(text));
        if self.version.trim().is_empty() || self.arch.trim().is_empty() {
            return refuse("the version or the architecture is empty".to_owned());
        }
        if self.files.is_empty() {
            return refuse("no file is listed".to_owned());
        }
        let mut seen: HashSet<String> = HashSet::new();
        for entry in &self.files {
            if !is_safe_relative_path(&entry.path) {
                return refuse(format!("{:?} is not a safe relative path", entry.path));
            }
            let lower = entry.path.to_lowercase();
            if lower == MANIFEST_NAME {
                return refuse(format!("{MANIFEST_NAME} cannot list itself"));
            }
            if decode_hex::<32>(&entry.sha256).is_none() {
                return refuse(format!(
                    "the SHA-256 of {:?} is not 64 lower-case hex characters",
                    entry.path
                ));
            }
            if !seen.insert(lower) {
                return refuse(format!("{:?} is listed twice", entry.path));
            }
        }
        for entry in &self.files {
            let lower = entry.path.to_lowercase();
            for (index, _) in lower.match_indices('/') {
                if seen.contains(&lower[..index]) {
                    return refuse(format!(
                        "{:?} lies inside the file {:?}",
                        entry.path,
                        &entry.path[..index]
                    ));
                }
            }
        }
        Ok(())
    }

    /// The text of `files.json`.
    ///
    /// # Errors
    /// [`PackageError::Manifest`] when the list cannot be written.
    pub fn to_json(&self) -> Result<String, PackageError> {
        serde_json::to_string_pretty(self).map_err(|error| PackageError::Manifest(error.to_string()))
    }

    /// Reads and validates the text of `files.json`.
    ///
    /// # Errors
    /// [`PackageError::Manifest`] for text that is not a valid file list.
    pub fn from_json(bytes: &[u8]) -> Result<Self, PackageError> {
        let manifest: Self =
            serde_json::from_slice(bytes).map_err(|error| PackageError::Manifest(error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }
}

fn deflated(length: usize) -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(length as u64 >= u64::from(u32::MAX))
}

/// The payload (a zip archive) of `files`: `files.json` first, then each file under its path.
///
/// # Errors
/// A file list that does not validate ([`PackageManifest::validate`]); an archive error.
pub fn write_payload(version: &str, arch: &str, files: &[(&str, &[u8])]) -> Result<Vec<u8>, PackageError> {
    let manifest = PackageManifest::describe(version, arch, files);
    manifest.validate()?;
    write_payload_with(&manifest, files)
}

/// Like [`write_payload`] with the file list given as it is: nothing is checked, so a test can write a payload whose list lies.
///
/// # Errors
/// An archive error.
pub fn write_payload_with(manifest: &PackageManifest, files: &[(&str, &[u8])]) -> Result<Vec<u8>, PackageError> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let list = manifest.to_json()?;
    writer
        .start_file(MANIFEST_NAME, deflated(list.len()))
        .map_err(|error| archive_error(&error))?;
    writer.write_all(list.as_bytes())?;
    for (path, data) in files {
        writer
            .start_file(*path, deflated(data.len()))
            .map_err(|error| archive_error(&error))?;
        writer.write_all(data)?;
    }
    let cursor = writer.finish().map_err(|error| archive_error(&error))?;
    Ok(cursor.into_inner())
}

/// `stub` with `payload` and the trailer behind it, zero-padded in front of the payload so that the whole file ends on a
/// multiple of 8 bytes. `stub` must not be signed yet: a signing tool adds its certificate table after the overlay.
#[must_use]
pub fn append_payload(stub: &[u8], payload: &[u8]) -> Vec<u8> {
    let total = stub.len() + payload.len() + TRAILER_LEN;
    let pad = (ALIGNMENT - total % ALIGNMENT) % ALIGNMENT;
    let mut image = Vec::with_capacity(total + pad);
    image.extend_from_slice(stub);
    image.resize(stub.len() + pad, 0);
    let offset = image.len() as u64;
    image.extend_from_slice(payload);
    image.extend_from_slice(&TRAILER_MAGIC);
    image.extend_from_slice(&offset.to_le_bytes());
    image.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    image.extend_from_slice(Sha256::digest(payload).as_slice());
    image
}

/// Where the payload is and the digest it must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trailer {
    /// The payload's offset in the file.
    pub offset: u64,
    /// The payload's length.
    pub len: u64,
    /// The SHA-256 of the payload.
    pub sha256: [u8; 32],
}

/// Up to `len` bytes at `offset`; fewer when the file ends first, none when `offset` is at or past the end.
fn read_at<R: Read + Seek>(source: &mut R, offset: u64, len: usize, file_len: u64) -> io::Result<Vec<u8>> {
    if offset >= file_len {
        return Ok(Vec::new());
    }
    let wanted = len.min(usize::try_from(file_len - offset).unwrap_or(usize::MAX));
    source.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0_u8; wanted];
    source.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The file offset of the Authenticode certificate table of a PE image, `None` for a file that is no PE image, has no such
/// table, or names one outside the file.
fn certificate_table<R: Read + Seek>(source: &mut R, file_len: u64) -> io::Result<Option<u64>> {
    let dos = read_at(source, 0, 0x40, file_len)?;
    if dos.get(..2) != Some(b"MZ") {
        return Ok(None);
    }
    let Some(pe) = le_u32(&dos, 0x3C) else {
        return Ok(None);
    };
    // The PE signature (4), the COFF header (20), then the optional header: up to 112 bytes before the data directories of a
    // PE32+ image, and 16 directories of 8 bytes.
    let nt = read_at(source, u64::from(pe), 4 + 20 + 112 + 16 * 8, file_len)?;
    if nt.get(..4) != Some(b"PE\0\0") {
        return Ok(None);
    }
    let optional = &nt[24.min(nt.len())..];
    let (count_at, directories_at) = match le_u16(optional, 0) {
        Some(0x10B) => (92, 96),
        Some(0x20B) => (108, 112),
        _ => return Ok(None),
    };
    let Some(count) = le_u32(optional, count_at) else {
        return Ok(None);
    };
    if (count as usize) <= CERTIFICATE_DIRECTORY {
        return Ok(None);
    }
    let entry = directories_at + CERTIFICATE_DIRECTORY * 8;
    let (Some(offset), Some(size)) = (le_u32(optional, entry), le_u32(optional, entry + 4)) else {
        return Ok(None);
    };
    if offset == 0 || size == 0 || u64::from(offset) + u64::from(size) > file_len {
        return Ok(None);
    }
    Ok(Some(u64::from(offset)))
}

/// Finds and reads the trailer of an executable that carries a payload (see the module text for where it is looked for).
///
/// # Errors
/// [`PackageError::NoTrailer`] when there is none, [`PackageError::BadTrailer`] when it names a payload outside the file, an I/O
/// error.
pub fn read_trailer<R: Read + Seek>(source: &mut R) -> Result<Trailer, PackageError> {
    let file_len = source.seek(SeekFrom::End(0))?;
    let certificate = certificate_table(source, file_len)?;
    let (end, max_pad) = match certificate {
        Some(offset) => (offset, MAX_SIGNING_PAD),
        None => (file_len, 0),
    };
    for pad in 0..=max_pad {
        let Some(start) = end.checked_sub(pad + TRAILER_LEN as u64) else {
            break;
        };
        let bytes = read_at(source, start, TRAILER_LEN + pad as usize, file_len)?;
        if bytes.len() != TRAILER_LEN + pad as usize
            || bytes[..16] != TRAILER_MAGIC
            || bytes[TRAILER_LEN..].iter().any(|byte| *byte != 0)
        {
            continue;
        }
        let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or([0; 8]));
        let (offset, len) = (word(16), word(24));
        if len == 0 || offset.checked_add(len).is_none_or(|payload_end| payload_end > start) {
            return Err(PackageError::BadTrailer("the payload does not lie before the trailer"));
        }
        let mut sha256 = [0_u8; 32];
        sha256.copy_from_slice(&bytes[32..64]);
        return Ok(Trailer { offset, len, sha256 });
    }
    Err(PackageError::NoTrailer)
}

/// A window of `len` bytes of `source` starting at `start`, read and seeked as a file of its own.
struct Section<R> {
    source: R,
    start: u64,
    len: u64,
    position: u64,
}

impl<R: Read + Seek> Read for Section<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.len {
            return Ok(0);
        }
        let room = usize::try_from(self.len - self.position).unwrap_or(usize::MAX);
        let wanted = buffer.len().min(room);
        self.source.seek(SeekFrom::Start(self.start + self.position))?;
        let read = self.source.read(&mut buffer[..wanted])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl<R: Read + Seek> Seek for Section<R> {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let (base, delta) = match target {
            SeekFrom::Start(position) => {
                self.position = position;
                return Ok(position);
            }
            SeekFrom::End(delta) => (self.len, delta),
            SeekFrom::Current(delta) => (self.position, delta),
        };
        self.position = base
            .checked_add_signed(delta)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start of the payload"))?;
        Ok(self.position)
    }
}

/// A payload whose digest and file list were checked: it can hand out its files one by one, each checked again as it is read.
pub struct Package<R: Read + Seek> {
    archive: ZipArchive<Section<R>>,
    manifest: PackageManifest,
}

impl<R: Read + Seek> std::fmt::Debug for Package<R> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Package")
            .field("version", &self.manifest.version)
            .field("files", &self.manifest.files.len())
            .finish()
    }
}

/// Opens the payload `trailer` describes: first its SHA-256 against the trailer's, then the zip's file list against
/// `files.json` (every listed file present, nothing else in the archive).
///
/// # Errors
/// [`PackageError::Digest`] for a changed or cut payload; [`PackageError::Archive`], [`PackageError::Manifest`],
/// [`PackageError::Unlisted`] or [`PackageError::Missing`] for an archive that is not what its list says.
pub fn open_payload<R: Read + Seek>(mut source: R, trailer: &Trailer) -> Result<Package<R>, PackageError> {
    source.seek(SeekFrom::Start(trailer.offset))?;
    let (read, digest) = sha256_of(&mut (&mut source).take(trailer.len))?;
    if read != trailer.len || digest != hex_lower(&trailer.sha256) {
        return Err(PackageError::Digest);
    }
    let section = Section {
        source,
        start: trailer.offset,
        len: trailer.len,
        position: 0,
    };
    let mut archive = ZipArchive::new(section).map_err(|error| archive_error(&error))?;
    let manifest = {
        let list = archive.by_name(MANIFEST_NAME).map_err(|error| archive_error(&error))?;
        let mut bytes = Vec::new();
        list.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(PackageError::Manifest("the file list is too large".to_owned()));
        }
        PackageManifest::from_json(&bytes)?
    };
    let listed: HashSet<&str> = manifest.files.iter().map(|entry| entry.path.as_str()).collect();
    let mut found = 0_usize;
    for name in archive.file_names() {
        let name = name.map_err(|error| archive_error(&error))?;
        if name == MANIFEST_NAME {
            continue;
        }
        if !listed.contains(name.as_ref()) {
            return Err(PackageError::Unlisted(name.into_owned()));
        }
        found += 1;
    }
    if found != manifest.files.len() {
        let present: HashSet<String> = archive
            .file_names()
            .filter_map(Result::ok)
            .map(std::borrow::Cow::into_owned)
            .collect();
        let missing = manifest
            .files
            .iter()
            .find(|entry| !present.contains(&entry.path))
            .map_or_else(|| "a file".to_owned(), |entry| entry.path.clone());
        return Err(PackageError::Missing(missing));
    }
    Ok(Package { archive, manifest })
}

impl<R: Read + Seek> Package<R> {
    /// The file list of the package.
    #[must_use]
    pub fn manifest(&self) -> &PackageManifest {
        &self.manifest
    }

    /// Copies the listed file `path` into `sink`, at most its listed size, and checks size and SHA-256. The caller discards what
    /// it wrote when this fails.
    ///
    /// # Errors
    /// [`PackageError::Unlisted`] for a path the list does not hold; [`PackageError::Size`] or [`PackageError::FileDigest`] for
    /// a file that is not the listed one; an archive or I/O error.
    pub fn copy_file(&mut self, path: &str, sink: &mut impl Write) -> Result<(), PackageError> {
        let entry = self
            .manifest
            .files
            .iter()
            .find(|entry| entry.path == path)
            .cloned()
            .ok_or_else(|| PackageError::Unlisted(path.to_owned()))?;
        let file = self
            .archive
            .by_name(&entry.path)
            .map_err(|error| archive_error(&error))?;
        // One byte more than listed, so a longer file is seen as longer and never read to its end.
        let mut limited = file.take(entry.size.saturating_add(1));
        let mut hasher = Sha256::new();
        let mut buffer = vec![0_u8; CHUNK];
        let mut copied = 0_u64;
        loop {
            let read = limited.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            sink.write_all(&buffer[..read])?;
            copied += read as u64;
        }
        if copied != entry.size {
            return Err(PackageError::Size {
                path: entry.path,
                listed: entry.size,
                found: copied,
            });
        }
        if hex_lower(hasher.finalize().as_slice()) != entry.sha256 {
            return Err(PackageError::FileDigest(entry.path));
        }
        Ok(())
    }
}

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

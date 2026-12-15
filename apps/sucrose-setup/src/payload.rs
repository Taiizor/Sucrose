//! The package the running setup carries: its own executable's overlay.

use std::{fs::File, io, path::Path};

use sucrose_update::package::{Package, PackageError, open_payload, read_trailer};

/// The payload of a file on disk.
pub type OwnPayload = Package<File>;

/// Why the payload cannot be opened.
#[derive(Debug, thiserror::Error)]
pub enum PayloadError {
    /// The executable cannot be found or opened.
    #[error("cannot open the setup file: {0}")]
    Open(#[from] io::Error),
    /// The overlay is missing or refused.
    #[error(transparent)]
    Package(#[from] PackageError),
}

/// Reads the trailer of the file at `path` and opens its payload (digest and file list checked).
///
/// # Errors
/// An unreadable file, no trailer, a changed payload or an archive that is not what its list says.
pub fn open_path(path: &Path) -> Result<OwnPayload, PayloadError> {
    let mut file = File::open(path)?;
    let trailer = read_trailer(&mut file)?;
    Ok(open_payload(file, &trailer)?)
}

/// The payload of the running executable.
///
/// # Errors
/// As [`open_path`].
pub fn open_own() -> Result<OwnPayload, PayloadError> {
    open_path(&std::env::current_exe()?)
}

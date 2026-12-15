//! The updater's trust anchor: the update signature file, its canonical signed text and the Ed25519 verification
//! against the embedded key set (SVC-03, D-11, D-12).
//!
//! The crate is platform-neutral and holds no `unsafe`. A release ships one `.sig` file per architecture next to its
//! packages; [`signature::parse`] reads it strictly, [`signature::verify`] answers the role of the trusted key that
//! signed it, and the caller then checks every package against the size and SHA-256 the signature names. The trusted
//! set is [`keys::RELEASE_KEYS`], which is empty until the maintainer's own keys are committed: an empty set refuses
//! every update (fail closed). The committed test key pair ([`keys::TEST_KEYS`]) exists only in tests and in builds
//! that enable the `test-keys` feature; `signature::sign` and `UpdateSignature::to_json` exist only in tests and
//! with the `signing` feature, so a product build holds no signing code. [`package`] is the format of the package the
//! setup installs from (the setup stub with a zip payload, its file list and a trailer; SVC-04).

pub mod keys;
pub mod naming;
pub mod package;
pub mod release;
pub mod signature;
pub mod verify;

/// Lower-case hex text of bytes.
pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// The `N` bytes of exactly `2 * N` lower-case hex characters; upper-case, another length or any other character is
/// `None`.
pub(crate) fn decode_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    fn nibble(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        }
    }
    let text = text.as_bytes();
    if text.len() != N * 2 {
        return None;
    }
    let mut bytes = [0_u8; N];
    let (pairs, _) = text.as_chunks::<2>();
    for (byte, pair) in bytes.iter_mut().zip(pairs) {
        *byte = (nibble(pair[0])? << 4) | nibble(pair[1])?;
    }
    Some(bytes)
}

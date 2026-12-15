//! The update signature file (D-11, D-12): its strict format, the canonical text the Ed25519 signature covers and the
//! verification against a trusted key set.
//!
//! The file is UTF-8 JSON with `format` = `sucrose-update-signature`, `version` 1, `release` (a four-part version),
//! `arch` (`x64`, `x86` or `ARM64`), `key` (the key id of [`crate::keys::key_id`]), `assets` (each `name`, `size` and
//! `sha256` in lower-case hex) and `signature` (128 lower-case hex characters). What is signed is not the JSON but the
//! canonical text of [`signed_message`], so JSON whitespace and key order never change it.

use ring::signature::{ED25519, UnparsedPublicKey};
#[cfg(any(test, feature = "signing"))]
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(any(test, feature = "signing"))]
use crate::hex_lower;
use crate::{
    decode_hex,
    keys::{KeyRole, TrustedKey, key_id},
};

/// The `format` value of the file.
pub const FORMAT: &str = "sucrose-update-signature";

/// The `version` value of the file.
pub const VERSION: u32 = 1;

/// The most bytes one package may have (1 GiB, 05-RESEARCH T6); a larger size in the file is refused.
pub const MAX_PACKAGE_BYTES: u64 = 1 << 30;

/// The most bytes a signature file may have; a release names a handful of assets.
const MAX_FILE_BYTES: usize = 64 * 1024;

/// The most assets one signature may name.
const MAX_ASSETS: usize = 64;

/// The longest asset name in bytes.
const MAX_NAME_BYTES: usize = 255;

/// The architecture a signature (and the packages it names) is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X64,
    X86,
    Arm64,
}

impl Arch {
    /// The text of the file and of the canonical message: `x64`, `x86` or `ARM64`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::X86 => "x86",
            Self::Arm64 => "ARM64",
        }
    }

    /// The architecture of a text, exactly as [`Arch::as_str`] writes it.
    pub fn from_text(text: &str) -> Option<Self> {
        [Self::X64, Self::X86, Self::Arm64]
            .into_iter()
            .find(|arch| arch.as_str() == text)
    }
}

/// One package a signature covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedAsset {
    /// The asset's file name (no separator, space or control character).
    pub name: String,
    /// The package's size in bytes, at most [`MAX_PACKAGE_BYTES`].
    pub size: u64,
    /// The package's SHA-256 as 64 lower-case hex characters.
    pub sha256: String,
}

/// A parsed update signature file. Parsing checks the format only; [`verify`] checks the signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateSignature {
    /// The release's four-part version.
    pub release: String,
    /// The architecture of the packages.
    pub arch: Arch,
    /// The id of the key that signed (16 lower-case hex characters).
    pub key: String,
    /// The signed packages.
    pub assets: Vec<SignedAsset>,
    /// The 64-byte Ed25519 signature over [`signed_message`].
    pub signature: [u8; 64],
}

/// Why a signature file is refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SigError {
    /// The file is not valid for the format (bad JSON, an unknown or missing field, a value out of range).
    #[error("malformed update signature: {0}")]
    Malformed(String),
    /// The file is JSON of another `format` or `version`.
    #[error("not an update signature of a known format and version")]
    UnknownFormat,
    /// The key id names no key of the trusted set.
    #[error("the signing key is not one of the trusted keys")]
    UnknownKey,
    /// The trusted set is empty, so nothing can be trusted.
    #[error("no trusted key is available")]
    NoTrustedKey,
    /// The key is trusted but the signature does not verify.
    #[error("the signature does not match")]
    BadSignature,
}

/// The JSON shape of the file; the field order here is the order the file is written in.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    format: String,
    version: u32,
    release: String,
    arch: String,
    key: String,
    assets: Vec<WireAsset>,
    signature: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireAsset {
    name: String,
    size: u64,
    sha256: String,
}

fn malformed(text: impl Into<String>) -> SigError {
    SigError::Malformed(text.into())
}

/// A four-part version: four dot-separated groups of one to nine digits.
fn check_release(release: &str) -> Result<(), SigError> {
    let parts: Vec<&str> = release.split('.').collect();
    let ok = parts.len() == 4
        && parts
            .iter()
            .all(|part| (1..=9).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()));
    if ok {
        Ok(())
    } else {
        Err(malformed("release is not a four-part version"))
    }
}

fn check_asset(asset: &WireAsset) -> Result<(), SigError> {
    let name = &asset.name;
    if name.is_empty()
        || name.len() > MAX_NAME_BYTES
        || name == "."
        || name == ".."
        || name
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '/' || c == '\\')
    {
        return Err(malformed("an asset name is not a plain file name"));
    }
    if asset.size > MAX_PACKAGE_BYTES {
        return Err(malformed("an asset size is above the package cap"));
    }
    if decode_hex::<32>(&asset.sha256).is_none() {
        return Err(malformed("an asset sha256 is not 64 lower-case hex characters"));
    }
    Ok(())
}

/// Reads a signature file. Strict: the format and version first (anything else is [`SigError::UnknownFormat`]), then
/// known fields only, a four-part release, a known architecture, lower-case hex, plain asset names without repeats and
/// sizes within [`MAX_PACKAGE_BYTES`]. No key is looked at.
pub fn parse(bytes: &[u8]) -> Result<UpdateSignature, SigError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(malformed("the file is too large"));
    }
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|error| malformed(error.to_string()))?;
    let known = value.get("format").and_then(|v| v.as_str()) == Some(FORMAT)
        && value.get("version").and_then(|v| v.as_u64()) == Some(u64::from(VERSION));
    if !known {
        return Err(SigError::UnknownFormat);
    }
    let wire: Wire = serde_json::from_value(value).map_err(|error| malformed(error.to_string()))?;
    check_release(&wire.release)?;
    let arch = Arch::from_text(&wire.arch).ok_or_else(|| malformed("arch is not x64, x86 or ARM64"))?;
    if decode_hex::<8>(&wire.key).is_none() {
        return Err(malformed("key is not 16 lower-case hex characters"));
    }
    let signature =
        decode_hex::<64>(&wire.signature).ok_or_else(|| malformed("signature is not 128 lower-case hex characters"))?;
    if wire.assets.is_empty() || wire.assets.len() > MAX_ASSETS {
        return Err(malformed("the number of assets is outside 1..=64"));
    }
    for asset in &wire.assets {
        check_asset(asset)?;
    }
    let mut names: Vec<&str> = wire.assets.iter().map(|asset| asset.name.as_str()).collect();
    names.sort_unstable();
    if names.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(malformed("an asset name is repeated"));
    }
    Ok(UpdateSignature {
        release: wire.release,
        arch,
        key: wire.key,
        assets: wire
            .assets
            .into_iter()
            .map(|asset| SignedAsset {
                name: asset.name,
                size: asset.size,
                sha256: asset.sha256,
            })
            .collect(),
        signature,
    })
}

/// The canonical text the signature covers: `sucrose-update-signature v1`, `release <version>`, `arch <arch>`,
/// `key <id>` and one `asset <name> <size> <sha256>` line per asset in byte order of the names, each line ending in LF.
pub fn signed_message(release: &str, arch: Arch, key: &str, assets: &[SignedAsset]) -> Vec<u8> {
    let mut sorted: Vec<&SignedAsset> = assets.iter().collect();
    sorted.sort_unstable_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    let mut text = format!(
        "{FORMAT} v{VERSION}\nrelease {release}\narch {}\nkey {key}\n",
        arch.as_str()
    );
    for asset in sorted {
        text.push_str(&format!("asset {} {} {}\n", asset.name, asset.size, asset.sha256));
    }
    text.into_bytes()
}

/// Accepts a signature only when its key id names one key of `keys` and the Ed25519 signature verifies over
/// [`signed_message`]; answers that key's role. An empty set, an unknown id and a bad signature are distinct errors,
/// and nothing else is checked first.
pub fn verify(signature: &UpdateSignature, keys: &[TrustedKey]) -> Result<KeyRole, SigError> {
    if keys.is_empty() {
        return Err(SigError::NoTrustedKey);
    }
    let trusted = keys
        .iter()
        .find(|key| key_id(&key.public) == signature.key)
        .ok_or(SigError::UnknownKey)?;
    let message = signed_message(&signature.release, signature.arch, &signature.key, &signature.assets);
    UnparsedPublicKey::new(&ED25519, &trusted.public)
        .verify(&message, &signature.signature)
        .map_err(|_| SigError::BadSignature)?;
    Ok(trusted.role)
}

/// Signs a release's assets with the key of a 32-byte seed (the xtask command that signs a release and the tests).
/// The result is not validated: a caller that writes it out reads it back through [`parse`].
#[cfg(any(test, feature = "signing"))]
pub fn sign(seed: &[u8; 32], release: &str, arch: Arch, assets: Vec<SignedAsset>) -> UpdateSignature {
    let pair = Ed25519KeyPair::from_seed_unchecked(seed).expect("an Ed25519 seed of 32 bytes is always accepted");
    let public: [u8; 32] = pair
        .public_key()
        .as_ref()
        .try_into()
        .expect("an Ed25519 public key has 32 bytes");
    let key = key_id(&public);
    let message = signed_message(release, arch, &key, &assets);
    let signature: [u8; 64] = pair
        .sign(&message)
        .as_ref()
        .try_into()
        .expect("an Ed25519 signature has 64 bytes");
    UpdateSignature {
        release: release.to_owned(),
        arch,
        key,
        assets,
        signature,
    }
}

#[cfg(any(test, feature = "signing"))]
impl UpdateSignature {
    /// The file's text: the fields in the order of the format, two-space indent, lower-case hex, a final LF.
    pub fn to_json(&self) -> String {
        let wire = Wire {
            format: FORMAT.to_owned(),
            version: VERSION,
            release: self.release.clone(),
            arch: self.arch.as_str().to_owned(),
            key: self.key.clone(),
            assets: self
                .assets
                .iter()
                .map(|asset| WireAsset {
                    name: asset.name.clone(),
                    size: asset.size,
                    sha256: asset.sha256.clone(),
                })
                .collect(),
            signature: hex_lower(&self.signature),
        };
        let mut text = serde_json::to_string_pretty(&wire).expect("plain strings and numbers always serialize");
        text.push('\n');
        text
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::keys::{TEST_KEYS, test_seed};

    fn digest(text: &str) -> String {
        hex_lower(Sha256::digest(text.as_bytes()).as_slice())
    }

    fn two_assets() -> Vec<SignedAsset> {
        vec![
            SignedAsset {
                name: "Sucrose_Bundle_Windows_x64.exe".into(),
                size: 1234,
                sha256: digest("one"),
            },
            SignedAsset {
                name: "Sucrose_Update_Windows_x64.7z".into(),
                size: 98_765_432,
                sha256: digest("two"),
            },
        ]
    }

    fn signed_by(role: KeyRole) -> UpdateSignature {
        sign(&test_seed(role), "26.12.15.1", Arch::X64, two_assets())
    }

    /// A file's text with each field given by the caller, so a test can break one.
    fn file(size: u64, sha: &str) -> Vec<u8> {
        serde_json::json!({
            "format": FORMAT,
            "version": 1,
            "release": "26.12.15.1",
            "arch": "x64",
            "key": "0123456789abcdef",
            "assets": [{ "name": "Sucrose_Bundle_Windows_x64.exe", "size": size, "sha256": sha }],
            "signature": "0".repeat(128),
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn a_signature_over_both_assets_verifies_with_the_active_key() {
        let json = signed_by(KeyRole::Active).to_json();
        let parsed = parse(json.as_bytes()).expect("the file parses");
        assert_eq!(parsed.assets.len(), 2);
        assert_eq!(verify(&parsed, TEST_KEYS.as_slice()), Ok(KeyRole::Active));
        assert_eq!(verify(&parsed, &TEST_KEYS[..1]), Ok(KeyRole::Active));
    }

    #[test]
    fn a_signature_by_the_backup_key_verifies_and_names_the_backup_role() {
        let parsed = parse(signed_by(KeyRole::Backup).to_json().as_bytes()).expect("the file parses");
        assert_eq!(verify(&parsed, TEST_KEYS.as_slice()), Ok(KeyRole::Backup));
    }

    #[test]
    fn a_changed_name_size_digest_release_or_arch_fails() {
        let good = parse(signed_by(KeyRole::Active).to_json().as_bytes()).expect("the file parses");
        assert_eq!(verify(&good, TEST_KEYS.as_slice()), Ok(KeyRole::Active));
        let mut name = good.clone();
        name.assets[0].name = "Sucrose_Bundle_Windows_x86.exe".into();
        let mut size = good.clone();
        size.assets[1].size += 1;
        let mut sha = good.clone();
        sha.assets[0].sha256 = digest("three");
        let mut release = good.clone();
        release.release = "26.12.15.2".into();
        let mut arch = good.clone();
        arch.arch = Arch::Arm64;
        let mut dropped = good.clone();
        dropped.assets.pop();
        for (what, changed) in [
            ("name", name),
            ("size", size),
            ("digest", sha),
            ("release", release),
            ("arch", arch),
            ("an asset removed", dropped),
        ] {
            assert_eq!(
                verify(&changed, TEST_KEYS.as_slice()),
                Err(SigError::BadSignature),
                "{what}"
            );
        }
    }

    #[test]
    fn an_unknown_key_id_is_refused_before_any_check() {
        let mut unknown = signed_by(KeyRole::Active);
        unknown.key = "0123456789abcdef".into();
        assert_eq!(verify(&unknown, TEST_KEYS.as_slice()), Err(SigError::UnknownKey));
        // A signature by the active key against a set that holds only the backup key.
        let active = signed_by(KeyRole::Active);
        assert_eq!(verify(&active, &TEST_KEYS[1..]), Err(SigError::UnknownKey));
    }

    #[test]
    fn an_empty_trusted_key_set_refuses_every_signature() {
        assert_eq!(verify(&signed_by(KeyRole::Active), &[]), Err(SigError::NoTrustedKey));
        // A test-key signature never verifies against the release set: refused as NoTrustedKey while the set is
        // empty and as UnknownKey once the maintainer's keys are embedded (05-98 K1).
        assert!(matches!(
            verify(&signed_by(KeyRole::Active), crate::keys::RELEASE_KEYS),
            Err(SigError::NoTrustedKey | SigError::UnknownKey)
        ));
    }

    #[test]
    fn the_signed_message_is_the_canonical_text_in_name_order() {
        let assets = vec![
            SignedAsset {
                name: "b.7z".into(),
                size: 20,
                sha256: "b".repeat(64),
            },
            SignedAsset {
                name: "B.exe".into(),
                size: 0,
                sha256: "0".repeat(64),
            },
            SignedAsset {
                name: "a.exe".into(),
                size: 10,
                sha256: "a".repeat(64),
            },
        ];
        let expected = format!(
            "sucrose-update-signature v1\nrelease 26.12.15.1\narch ARM64\nkey 0123456789abcdef\nasset B.exe 0 {}\nasset a.exe 10 {}\nasset b.7z 20 {}\n",
            "0".repeat(64),
            "a".repeat(64),
            "b".repeat(64)
        );
        let message = signed_message("26.12.15.1", Arch::Arm64, "0123456789abcdef", &assets);
        assert_eq!(String::from_utf8(message).expect("utf-8"), expected);
    }

    #[test]
    fn a_file_of_another_format_or_version_is_refused() {
        let other = |format: &str, version: u32| {
            serde_json::json!({ "format": format, "version": version })
                .to_string()
                .into_bytes()
        };
        assert_eq!(parse(&other("something-else", 1)), Err(SigError::UnknownFormat));
        assert_eq!(parse(&other(FORMAT, 2)), Err(SigError::UnknownFormat));
        assert_eq!(parse(&other(FORMAT, 0)), Err(SigError::UnknownFormat));
        assert_eq!(parse(b"[]"), Err(SigError::UnknownFormat));
        assert!(matches!(parse(b"not json"), Err(SigError::Malformed(_))));
        assert!(matches!(parse(&[0xff, 0xfe]), Err(SigError::Malformed(_))));
        // The right format and version with a field missing or one more than the format knows.
        assert!(matches!(parse(&other(FORMAT, 1)), Err(SigError::Malformed(_))));
        let mut extra: serde_json::Value = serde_json::from_slice(&file(1, &"a".repeat(64))).expect("json");
        extra["note"] = "x".into();
        assert!(matches!(
            parse(extra.to_string().as_bytes()),
            Err(SigError::Malformed(_))
        ));
    }

    #[test]
    fn sizes_and_digests_outside_the_format_are_refused() {
        let sha = "a".repeat(64);
        assert!(parse(&file(0, &sha)).is_ok());
        assert!(parse(&file(MAX_PACKAGE_BYTES, &sha)).is_ok());
        assert!(matches!(
            parse(&file(MAX_PACKAGE_BYTES + 1, &sha)),
            Err(SigError::Malformed(_))
        ));
        assert!(matches!(parse(&file(1, &"a".repeat(63))), Err(SigError::Malformed(_))));
        assert!(matches!(parse(&file(1, &"a".repeat(65))), Err(SigError::Malformed(_))));
        assert!(matches!(parse(&file(1, &"A".repeat(64))), Err(SigError::Malformed(_))));
        assert!(matches!(parse(&file(1, &"g".repeat(64))), Err(SigError::Malformed(_))));
    }

    #[test]
    fn a_release_arch_key_or_name_outside_the_format_is_refused() {
        let base: serde_json::Value = serde_json::from_slice(&file(1, &"a".repeat(64))).expect("json");
        let with = |field: &str, value: serde_json::Value| {
            let mut changed = base.clone();
            changed[field] = value;
            changed.to_string().into_bytes()
        };
        assert!(parse(base.to_string().as_bytes()).is_ok());
        for release in ["26.12.15", "26.12.15.1.1", "26.12.15.x", "26.12..1", "1234567890.1.1.1"] {
            assert!(
                matches!(parse(&with("release", release.into())), Err(SigError::Malformed(_))),
                "{release}"
            );
        }
        assert!(matches!(
            parse(&with("arch", "arm64".into())),
            Err(SigError::Malformed(_))
        ));
        assert!(matches!(
            parse(&with("key", "0123456789ABCDEF".into())),
            Err(SigError::Malformed(_))
        ));
        assert!(matches!(
            parse(&with("signature", "0".repeat(127).into())),
            Err(SigError::Malformed(_))
        ));
        for name in ["", "a b.exe", "dir/a.exe", "dir\\a.exe", "..", "a\nb"] {
            let assets = serde_json::json!([{ "name": name, "size": 1, "sha256": "a".repeat(64) }]);
            assert!(
                matches!(parse(&with("assets", assets)), Err(SigError::Malformed(_))),
                "{name:?}"
            );
        }
        let twice = serde_json::json!([
            { "name": "a.exe", "size": 1, "sha256": "a".repeat(64) },
            { "name": "a.exe", "size": 2, "sha256": "b".repeat(64) },
        ]);
        assert!(matches!(parse(&with("assets", twice)), Err(SigError::Malformed(_))));
        assert!(matches!(
            parse(&with("assets", serde_json::json!([]))),
            Err(SigError::Malformed(_))
        ));
    }

    #[test]
    fn the_json_round_trips_with_lower_case_hex() {
        let signed = signed_by(KeyRole::Active);
        let json = signed.to_json();
        assert_eq!(parse(json.as_bytes()), Ok(signed.clone()));
        assert!(json.starts_with("{\n  \"format\": \"sucrose-update-signature\",\n  \"version\": 1,\n"));
        assert!(json.ends_with("}\n") && !json.contains('\r'));
        let order = [
            "\"format\"",
            "\"version\"",
            "\"release\"",
            "\"arch\"",
            "\"key\"",
            "\"assets\"",
            "\"signature\"",
        ];
        let positions: Vec<usize> = order
            .iter()
            .map(|field| json.find(field).expect("field present"))
            .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "field order: {positions:?}"
        );
        let signature = json
            .split("\"signature\": \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("signature");
        assert_eq!(signature.len(), 128);
        assert!(
            signature
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        // JSON layout never changes what is signed: the compact text of the same fields verifies too.
        let value: serde_json::Value = serde_json::from_str(&json).expect("json");
        let compact = parse(value.to_string().as_bytes()).expect("compact parses");
        assert_eq!(verify(&compact, TEST_KEYS.as_slice()), Ok(KeyRole::Active));
    }
}

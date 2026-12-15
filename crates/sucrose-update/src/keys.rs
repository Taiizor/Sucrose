//! The trusted update keys (D-12): the embedded public keys, their roles and the key id a `.sig` file names.
//!
//! A key id is the first 8 bytes of the SHA-256 of the 32-byte public key, as 16 lower-case hex characters, so the
//! signature file names its key without carrying it and a rotation through the backup key needs no code path of its
//! own: the verifier looks the id up in the set.

use sha2::{Digest, Sha256};

use crate::hex_lower;

/// What a trusted key is for (D-12): the key a release is normally signed with, or the one kept for a rotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRole {
    Active,
    Backup,
}

/// One trusted Ed25519 public key. The fields are public so that a tool (xtask) can build a set of its own, for
/// example from the committed test pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrustedKey {
    pub role: KeyRole,
    pub public: [u8; 32],
}

/// The keys a product build trusts (D-12). Empty until the maintainer's own active and backup public keys are
/// committed here at plan 05-98; an empty set refuses every update, so a build before then fails closed. A test key
/// never belongs in it (`the_release_keys_never_contain_a_test_key`).
pub const RELEASE_KEYS: &[TrustedKey] = &[];

/// The key id of a public key: the first 8 bytes of its SHA-256 as 16 lower-case hex characters.
pub fn key_id(public: &[u8; 32]) -> String {
    let digest = Sha256::digest(public);
    hex_lower(&digest.as_slice()[..8])
}

#[cfg(any(test, feature = "test-keys"))]
const FIXTURE: &str = include_str!("../tests/fixtures/test-keys.txt");

/// A `name=<64 hex>` value of the committed test key file.
#[cfg(any(test, feature = "test-keys"))]
fn fixture_value(name: &str) -> [u8; 32] {
    let found = FIXTURE
        .lines()
        .filter_map(|line| line.trim_end().strip_prefix(name)?.strip_prefix('='))
        .find_map(crate::decode_hex::<32>);
    match found {
        Some(bytes) => bytes,
        None => panic!("tests/fixtures/test-keys.txt has no valid {name}= line"),
    }
}

/// The committed test key pair (active and backup) of `tests/fixtures/test-keys.txt`. It exists only with
/// `cfg(test)` or the `test-keys` feature, which only the update-trial build enables (05-93): no release build
/// compiles it, and no release build trusts it.
#[cfg(any(test, feature = "test-keys"))]
pub static TEST_KEYS: std::sync::LazyLock<[TrustedKey; 2]> = std::sync::LazyLock::new(|| {
    [
        TrustedKey {
            role: KeyRole::Active,
            public: fixture_value("active.public"),
        },
        TrustedKey {
            role: KeyRole::Backup,
            public: fixture_value("backup.public"),
        },
    ]
});

/// The seed of a test key, so tests can sign. It exists only with `cfg(test)` or with both `test-keys` and `signing`, which no
/// release build enables.
#[cfg(any(test, all(feature = "test-keys", feature = "signing")))]
pub fn test_seed(role: KeyRole) -> [u8; 32] {
    match role {
        KeyRole::Active => fixture_value("active.seed"),
        KeyRole::Backup => fixture_value("backup.seed"),
    }
}

#[cfg(test)]
mod tests {
    use ring::signature::{Ed25519KeyPair, KeyPair};

    use super::*;

    #[test]
    fn the_release_keys_never_contain_a_test_key() {
        for release in RELEASE_KEYS {
            for test in TEST_KEYS.iter() {
                assert_ne!(release.public, test.public, "a test key is in the release set");
            }
        }
    }

    #[test]
    fn the_key_id_is_the_first_eight_bytes_of_the_sha256_of_the_key() {
        // SHA-256 of 32 zero bytes is 66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925.
        assert_eq!(key_id(&[0; 32]), "66687aadf862bd77");
        let id = key_id(&TEST_KEYS[0].public);
        assert_eq!(id.len(), 16);
        assert!(id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert_ne!(id, key_id(&TEST_KEYS[1].public));
    }

    #[test]
    fn the_fixture_public_keys_match_their_seeds() {
        for (role, key) in [(KeyRole::Active, &TEST_KEYS[0]), (KeyRole::Backup, &TEST_KEYS[1])] {
            assert_eq!(key.role, role);
            let pair = Ed25519KeyPair::from_seed_unchecked(&test_seed(role)).expect("a 32-byte seed");
            assert_eq!(pair.public_key().as_ref(), key.public.as_slice());
        }
        assert_ne!(TEST_KEYS[0].public, TEST_KEYS[1].public);
    }

    #[test]
    fn the_fixture_says_it_is_a_test_key_pair() {
        let first = FIXTURE.lines().next().unwrap_or_default();
        assert!(first.starts_with("# TEST KEY PAIR"), "first line: {first}");
    }
}

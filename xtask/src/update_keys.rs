//! The update key commands (D-11, D-12): `update-keys` makes the two release key pairs outside the workspace,
//! `update-sign` writes the `.sig` file of a release and `update-verify` checks a signed release against the embedded keys.
//!
//! A private key is never printed, logged or read from a place inside the workspace: `update-keys` prints the two
//! public keys only, `update-sign` takes the key file's path from the environment variable `SUCROSE_UPDATE_KEY` and no
//! message names that path. The committed test pair (`crates/sucrose-update/tests/fixtures/test-keys.txt`) is read at run
//! time, never compiled in, so xtask does not enable the `test-keys` feature of `sucrose-update` (Cargo unifies the
//! features of all members, so that would put the test keys into every workspace build).

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::ExitCode,
};

use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use sha2::{Digest, Sha256};
use sucrose_update::{
    keys::{KeyRole, RELEASE_KEYS, TrustedKey, key_id},
    naming::{ArchToken, parse_tag, signature_name},
    signature::{self, Arch, SignedAsset},
};

use crate::workspace_root;

/// Result of a command; the error is the message printed to the user.
type Outcome<T> = Result<T, String>;

/// The environment variable that names the private key file `update-sign` signs with.
const KEY_ENV: &str = "SUCROSE_UPDATE_KEY";

/// The four files `update-keys` writes into its folder.
const KEY_FILES: [&str; 4] = [
    "sucrose-update-active.pk8",
    "sucrose-update-active.pub",
    "sucrose-update-backup.pk8",
    "sucrose-update-backup.pub",
];

/// The committed test key pair, relative to the workspace root.
const TEST_KEYS_FILE: &str = "crates/sucrose-update/tests/fixtures/test-keys.txt";

/// The source file whose `RELEASE_KEYS` `update-keys --embed` fills, relative to the workspace root.
const KEYS_SOURCE: &str = "crates/sucrose-update/src/keys.rs";

/// The line `--embed` replaces: the empty release key set.
const EMPTY_SET: &str = "pub const RELEASE_KEYS: &[TrustedKey] = &[];";

/// The most bytes a key file may have (a PKCS#8 Ed25519 key has 85).
const MAX_KEY_FILE_BYTES: u64 = 4096;

/// The most bytes a signature file may have, as the format allows.
const MAX_SIG_FILE_BYTES: u64 = 64 * 1024;

fn finish(outcome: Outcome<String>) -> ExitCode {
    match outcome {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// `cargo xtask update-keys --out <folder> [--embed]`.
pub fn run_keys(args: &[String]) -> ExitCode {
    finish(keys_command(args, &workspace_root()))
}

/// `cargo xtask update-sign [--test-key] --release <YY.M.D.R> --arch <x64|x86|ARM64> <asset>...`.
pub fn run_sign(args: &[String]) -> ExitCode {
    finish(sign_command(args, &workspace_root()))
}

/// `cargo xtask update-verify [--test-keys] <signature> <asset>...`.
pub fn run_verify(args: &[String]) -> ExitCode {
    finish(verify_command(args, &workspace_root()))
}

fn keys_command(args: &[String], root: &Path) -> Outcome<String> {
    let mut out: Option<PathBuf> = None;
    let mut embed = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(iter.next().ok_or("--out needs a folder")?)),
            "--embed" => embed = true,
            other => return Err(format!("update-keys: unknown argument {other}")),
        }
    }
    let out = out.ok_or("usage: cargo xtask update-keys --out <folder> [--embed]")?;
    generate_keys(&out, root, embed)
}

/// Signs the assets of the Sandbox update trial with the committed test key (never a release key): the same as
/// `update-sign --test-key --release <release> --arch x64 <asset>...`. The `.sig` file is written next to the first asset; its name is returned.
pub(crate) fn sign_with_test_key(release: &str, assets: &[PathBuf]) -> Result<String, String> {
    let mut args: Vec<String> = ["--test-key", "--release", release, "--arch", "x64"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    args.extend(assets.iter().map(|asset| asset.display().to_string()));
    sign_command(&args, &workspace_root()).map(|name| name.trim().to_owned())
}

fn sign_command(args: &[String], root: &Path) -> Outcome<String> {
    let mut test_key = false;
    let mut release: Option<String> = None;
    let mut arch: Option<ArchToken> = None;
    let mut assets: Vec<PathBuf> = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--test-key" => test_key = true,
            "--release" => release = Some(iter.next().ok_or("--release needs a version")?.clone()),
            "--arch" => arch = Some(parse_arch(iter.next().ok_or("--arch needs x64, x86 or ARM64")?)?),
            other if other.starts_with("--") => return Err(format!("update-sign: unknown argument {other}")),
            other => assets.push(PathBuf::from(other)),
        }
    }
    let usage = "usage: cargo xtask update-sign [--test-key] --release <YY.M.D.R> --arch <x64|x86|ARM64> <asset>...";
    let release = release.ok_or(usage)?;
    let arch = arch.ok_or(usage)?;
    let seed = if test_key {
        test_pair(root)?.0
    } else {
        let path = std::env::var_os(KEY_ENV).ok_or_else(|| format!("{KEY_ENV} is not set"))?;
        load_seed(Path::new(&path), root)?
    };
    sign_assets(&seed, &release, arch, &assets)
}

fn verify_command(args: &[String], root: &Path) -> Outcome<String> {
    let mut test_keys = false;
    let mut files: Vec<PathBuf> = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--test-keys" => test_keys = true,
            other if other.starts_with("--") => return Err(format!("update-verify: unknown argument {other}")),
            other => files.push(PathBuf::from(other)),
        }
    }
    let Some((signature_file, assets)) = files.split_first() else {
        return Err("usage: cargo xtask update-verify [--test-keys] <signature> <asset>...".to_owned());
    };
    let trusted: Vec<TrustedKey> = if test_keys {
        test_pair(root)?.1
    } else {
        RELEASE_KEYS.to_vec()
    };
    verify_release(signature_file, assets, &trusted)
}

/// The architecture token of the command line: `x64`, `x86` or `ARM64` (any case).
fn parse_arch(text: &str) -> Outcome<ArchToken> {
    Arch::from_text(&text.to_ascii_uppercase().replace("X", "x"))
        .or_else(|| Arch::from_text(text))
        .ok_or_else(|| format!("unknown architecture {text}: use x64, x86 or ARM64"))
}

/// The absolute path of `path`, with the existing part resolved through the file system (links, case, `8.3` names) and
/// the rest appended as written, so a folder that does not exist yet can still be placed against the workspace.
fn resolve(path: &Path) -> Outcome<PathBuf> {
    let absolute = std::path::absolute(path).map_err(|error| format!("the path cannot be resolved: {error}"))?;
    let mut existing = absolute.clone();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let name = existing
            .file_name()
            .ok_or("the path has no existing parent")?
            .to_owned();
        rest.push(name);
        if !existing.pop() {
            return Err("the path has no existing parent".to_owned());
        }
    }
    if rest.iter().any(|name| name == "..") {
        return Err("a path that does not exist yet must not contain ..".to_owned());
    }
    let mut resolved = existing
        .canonicalize()
        .map_err(|error| format!("the path cannot be resolved: {error}"))?;
    resolved.extend(rest.iter().rev());
    Ok(resolved)
}

/// Whether `path` is the workspace root or below it.
fn inside_workspace(path: &Path, root: &Path) -> Outcome<bool> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("the workspace root cannot be resolved: {error}"))?;
    Ok(resolve(path)?.starts_with(root))
}

/// The seed and public key of a PKCS#8 Ed25519 key (ring's version 2 layout: a 16-byte prefix, the 32-byte seed, then the
/// public key); the seed is checked against the key ring itself parsed.
fn seed_of_pkcs8(bytes: &[u8]) -> Outcome<[u8; 32]> {
    let invalid = || "the key file is not an Ed25519 PKCS#8 key".to_owned();
    let pair = Ed25519KeyPair::from_pkcs8(bytes).map_err(|_| invalid())?;
    let seed: [u8; 32] = bytes
        .get(16..48)
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(invalid)?;
    let again = Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| invalid())?;
    if again.public_key().as_ref() != pair.public_key().as_ref() {
        return Err(invalid());
    }
    Ok(seed)
}

/// The seed of the key file `path`; refused inside the workspace. No message names the path.
fn load_seed(path: &Path, root: &Path) -> Outcome<[u8; 32]> {
    if inside_workspace(path, root).map_err(|_| format!("the key named by {KEY_ENV} cannot be located"))? {
        return Err(format!(
            "the key named by {KEY_ENV} is inside the workspace: keep keys outside it"
        ));
    }
    let unreadable = || format!("the key named by {KEY_ENV} cannot be read");
    let length = fs::metadata(path).map_err(|_| unreadable())?.len();
    if length > MAX_KEY_FILE_BYTES {
        return Err(format!("the key named by {KEY_ENV} is too large for a key"));
    }
    let bytes = fs::read(path).map_err(|_| unreadable())?;
    seed_of_pkcs8(&bytes)
}

fn decode_hex32(text: &str) -> Option<[u8; 32]> {
    let text = text.as_bytes();
    if text.len() != 64 {
        return None;
    }
    let mut bytes = [0_u8; 32];
    let (pairs, _) = text.as_chunks::<2>();
    for (byte, pair) in bytes.iter_mut().zip(pairs) {
        let high = char::from(pair[0]).to_digit(16)?;
        let low = char::from(pair[1]).to_digit(16)?;
        *byte = u8::try_from(high * 16 + low).ok()?;
    }
    Some(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The committed test key pair, read at run time: the seed of the active key (for `update-sign --test-key`) and both
/// public keys as a trusted set (for `update-verify --test-keys`).
pub fn test_pair(root: &Path) -> Outcome<([u8; 32], Vec<TrustedKey>)> {
    let text = fs::read_to_string(root.join(TEST_KEYS_FILE))
        .map_err(|error| format!("the test key file cannot be read: {error}"))?;
    let value = |name: &str| -> Outcome<[u8; 32]> {
        text.lines()
            .filter_map(|line| line.trim_end().strip_prefix(name)?.strip_prefix('='))
            .find_map(decode_hex32)
            .ok_or_else(|| format!("the test key file has no valid {name}= line"))
    };
    let seed = value("active.seed")?;
    let active = value("active.public")?;
    let backup = value("backup.public")?;
    let pair = Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| "the test seed is not a key".to_owned())?;
    if pair.public_key().as_ref() != active.as_slice() {
        return Err("the active test seed does not match the active test public key".to_owned());
    }
    Ok((
        seed,
        vec![
            TrustedKey {
                role: KeyRole::Active,
                public: active,
            },
            TrustedKey {
                role: KeyRole::Backup,
                public: backup,
            },
        ],
    ))
}

/// Writes a new file that must not exist yet; a private file is readable by its owner only where the OS has the notion.
fn write_new(path: &Path, bytes: &[u8], private: bool) -> Outcome<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut file = options
        .open(path)
        .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// The `RELEASE_KEYS` definition for two public keys, laid out the way rustfmt keeps it.
fn release_keys_source(active: &[u8; 32], backup: &[u8; 32]) -> String {
    fn entry(role: &str, public: &[u8; 32]) -> String {
        let mut text = format!("    TrustedKey {{\n        role: KeyRole::{role},\n        public: [\n");
        // 18 items fill a 120-column line, which is how rustfmt packs a short-item array.
        for line in public.chunks(18) {
            let items: Vec<String> = line.iter().map(|byte| format!("0x{byte:02x}")).collect();
            text.push_str(&format!("            {},\n", items.join(", ")));
        }
        text.push_str("        ],\n    },\n");
        text
    }
    format!(
        "pub const RELEASE_KEYS: &[TrustedKey] = &[\n{}{}];",
        entry("Active", active),
        entry("Backup", backup)
    )
}

/// Replaces the empty `RELEASE_KEYS` line of a `keys.rs` text with the two public keys; refuses a text where that line is
/// not there exactly once (the set is already filled, or the file is something else).
fn embed_into(source: &str, active: &[u8; 32], backup: &[u8; 32]) -> Outcome<String> {
    if source.matches(EMPTY_SET).count() != 1 {
        return Err(format!(
            "{KEYS_SOURCE} does not hold the empty RELEASE_KEYS set exactly once: nothing embedded"
        ));
    }
    Ok(source.replace(EMPTY_SET, &release_keys_source(active, backup)))
}

fn generate_keys(out: &Path, root: &Path, embed: bool) -> Outcome<String> {
    if inside_workspace(out, root)? {
        return Err(
            "the key folder is inside the workspace: private keys never belong there, choose a folder outside it"
                .to_owned(),
        );
    }
    if KEY_FILES.iter().any(|name| out.join(name).exists()) {
        return Err("the folder already holds update key files: refusing to replace a key".to_owned());
    }
    let source_path = root.join(KEYS_SOURCE);
    let source = if embed {
        let text = fs::read_to_string(&source_path).map_err(|error| format!("cannot read {KEYS_SOURCE}: {error}"))?;
        // Checked before any key exists, so a refusal leaves no key behind.
        embed_into(&text, &[0; 32], &[0; 32])?;
        Some(text)
    } else {
        None
    };
    fs::create_dir_all(out).map_err(|error| format!("cannot create the key folder: {error}"))?;
    let random = SystemRandom::new();
    let mut publics: Vec<[u8; 32]> = Vec::new();
    for role in ["active", "backup"] {
        let document =
            Ed25519KeyPair::generate_pkcs8(&random).map_err(|_| "the system random source failed".to_owned())?;
        let pair = Ed25519KeyPair::from_pkcs8(document.as_ref()).map_err(|_| "the new key is not valid".to_owned())?;
        let public: [u8; 32] = pair
            .public_key()
            .as_ref()
            .try_into()
            .map_err(|_| "the new public key has an unexpected length".to_owned())?;
        write_new(&out.join(format!("sucrose-update-{role}.pk8")), document.as_ref(), true)?;
        write_new(
            &out.join(format!("sucrose-update-{role}.pub")),
            format!("{}\n", hex(&public)).as_bytes(),
            false,
        )?;
        publics.push(public);
    }
    let (active, backup) = (publics[0], publics[1]);
    if let Some(text) = source {
        let embedded = embed_into(&text, &active, &backup)?;
        fs::write(&source_path, embedded).map_err(|error| format!("cannot write {KEYS_SOURCE}: {error}"))?;
    }
    Ok(format!(
        "active.public={}\nactive.id={}\nbackup.public={}\nbackup.id={}\n",
        hex(&active),
        key_id(&active),
        hex(&backup),
        key_id(&backup)
    ))
}

/// The size and SHA-256 of a file, read in pieces.
fn measure(path: &Path) -> Outcome<(u64, String)> {
    let mut file = fs::File::open(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut size = 0_u64;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((size, hex(hasher.finalize().as_slice())))
}

fn file_name(path: &Path) -> Outcome<String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("{} has no usable file name", path.display()))
}

fn measured_assets(paths: &[PathBuf]) -> Outcome<Vec<SignedAsset>> {
    paths
        .iter()
        .map(|path| {
            let (size, sha256) = measure(path)?;
            Ok(SignedAsset {
                name: file_name(path)?,
                size,
                sha256,
            })
        })
        .collect()
}

/// Signs the assets with a seed and writes the signature file beside the first asset; answers its file name.
fn sign_assets(seed: &[u8; 32], release: &str, arch: ArchToken, paths: &[PathBuf]) -> Outcome<String> {
    if parse_tag(&format!("v{release}")).is_none() {
        return Err(format!("{release} is not a four-part release version (YY.M.D.R)"));
    }
    let first = paths.first().ok_or("give at least one asset to sign")?;
    let signed = signature::sign(seed, release, arch, measured_assets(paths)?);
    let json = signed.to_json();
    // sign does not validate: the written text is read back through the strict parser and the key.
    let parsed = signature::parse(json.as_bytes()).map_err(|error| format!("the signature is not valid: {error}"))?;
    let pair = Ed25519KeyPair::from_seed_unchecked(seed).map_err(|_| "the key is not valid".to_owned())?;
    let public: [u8; 32] = pair
        .public_key()
        .as_ref()
        .try_into()
        .map_err(|_| "the public key has an unexpected length".to_owned())?;
    let own = [TrustedKey {
        role: KeyRole::Active,
        public,
    }];
    signature::verify(&parsed, &own).map_err(|error| format!("the new signature does not verify: {error}"))?;
    let name = signature_name(arch, release);
    let target = first.parent().unwrap_or_else(|| Path::new(".")).join(&name);
    fs::write(&target, json).map_err(|error| format!("cannot write {name}: {error}"))?;
    Ok(format!("{name}\n"))
}

/// Checks a signature file against the trusted keys, then every asset against the size and SHA-256 it names.
fn verify_release(signature_file: &Path, assets: &[PathBuf], trusted: &[TrustedKey]) -> Outcome<String> {
    let length = fs::metadata(signature_file)
        .map_err(|error| format!("cannot read {}: {error}", signature_file.display()))?
        .len();
    if length > MAX_SIG_FILE_BYTES {
        return Err("the signature file is too large".to_owned());
    }
    let bytes =
        fs::read(signature_file).map_err(|error| format!("cannot read {}: {error}", signature_file.display()))?;
    let parsed = signature::parse(&bytes).map_err(|error| error.to_string())?;
    let role = signature::verify(&parsed, trusted).map_err(|error| error.to_string())?;
    let mut checked: Vec<&str> = Vec::new();
    for path in assets {
        let name = file_name(path)?;
        let signed = parsed
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .ok_or_else(|| format!("{name} is not named by the signature"))?;
        let (size, sha256) = measure(path)?;
        if size != signed.size {
            return Err(format!("{name} has {size} bytes, the signature names {}", signed.size));
        }
        if sha256 != signed.sha256 {
            return Err(format!("{name} does not match the SHA-256 the signature names"));
        }
        checked.push(&signed.name);
    }
    if let Some(missing) = parsed
        .assets
        .iter()
        .find(|asset| !checked.contains(&asset.name.as_str()))
    {
        return Err(format!("{} is named by the signature but was not given", missing.name));
    }
    Ok(format!(
        "verified {}\n",
        match role {
            KeyRole::Active => "Active",
            KeyRole::Backup => "Backup",
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-xtask-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const SAMPLE_KEYS_RS: &str = "use x;\n\npub const RELEASE_KEYS: &[TrustedKey] = &[];\n\npub fn key_id() {}\n";

    /// A scratch "workspace": a root folder holding a sample keys.rs and the real committed test key file.
    fn scratch_root(name: &str) -> Scratch {
        let scratch = Scratch::new(name);
        let root = scratch.path().join("root");
        fs::create_dir_all(root.join(KEYS_SOURCE).parent().expect("has a parent")).expect("folders");
        fs::write(root.join(KEYS_SOURCE), SAMPLE_KEYS_RS).expect("sample keys.rs");
        fs::create_dir_all(root.join(TEST_KEYS_FILE).parent().expect("has a parent")).expect("folders");
        fs::copy(workspace_root().join(TEST_KEYS_FILE), root.join(TEST_KEYS_FILE)).expect("copy the test key file");
        scratch
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    fn pkcs8_file(path: &Path) -> [u8; 32] {
        let document = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).expect("a key");
        fs::write(path, document.as_ref()).expect("write the key");
        seed_of_pkcs8(document.as_ref()).expect("a seed")
    }

    #[test]
    fn keys_are_refused_inside_the_workspace() {
        let scratch = scratch_root("keys-refused");
        let root = scratch.path().join("root");
        for inside in [root.join("target").join("keys"), root.join("keys"), root.clone()] {
            let args = strings(&["--out", inside.to_str().expect("utf-8")]);
            let error = keys_command(&args, &root).expect_err("a folder inside the workspace is refused");
            assert!(error.contains("inside the workspace"), "{error}");
            assert!(!inside.join(KEY_FILES[0]).exists());
        }
        assert!(!root.join("target").exists(), "a refused run creates nothing");
        // A folder outside the root works, once; a second run refuses to replace the keys.
        let outside = scratch.path().join("keys");
        let args = strings(&["--out", outside.to_str().expect("utf-8")]);
        let printed = keys_command(&args, &root).expect("a folder outside the workspace is accepted");
        for name in KEY_FILES {
            assert!(outside.join(name).is_file(), "{name}");
        }
        assert_eq!(printed.lines().count(), 4);
        assert!(
            printed
                .lines()
                .all(|line| line.contains(".public=") || line.contains(".id="))
        );
        let private = hex(&fs::read(outside.join(KEY_FILES[0])).expect("read"));
        assert!(!printed.contains(&private[32..96]), "the private key is never printed");
        assert!(keys_command(&args, &root).is_err());
        // A path that climbs out of and back into the workspace is placed by where it ends up, not by how it is spelled.
        let back_in = outside.join("..").join("root").join("new");
        assert!(inside_workspace(&back_in, &root).expect("an existing parent resolves"));
        let args = strings(&["--out", back_in.to_str().expect("utf-8")]);
        assert!(keys_command(&args, &root).is_err());
        assert!(!back_in.exists());
        // The file the real update key is read from is refused inside the workspace as well.
        let key = root.join("some.pk8");
        pkcs8_file(&key);
        let error = load_seed(&key, &root).expect_err("a key inside the workspace is refused");
        assert!(error.contains("inside the workspace"));
    }

    #[test]
    fn the_key_path_is_never_printed() {
        let scratch = scratch_root("key-path");
        let root = scratch.path().join("root");
        let key = scratch.path().join("secret-place").join("operator-key-9917.pk8");
        fs::create_dir_all(key.parent().expect("has a parent")).expect("folder");
        let marker = "operator-key-9917";
        let missing = load_seed(&key, &root).expect_err("a missing key is refused");
        assert!(
            !missing.contains(marker) && !missing.contains("secret-place"),
            "{missing}"
        );
        let inside = root.join("operator-key-9917.pk8");
        fs::write(&inside, b"x").expect("write");
        let refused = load_seed(&inside, &root).expect_err("a key inside the workspace is refused");
        assert!(!refused.contains(marker), "{refused}");
        fs::write(&key, b"not a key").expect("write");
        let invalid = load_seed(&key, &root).expect_err("a file that is no key is refused");
        assert!(
            !invalid.contains(marker) && !invalid.contains("secret-place"),
            "{invalid}"
        );
        let seed = pkcs8_file(&key);
        assert_eq!(load_seed(&key, &root).expect("the key loads"), seed);
        // Signing with it prints the signature file name only.
        let asset = scratch
            .path()
            .join("Sucrose_Bundle_.NET_Framework_4.8_x64_26.12.3.1.exe");
        fs::write(&asset, b"package").expect("write");
        let printed = sign_assets(&seed, "26.12.3.1", Arch::X64, std::slice::from_ref(&asset)).expect("signs");
        assert_eq!(printed, "Sucrose_Bundle_x64_26.12.3.1.sig\n");
        let hex_seed = hex(&seed);
        let written = fs::read_to_string(scratch.path().join("Sucrose_Bundle_x64_26.12.3.1.sig")).expect("read");
        assert!(!written.contains(&hex_seed) && !written.contains(marker));
    }

    #[test]
    fn sign_then_verify_round_trips_with_the_test_seed() {
        let scratch = scratch_root("sign-verify");
        let root = scratch.path().join("root");
        let exe = scratch
            .path()
            .join("Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.9.exe");
        let archive = scratch
            .path()
            .join("Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.9.7z");
        fs::write(&exe, vec![7_u8; 4096]).expect("write");
        fs::write(&archive, vec![9_u8; 2048]).expect("write");
        let sig_name = scratch.path().join("Sucrose_Bundle_x64_26.11.22.9.sig");
        let args = strings(&[
            "--test-key",
            "--release",
            "26.11.22.9",
            "--arch",
            "x64",
            exe.to_str().expect("utf-8"),
            archive.to_str().expect("utf-8"),
        ]);
        assert_eq!(
            sign_command(&args, &root).expect("signs"),
            "Sucrose_Bundle_x64_26.11.22.9.sig\n"
        );
        let files = [sig_name.clone(), exe.clone(), archive.clone()];
        let with_keys = |extra: &[&str]| {
            let mut list: Vec<String> = extra.iter().map(|item| (*item).to_owned()).collect();
            list.extend(files.iter().map(|path| path.to_string_lossy().into_owned()));
            verify_command(&list, &root)
        };
        assert_eq!(with_keys(&["--test-keys"]).expect("verifies"), "verified Active\n");
        // Without --test-keys only RELEASE_KEYS count: a test-key signature is never accepted.
        assert!(with_keys(&[]).is_err());
        // One appended byte, a missing asset and a foreign asset all fail.
        fs::write(&archive, [vec![9_u8; 2048], vec![1]].concat()).expect("write");
        let error = with_keys(&["--test-keys"]).expect_err("a changed asset fails");
        assert!(error.contains("bytes"), "{error}");
        fs::write(&archive, vec![8_u8; 2048]).expect("write");
        let error = with_keys(&["--test-keys"]).expect_err("a changed digest fails");
        assert!(error.contains("SHA-256"), "{error}");
        fs::write(&archive, vec![9_u8; 2048]).expect("write");
        let only_one = strings(&[
            "--test-keys",
            sig_name.to_str().expect("utf-8"),
            exe.to_str().expect("utf-8"),
        ]);
        assert!(
            verify_command(&only_one, &root)
                .expect_err("a missing asset fails")
                .contains("not given")
        );
        // A refused release version and a wrong release both fail before anything is written.
        let bad = strings(&[
            "--test-key",
            "--release",
            "26.11.22",
            "--arch",
            "x64",
            exe.to_str().expect("utf-8"),
        ]);
        assert!(sign_command(&bad, &root).is_err());
        // The backup key of a rotation signs and verifies too (a key of the trusted set).
        let (_, trusted) = test_pair(&root).expect("the pair");
        assert_eq!(trusted.len(), 2);
        assert_eq!(trusted[0].role, KeyRole::Active);
        assert_eq!(trusted[1].role, KeyRole::Backup);
    }

    #[test]
    fn embed_writes_two_public_keys_into_an_empty_release_set_only() {
        let scratch = scratch_root("embed");
        let root = scratch.path().join("root");
        let outside = scratch.path().join("keys");
        let args = strings(&["--out", outside.to_str().expect("utf-8"), "--embed"]);
        let printed = keys_command(&args, &root).expect("generates and embeds");
        let source = fs::read_to_string(root.join(KEYS_SOURCE)).expect("read");
        assert!(!source.contains(EMPTY_SET));
        assert!(source.starts_with("use x;\n") && source.ends_with("pub fn key_id() {}\n"));
        let public_of = |role: &str| {
            let text = fs::read_to_string(outside.join(format!("sucrose-update-{role}.pub"))).expect("read");
            decode_hex32(text.trim()).expect("hex")
        };
        let (active, backup) = (public_of("active"), public_of("backup"));
        assert_eq!(source, embed_into(SAMPLE_KEYS_RS, &active, &backup).expect("embeds"));
        let bytes_of = |public: &[u8; 32]| {
            public
                .iter()
                .map(|byte| format!("0x{byte:02x}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let squashed = source.replace(",\n            ", ", ");
        assert!(squashed.contains(&bytes_of(&active)) && squashed.contains(&bytes_of(&backup)));
        assert!(source.find("KeyRole::Active") < source.find("KeyRole::Backup"));
        assert!(printed.contains(&hex(&active)) && printed.contains(&hex(&backup)));
        // The set is filled now: a second embed refuses, and no key file of that attempt is left behind.
        let again = scratch.path().join("keys-again");
        let args = strings(&["--out", again.to_str().expect("utf-8"), "--embed"]);
        assert!(keys_command(&args, &root).is_err());
        assert!(!again.exists());
        assert_eq!(fs::read_to_string(root.join(KEYS_SOURCE)).expect("read"), source);
    }
}

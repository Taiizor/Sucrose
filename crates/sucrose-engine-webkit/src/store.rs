//! Which lasting data store of WKWebView a renderer opens. WebKit keeps such a store below `~/Library/WebKit`, not in
//! a folder of the caller's choice, and finds it again by a UUID. That UUID lives in the data folder, in
//! `<data>/Web/WebKit/Store.id` (06-CONTEXT D-57 (3)), so a second data folder never opens the store of the first and a
//! renamed home folder keeps its data. No store is ever removed here: a Store.id that is missing may belong to another
//! data folder. Plain file code, tested on every OS.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

use sucrose_engine_web::profile::{ProfileKind, ProfileLease};

/// The file in the persistent profile folder that holds the identifier.
pub const FILE: &str = "Store.id";

/// The data store a page runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataStore {
    /// The lasting store with this identifier: what a page keeps is there at the next start.
    Persistent([u8; 16]),
    /// A store that keeps nothing.
    Ephemeral,
}

/// The file the new identifier is written into before it takes the place of [`FILE`].
const NEW_FILE: &str = "Store.id.tmp";

/// More bytes than any Store.id with a few blanks has; a longer file holds no identifier.
const MOST_BYTES: u64 = 128;

/// The names tried for something that is set aside.
const MOST_ASIDE: u32 = 1000;

impl DataStore {
    /// The store of a renderer that holds `lease`: only the holder of the persistent profile reads Store.id, or writes it
    /// with what `fresh` gives. Without a usable Store.id, and without the persistent profile, the page runs with the
    /// store that keeps nothing.
    #[must_use]
    pub fn for_lease(lease: Option<&ProfileLease>, fresh: impl FnOnce() -> [u8; 16]) -> Self {
        let Some(lease) = lease.filter(|lease| lease.kind == ProfileKind::Persistent) else {
            return Self::Ephemeral;
        };
        match identifier(&lease.path, fresh) {
            Ok(id) => Self::Persistent(id),
            Err(error) => {
                tracing::warn!(
                    kind = ?error.kind(),
                    "the identifier of the web data store cannot be read or written, the page keeps nothing this run"
                );
                Self::Ephemeral
            }
        }
    }

    /// The kind of profile the page really gets.
    #[must_use]
    pub fn kind(&self) -> ProfileKind {
        match self {
            Self::Persistent(_) => ProfileKind::Persistent,
            Self::Ephemeral => ProfileKind::Ephemeral,
        }
    }
}

/// The canonical 36 character form of an identifier.
#[must_use]
pub fn text(id: &[u8; 16]) -> String {
    let hex = format!("{:032x}", u128::from_be_bytes(*id));
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// The identifier `text` holds: the canonical form in any case, surrounding blanks ignored. `None` for any other text
/// and for the numbers 0 and 1, which WebKit does not take as the identifier of a store.
#[must_use]
pub fn parse(text: &str) -> Option<[u8; 16]> {
    let text = text.trim().as_bytes();
    if text.len() != 36 {
        return None;
    }
    let mut value = 0_u128;
    for (at, byte) in text.iter().enumerate() {
        if matches!(at, 8 | 13 | 18 | 23) {
            if *byte != b'-' {
                return None;
            }
        } else {
            value = (value << 4) | u128::from(char::from(*byte).to_digit(16)?);
        }
    }
    Some(value.to_be_bytes()).filter(usable)
}

/// Whether WebKit takes `id` as the identifier of a store. The numbers 0 and 1 mean "no UUID" to it: it answers them
/// with an Objective-C exception, which would end the renderer at every start.
fn usable(id: &[u8; 16]) -> bool {
    u128::from_be_bytes(*id) > 1
}

/// What lies where Store.id belongs.
enum Kept {
    Identifier([u8; 16]),
    Nothing,
    /// A file without a usable identifier.
    Damaged,
    /// A folder, or anything else that is no file.
    NotAFile,
}

fn look(place: &Path) -> io::Result<Kept> {
    match fs::metadata(place) {
        Ok(metadata) if !metadata.is_file() => return Ok(Kept::NotAFile),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Kept::Nothing),
        Err(error) => return Err(error),
    }
    let mut bytes = Vec::new();
    File::open(place)?.take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
    let identifier = std::str::from_utf8(&bytes)
        .ok()
        .filter(|_| bytes.len() as u64 <= MOST_BYTES)
        .and_then(parse);
    Ok(identifier.map_or(Kept::Damaged, Kept::Identifier))
}

/// The identifier kept in `folder`; when there is none, what `fresh` gives is written and kept from then on. A Store.id
/// without a usable identifier is replaced, and something in its place that is no file is renamed and stays in the
/// folder, both with a warning.
///
/// # Errors
/// Any I/O error of reading a Store.id that is there, or of writing the new one; the file is then left as it is.
/// [`io::ErrorKind::InvalidInput`] when `fresh` gives an identifier WebKit does not take.
pub fn identifier(folder: &Path, fresh: impl FnOnce() -> [u8; 16]) -> io::Result<[u8; 16]> {
    let place = folder.join(FILE);
    let kept = look(&place)?;
    if let Kept::Identifier(id) = kept {
        return Ok(id);
    }
    let id = fresh();
    if !usable(&id) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let staged = folder.join(NEW_FILE);
    let mut file = File::create(&staged)?;
    file.write_all(format!("{}\n", text(&id)).as_bytes())?;
    file.sync_all()?;
    drop(file);
    if matches!(kept, Kept::NotAFile) {
        set_aside(folder, &place)?;
    }
    fs::rename(&staged, &place)?;
    match kept {
        Kept::Damaged => tracing::warn!(
            "the identifier of the web data store was unusable and is replaced, the page starts without its old data"
        ),
        Kept::NotAFile => tracing::warn!(
            "something that is no file lay in the place of the web data store's identifier and is set aside, the page \
             starts without its old data"
        ),
        Kept::Identifier(_) | Kept::Nothing => {}
    }
    Ok(id)
}

/// Renames what lies at `place` to the first free name of Store.id.old, Store.id.2.old and so on. Nothing is deleted.
fn set_aside(folder: &Path, place: &Path) -> io::Result<()> {
    for number in 1..=MOST_ASIDE {
        let name = match number {
            1 => format!("{FILE}.old"),
            _ => format!("{FILE}.{number}.old"),
        };
        let aside = folder.join(name);
        match fs::symlink_metadata(&aside) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return fs::rename(place, aside),
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        path::PathBuf,
        process,
        sync::atomic::{AtomicU32, Ordering},
        time::Duration,
    };

    use sucrose_engine_web::profile;

    use super::*;

    const FIRST: [u8; 16] = [0x11; 16];
    const SECOND: [u8; 16] = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
    ];

    /// A folder of this process and this use, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!("sucrose-webkit-store-{}-{number}", process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("the temporary folder can be written");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A fresh identifier nothing may ask for.
    fn none_wanted() -> [u8; 16] {
        panic!("a fresh identifier was asked for although one is kept")
    }

    #[test]
    fn a_new_store_identifier_is_written_once_and_kept() {
        let scratch = Scratch::new();
        let file = scratch.0.join(FILE);

        assert_eq!(identifier(&scratch.0, || SECOND).expect("written"), SECOND);
        assert_eq!(
            fs::read_to_string(&file).expect("the file").trim(),
            "01234567-89ab-cdef-fedc-ba9876543210"
        );
        assert_eq!(identifier(&scratch.0, none_wanted).expect("read"), SECOND);

        // Any case and surrounding blanks are read; the file is left as it is.
        let by_hand = "  01234567-89AB-CDEF-FEDC-BA9876543210\r\n\n";
        fs::write(&file, by_hand).expect("write");
        assert_eq!(identifier(&scratch.0, none_wanted).expect("read"), SECOND);
        assert_eq!(fs::read_to_string(&file).expect("the file"), by_hand);
    }

    #[test]
    fn a_damaged_store_identifier_is_replaced() {
        for damaged in [
            "no identifier",
            "",
            "00000000-0000-0000-0000-000000000000",
            "00000000-0000-0000-0000-000000000001",
            "0123456789abcdeffedcba9876543210",
            "01234567-89ab-cdef-fedc-ba987654321g",
            "01234567-89ab-cdef-fedc-ba98765432100",
        ] {
            let scratch = Scratch::new();
            fs::write(scratch.0.join(FILE), damaged).expect("write");

            assert_eq!(
                identifier(&scratch.0, || FIRST).expect("replaced"),
                FIRST,
                "{damaged:?}"
            );
            assert_eq!(identifier(&scratch.0, none_wanted).expect("read"), FIRST, "{damaged:?}");
        }
    }

    /// WebKit takes neither of the two, so none is written; the next one up is an identifier like any other.
    #[test]
    fn a_fresh_identifier_webkit_does_not_take_is_not_written() {
        for number in [0_u128, 1] {
            let scratch = Scratch::new();
            let refused = identifier(&scratch.0, || number.to_be_bytes()).expect_err("no identifier");
            assert_eq!(refused.kind(), io::ErrorKind::InvalidInput, "{number}");
            assert!(!scratch.0.join(FILE).exists(), "{number}");
        }
        let scratch = Scratch::new();
        let two = 2_u128.to_be_bytes();
        assert_eq!(identifier(&scratch.0, || two).expect("written"), two);
        assert_eq!(identifier(&scratch.0, none_wanted).expect("read"), two);
    }

    #[test]
    fn a_folder_in_its_place_is_set_aside_and_the_new_identifier_is_kept() {
        let scratch = Scratch::new();
        let place = scratch.0.join(FILE);
        fs::create_dir_all(&place).expect("a folder in its place");
        fs::write(place.join("kept.txt"), "kept").expect("a file in it");

        assert_eq!(identifier(&scratch.0, || FIRST).expect("set aside"), FIRST);
        let aside = scratch.0.join("Store.id.old").join("kept.txt");
        assert_eq!(fs::read_to_string(&aside).expect("the file is still there"), "kept");
        assert_eq!(identifier(&scratch.0, none_wanted).expect("read"), FIRST);

        // A second folder takes the next free name and the first one stays.
        fs::remove_file(&place).expect("remove the identifier");
        fs::create_dir_all(place.join("second")).expect("another folder");
        assert_eq!(identifier(&scratch.0, || SECOND).expect("set aside"), SECOND);
        assert!(scratch.0.join("Store.id.2.old").join("second").is_dir());
        assert!(aside.is_file());
    }

    #[test]
    fn the_identifier_belongs_to_its_folder() {
        let (one, two) = (Scratch::new(), Scratch::new());

        identifier(&one.0, || FIRST).expect("first folder");
        identifier(&two.0, || SECOND).expect("second folder");

        assert_eq!(identifier(&one.0, none_wanted).expect("read"), FIRST);
        assert_eq!(identifier(&two.0, none_wanted).expect("read"), SECOND);
    }

    #[test]
    fn only_the_holder_of_the_persistent_profile_opens_a_store() {
        let scratch = Scratch::new();
        let (web, ephemeral) = (scratch.0.join("Web"), scratch.0.join("Ephemeral"));
        let lease = |slot, wanted| {
            profile::acquire(&web, "WebKit", &ephemeral, slot, wanted, Duration::ZERO).expect("a profile folder")
        };
        let file = web.join("WebKit").join(FILE);

        assert_eq!(DataStore::for_lease(None, none_wanted), DataStore::Ephemeral);
        let unasked = lease(1, ProfileKind::Ephemeral);
        assert_eq!(DataStore::for_lease(Some(&unasked), none_wanted), DataStore::Ephemeral);
        assert!(!file.exists() && !unasked.path.join(FILE).exists());

        let holder = lease(0, ProfileKind::Persistent);
        assert_eq!(
            DataStore::for_lease(Some(&holder), || FIRST),
            DataStore::Persistent(FIRST)
        );
        assert!(file.is_file());
        // The second renderer finds the lock held.
        let other = lease(2, ProfileKind::Persistent);
        assert_eq!(DataStore::for_lease(Some(&other), none_wanted), DataStore::Ephemeral);
        assert!(!other.path.join(FILE).exists());

        // A profile folder that takes no Store.id: the page runs with the store that keeps nothing.
        fs::remove_file(&file).expect("remove the identifier");
        fs::create_dir_all(web.join("WebKit").join("Store.id.tmp")).expect("in the way of the write");
        assert_eq!(DataStore::for_lease(Some(&holder), || SECOND), DataStore::Ephemeral);
        assert!(!file.exists());
    }
}

//! Which lasting data store of WKWebView a renderer opens. WebKit keeps such a store below `~/Library/WebKit`, not in
//! a folder of the caller's choice, and finds it again by a UUID. That UUID lives in the data folder, in
//! `<data>/Web/WebKit/Store.id` (06-CONTEXT D-57 (3)), so a second data folder never opens the store of the first and a
//! renamed home folder keeps its data. No store is ever removed here: a Store.id that is missing may belong to another
//! data folder. Plain file code, tested on every OS.

use std::{io, path::Path};

use sucrose_engine_web::profile::ProfileLease;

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

impl DataStore {
    /// The store of a renderer that holds `lease`.
    #[must_use]
    pub fn for_lease(_lease: Option<&ProfileLease>, _fresh: impl FnOnce() -> [u8; 16]) -> Self {
        Self::Ephemeral
    }
}

/// The identifier kept in `folder`.
///
/// # Errors
/// Any I/O error of reading or writing `Store.id`.
pub fn identifier(_folder: &Path, _fresh: impl FnOnce() -> [u8; 16]) -> io::Result<[u8; 16]> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        path::PathBuf,
        process,
        sync::atomic::{AtomicU32, Ordering},
        time::Duration,
    };

    use sucrose_engine_web::profile::{self, ProfileKind};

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

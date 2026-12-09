//! The folder guard of Web and Application themes (THEM-01, D-25): such a theme copies the whole folder of the picked file, so a
//! pick inside a drive root, the profile, the Desktop, the Documents, the Downloads, a Program Files or the Windows folder, or inside
//! a folder that is too big, must not copy anything.
//!
//! [`scan_folder`] answers [`GuardOutcome::Ready`], [`GuardOutcome::Large`] (warn, still allowed) or [`GuardOutcome::Refused`]. The names
//! are refused first, from the path alone, before a single entry of the folder is listed; the walk then counts files and bytes
//! without following a junction or a symbolic link and stops as soon as a refusal limit is passed. The OS knowledge (where the
//! known folders are) is not here: the caller passes a [`KnownFolders`] value that sucrose-platform filled.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use serde::{Deserialize, Serialize};

/// A folder the guard refuses by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFolder {
    /// The user's profile folder.
    Profile,
    /// The Desktop.
    Desktop,
    /// The Documents folder.
    Documents,
    /// The Downloads folder.
    Downloads,
    /// A Program Files folder (the 64-bit or the 32-bit one).
    ProgramFiles,
    /// The Windows folder.
    Windows,
}

/// The folders of this OS the guard refuses by name, as sucrose-platform lists them. A subfolder of one of them is allowed; the
/// folder itself is not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownFolders {
    /// Each folder with what it is.
    pub entries: Vec<(PathBuf, KnownFolder)>,
    /// Whether the OS compares paths without regard to letter case (Windows does).
    pub case_insensitive: bool,
}

impl KnownFolders {
    /// The folders listed as `kind`.
    pub fn get(&self, kind: KnownFolder) -> impl Iterator<Item = &Path> {
        self.entries
            .iter()
            .filter(move |(_, one)| *one == kind)
            .map(|(path, _)| path.as_path())
    }

    /// What the folder at the normalized path is, when it is one of the listed.
    fn find(&self, path: &Path) -> Option<KnownFolder> {
        let wanted = self.key(path);
        self.entries
            .iter()
            .find(|(known, _)| self.key(&plain(&lexical(known))) == wanted)
            .map(|(_, kind)| *kind)
    }

    /// The components of a path as the comparison sees them.
    fn key(&self, path: &Path) -> Vec<String> {
        path.components()
            .map(|part| {
                let text = part.as_os_str().to_string_lossy();
                if self.case_insensitive {
                    text.to_lowercase()
                } else {
                    text.into_owned()
                }
            })
            .collect()
    }
}

/// How big a folder may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuardLimits {
    /// Above this many bytes the folder is large (a warning).
    pub large_bytes: u64,
    /// Above this many files the folder is large.
    pub large_files: u64,
    /// Above this many bytes the folder is refused.
    pub refuse_bytes: u64,
    /// Above this many files the folder is refused.
    pub refuse_files: u64,
}

impl GuardLimits {
    /// The limits of D-25 (05-RESEARCH T9): 512 MiB and 2,000 files warn, 2 GiB and 20,000 files refuse.
    pub const DEFAULT: Self = Self {
        large_bytes: 536_870_912,
        large_files: 2_000,
        refuse_bytes: 2_147_483_648,
        refuse_files: 20_000,
    };
}

/// Why a folder is refused.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardRefusal {
    /// The folder is a whole drive (a filesystem root).
    Drive,
    /// The folder is the user's profile folder.
    Profile,
    /// The folder is the Desktop.
    Desktop,
    /// The folder is the Documents folder.
    Documents,
    /// The folder is the Downloads folder.
    Downloads,
    /// The folder is a Program Files folder.
    ProgramFiles,
    /// The folder is the Windows folder.
    Windows,
    /// The folder holds more than the limit; the walk stopped at this many bytes.
    TooLarge {
        /// The bytes counted when the walk stopped.
        bytes: u64,
    },
    /// The folder holds more files than the limit; the walk stopped at this many.
    TooMany {
        /// The files counted when the walk stopped.
        files: u64,
    },
}

impl From<KnownFolder> for GuardRefusal {
    fn from(kind: KnownFolder) -> Self {
        match kind {
            KnownFolder::Profile => Self::Profile,
            KnownFolder::Desktop => Self::Desktop,
            KnownFolder::Documents => Self::Documents,
            KnownFolder::Downloads => Self::Downloads,
            KnownFolder::ProgramFiles => Self::ProgramFiles,
            KnownFolder::Windows => Self::Windows,
        }
    }
}

/// What the guard says about a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardOutcome {
    /// The folder may be copied.
    Ready {
        /// The files in it.
        files: u64,
        /// Their size in bytes.
        bytes: u64,
    },
    /// The folder may be copied but is big: the person is warned first.
    Large {
        /// The files in it.
        files: u64,
        /// Their size in bytes.
        bytes: u64,
    },
    /// The folder is not copied.
    Refused(GuardRefusal),
}

/// Why a scan gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    /// The scan was stopped by its cancel flag.
    #[error("the scan was stopped")]
    Cancelled,
    /// The folder or something in it cannot be read.
    #[error("the folder cannot be read: {0}")]
    Unreadable(#[source] io::Error),
}

/// What an entry of a folder is, for the walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dir,
    File,
    /// A link or anything else: neither counted nor entered.
    Other,
}

/// One entry of a folder.
struct Item {
    path: PathBuf,
    kind: Kind,
    len: u64,
}

/// The entries of one folder, one at a time.
type Listing = Box<dyn Iterator<Item = io::Result<Item>>>;

/// Lists a folder from the file system. The type of an entry is its own, so a junction or a symbolic link is [`Kind::Other`].
fn list_dir(path: &Path) -> io::Result<Listing> {
    let entries = fs::read_dir(path)?;
    Ok(Box::new(entries.map(|entry| {
        let entry = entry?;
        let kind = entry.file_type()?;
        let (kind, len) = if kind.is_dir() {
            (Kind::Dir, 0)
        } else if kind.is_file() {
            (Kind::File, entry.metadata()?.len())
        } else {
            (Kind::Other, 0)
        };
        Ok(Item {
            path: entry.path(),
            kind,
            len,
        })
    })))
}

/// The path made absolute and folded without touching the file system: a `.` part goes, a `..` part removes the part before it.
fn lexical(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut folded = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if folded.parent().is_some() {
                    folded.pop();
                }
            }
            other => folded.push(other.as_os_str()),
        }
    }
    folded
}

/// The path without the verbatim prefix the OS gives a resolved path, so it compares with the plain paths of the known folders.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

/// Why the folder at the normalized path is refused by its name, if it is.
fn refused_by_name(path: &Path, known: &KnownFolders) -> Option<GuardRefusal> {
    if path.parent().is_none() {
        return Some(GuardRefusal::Drive);
    }
    known.find(path).map(GuardRefusal::from)
}

/// Checks the folder `dir`: refuses a root and every folder of `known` by name before anything is listed (a subfolder of one is
/// allowed), then counts its files and bytes under `limits`, never following a link, and stops as soon as a refusal limit is passed.
/// `cancel` is read before each entry.
///
/// # Errors
/// [`GuardError::Cancelled`] when the flag was set; [`GuardError::Unreadable`] when the folder or something in it cannot be read
/// (the name checks have passed by then).
pub fn scan_folder(
    dir: &Path,
    known: &KnownFolders,
    limits: GuardLimits,
    cancel: &AtomicBool,
) -> Result<GuardOutcome, GuardError> {
    scan_with(dir, known, limits, cancel, &|path| fs::canonicalize(path), &list_dir)
}

/// [`scan_folder`] with how a path is resolved and how a folder is listed given, so a test can prove that nothing is listed before a
/// refusal.
fn scan_with(
    dir: &Path,
    known: &KnownFolders,
    limits: GuardLimits,
    cancel: &AtomicBool,
    resolve: &dyn Fn(&Path) -> io::Result<PathBuf>,
    list: &dyn Fn(&Path) -> io::Result<Listing>,
) -> Result<GuardOutcome, GuardError> {
    // The name as given, then the folder it really is (a junction in the path would otherwise hide a Desktop).
    let given = lexical(dir);
    if let Some(refusal) = refused_by_name(&given, known) {
        return Ok(GuardOutcome::Refused(refusal));
    }
    let resolved = plain(&resolve(&given).map_err(GuardError::Unreadable)?);
    if let Some(refusal) = refused_by_name(&resolved, known) {
        return Ok(GuardOutcome::Refused(refusal));
    }
    let (mut files, mut bytes) = (0_u64, 0_u64);
    let mut pending = vec![resolved];
    while let Some(folder) = pending.pop() {
        for item in list(&folder).map_err(GuardError::Unreadable)? {
            if cancel.load(Ordering::Relaxed) {
                return Err(GuardError::Cancelled);
            }
            let item = item.map_err(GuardError::Unreadable)?;
            match item.kind {
                Kind::Dir => pending.push(item.path),
                Kind::File => {
                    files += 1;
                    bytes = bytes.saturating_add(item.len);
                    if bytes > limits.refuse_bytes {
                        return Ok(GuardOutcome::Refused(GuardRefusal::TooLarge { bytes }));
                    }
                    if files > limits.refuse_files {
                        return Ok(GuardOutcome::Refused(GuardRefusal::TooMany { files }));
                    }
                }
                Kind::Other => {}
            }
        }
    }
    if bytes > limits.large_bytes || files > limits.large_files {
        Ok(GuardOutcome::Large { files, bytes })
    } else {
        Ok(GuardOutcome::Ready { files, bytes })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// A scratch tree of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-guard-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("the scratch folder can be created");
            Self(dir)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const FAKE: GuardLimits = GuardLimits {
        large_bytes: 10,
        large_files: 5,
        refuse_bytes: 20,
        refuse_files: 8,
    };

    fn no_cancel() -> AtomicBool {
        AtomicBool::new(false)
    }

    /// A folder of the given sizes listed from memory: the fake listing counts every entry it hands out and every folder listed.
    fn fake_listing(
        sizes: Vec<u64>,
        pulled: &Rc<Cell<u64>>,
        listed: &Rc<Cell<u64>>,
    ) -> impl Fn(&Path) -> io::Result<Listing> {
        let (pulled, listed) = (Rc::clone(pulled), Rc::clone(listed));
        move |path: &Path| {
            listed.set(listed.get() + 1);
            let pulled = Rc::clone(&pulled);
            let path = path.to_path_buf();
            let items: Vec<Item> = sizes
                .iter()
                .enumerate()
                .map(|(index, len)| Item {
                    path: path.join(index.to_string()),
                    kind: Kind::File,
                    len: *len,
                })
                .collect();
            let listing: Listing = Box::new(items.into_iter().map(move |item| {
                pulled.set(pulled.get() + 1);
                Ok(item)
            }));
            Ok(listing)
        }
    }

    fn scan_fake(sizes: Vec<u64>, limits: GuardLimits) -> (GuardOutcome, u64) {
        let (pulled, listed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let list = fake_listing(sizes, &pulled, &listed);
        let outcome = scan_with(
            Path::new("/guard/probe/folder"),
            &KnownFolders::default(),
            limits,
            &no_cancel(),
            &|path| Ok(path.to_path_buf()),
            &list,
        )
        .expect("the scan answers");
        (outcome, pulled.get())
    }

    #[test]
    fn guard_limits_default_is_the_four_numbers_of_d_25() {
        assert_eq!(GuardLimits::DEFAULT.large_bytes, 536_870_912);
        assert_eq!(GuardLimits::DEFAULT.large_files, 2_000);
        assert_eq!(GuardLimits::DEFAULT.refuse_bytes, 2_147_483_648);
        assert_eq!(GuardLimits::DEFAULT.refuse_files, 20_000);
    }

    #[test]
    fn guard_limits_at_the_edges() {
        // Files: 5 are ready, 6 are large, 8 are large, 9 are refused.
        assert!(matches!(
            scan_fake(vec![0; 5], FAKE).0,
            GuardOutcome::Ready { files: 5, .. }
        ));
        assert!(matches!(
            scan_fake(vec![0; 6], FAKE).0,
            GuardOutcome::Large { files: 6, .. }
        ));
        assert!(matches!(
            scan_fake(vec![0; 8], FAKE).0,
            GuardOutcome::Large { files: 8, .. }
        ));
        assert_eq!(
            scan_fake(vec![0; 9], FAKE).0,
            GuardOutcome::Refused(GuardRefusal::TooMany { files: 9 })
        );
        // Bytes: 10 are ready, 11 are large, 20 are large, 21 are refused.
        assert_eq!(scan_fake(vec![10], FAKE).0, GuardOutcome::Ready { files: 1, bytes: 10 });
        assert_eq!(scan_fake(vec![11], FAKE).0, GuardOutcome::Large { files: 1, bytes: 11 });
        assert_eq!(scan_fake(vec![20], FAKE).0, GuardOutcome::Large { files: 1, bytes: 20 });
        assert_eq!(
            scan_fake(vec![21], FAKE).0,
            GuardOutcome::Refused(GuardRefusal::TooLarge { bytes: 21 })
        );
        // The real limits, with sizes that exist only in the listing: no byte is written.
        let real = GuardLimits::DEFAULT;
        assert_eq!(
            scan_fake(vec![536_870_912], real).0,
            GuardOutcome::Ready {
                files: 1,
                bytes: 536_870_912
            }
        );
        assert!(matches!(
            scan_fake(vec![536_870_913], real).0,
            GuardOutcome::Large { .. }
        ));
        assert!(matches!(
            scan_fake(vec![2_147_483_648], real).0,
            GuardOutcome::Large { .. }
        ));
        assert_eq!(
            scan_fake(vec![2_147_483_649], real).0,
            GuardOutcome::Refused(GuardRefusal::TooLarge { bytes: 2_147_483_649 })
        );
        assert!(matches!(
            scan_fake(vec![0; 2_000], real).0,
            GuardOutcome::Ready { files: 2_000, .. }
        ));
        assert!(matches!(
            scan_fake(vec![0; 2_001], real).0,
            GuardOutcome::Large { files: 2_001, .. }
        ));
        assert!(matches!(
            scan_fake(vec![0; 20_000], real).0,
            GuardOutcome::Large { files: 20_000, .. }
        ));
        assert_eq!(
            scan_fake(vec![0; 20_001], real).0,
            GuardOutcome::Refused(GuardRefusal::TooMany { files: 20_001 })
        );
    }

    #[test]
    fn guard_stops_early_past_a_refusal_limit() {
        let (outcome, pulled) = scan_fake(vec![0; 100], FAKE);
        assert_eq!(outcome, GuardOutcome::Refused(GuardRefusal::TooMany { files: 9 }));
        assert_eq!(
            pulled,
            FAKE.refuse_files + 1,
            "no entry past the one that crossed the limit is read"
        );
        let (outcome, pulled) = scan_fake(vec![7; 100], FAKE);
        assert_eq!(outcome, GuardOutcome::Refused(GuardRefusal::TooLarge { bytes: 21 }));
        assert_eq!(pulled, 3);
    }

    #[test]
    fn guard_a_cancel_ends_the_scan_without_an_answer() {
        let (pulled, listed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let list = fake_listing(vec![0; 3], &pulled, &listed);
        let cancel = AtomicBool::new(true);
        let result = scan_with(
            Path::new("/guard/probe/folder"),
            &KnownFolders::default(),
            FAKE,
            &cancel,
            &|path| Ok(path.to_path_buf()),
            &list,
        );
        assert!(matches!(result, Err(GuardError::Cancelled)));
    }

    /// Folders of a made-up known list, all under the scratch tree so that no real folder is named or read.
    fn known_in(scratch: &Scratch, case_insensitive: bool) -> KnownFolders {
        KnownFolders {
            entries: vec![
                (scratch.path("Profile"), KnownFolder::Profile),
                (scratch.path("Profile/Desktop"), KnownFolder::Desktop),
                (scratch.path("Profile/Documents"), KnownFolder::Documents),
                (scratch.path("Profile/Downloads"), KnownFolder::Downloads),
                (scratch.path("Program Files"), KnownFolder::ProgramFiles),
                (scratch.path("Program Files (x86)"), KnownFolder::ProgramFiles),
                (scratch.path("Windows"), KnownFolder::Windows),
            ],
            case_insensitive,
        }
    }

    #[test]
    fn guard_refuses_known_folders_by_name_before_reading() {
        let scratch = Scratch::new("names");
        let known = known_in(&scratch, false);
        let listed = Rc::new(Cell::new(0_u64));
        let pulled = Rc::new(Cell::new(0_u64));
        let list = fake_listing(vec![1; 3], &pulled, &listed);
        let resolves = Cell::new(0_u32);
        let resolve = |path: &Path| {
            resolves.set(resolves.get() + 1);
            Ok(path.to_path_buf())
        };
        let cases = [
            ("Profile", GuardRefusal::Profile),
            ("Profile/Desktop", GuardRefusal::Desktop),
            ("Profile/Documents", GuardRefusal::Documents),
            ("Profile/Downloads", GuardRefusal::Downloads),
            ("Program Files", GuardRefusal::ProgramFiles),
            ("Program Files (x86)", GuardRefusal::ProgramFiles),
            ("Windows", GuardRefusal::Windows),
            // A path that folds to a known folder is the folder.
            ("Profile/Documents/../Desktop", GuardRefusal::Desktop),
            ("Profile/./Downloads/", GuardRefusal::Downloads),
        ];
        for (relative, refusal) in cases {
            let outcome = scan_with(&scratch.path(relative), &known, FAKE, &no_cancel(), &resolve, &list)
                .expect("a name refusal is an answer");
            assert_eq!(outcome, GuardOutcome::Refused(refusal), "{relative}");
        }
        assert_eq!(listed.get(), 0, "no folder was listed before a refusal by name");
        assert_eq!(pulled.get(), 0, "no entry was read");
        assert_eq!(resolves.get(), 0, "nothing was resolved either");

        // A subfolder of a known folder is allowed (its name is not refused, so the walk reads it).
        let outcome = scan_with(
            &scratch.path("Profile/Desktop/My Wallpaper"),
            &known,
            FAKE,
            &no_cancel(),
            &resolve,
            &list,
        )
        .expect("the scan answers");
        assert_eq!(outcome, GuardOutcome::Ready { files: 3, bytes: 3 });
        assert_eq!(listed.get(), 1);
        // Letter case matters only where the list says it does not.
        let outcome = scan_with(
            &scratch.path("PROFILE/desktop"),
            &known,
            FAKE,
            &no_cancel(),
            &resolve,
            &list,
        )
        .expect("the scan answers");
        assert!(
            matches!(outcome, GuardOutcome::Ready { .. }),
            "case differs and the list is case-sensitive"
        );
        let folded = known_in(&scratch, true);
        let outcome = scan_with(
            &scratch.path("PROFILE/desktop"),
            &folded,
            FAKE,
            &no_cancel(),
            &resolve,
            &list,
        )
        .expect("the scan answers");
        assert_eq!(outcome, GuardOutcome::Refused(GuardRefusal::Desktop));
        assert_eq!(folded.get(KnownFolder::ProgramFiles).count(), 2);
    }

    #[test]
    fn guard_refuses_a_filesystem_root_by_name() {
        let root = std::env::temp_dir()
            .ancestors()
            .last()
            .expect("a path has a root")
            .to_path_buf();
        let listed = Rc::new(Cell::new(0_u64));
        let pulled = Rc::new(Cell::new(0_u64));
        let list = fake_listing(vec![1], &pulled, &listed);
        let outcome = scan_with(
            &root,
            &KnownFolders::default(),
            FAKE,
            &no_cancel(),
            &|path| Ok(path.to_path_buf()),
            &list,
        )
        .expect("a name refusal is an answer");
        assert_eq!(outcome, GuardOutcome::Refused(GuardRefusal::Drive));
        assert_eq!(listed.get(), 0);
    }

    #[test]
    fn guard_a_resolved_path_is_checked_again_and_the_verbatim_prefix_is_dropped() {
        let scratch = Scratch::new("resolved");
        let known = known_in(&scratch, false);
        let listed = Rc::new(Cell::new(0_u64));
        let pulled = Rc::new(Cell::new(0_u64));
        let list = fake_listing(vec![1], &pulled, &listed);
        // The path as given is no known folder, but it resolves to one (a junction).
        let target = scratch.path("Profile/Documents");
        let outcome = scan_with(
            &scratch.path("Innocent"),
            &known,
            FAKE,
            &no_cancel(),
            &|_| Ok(target.clone()),
            &list,
        )
        .expect("the scan answers");
        assert_eq!(outcome, GuardOutcome::Refused(GuardRefusal::Documents));
        assert_eq!(listed.get(), 0);
        assert_eq!(plain(Path::new(r"\\?\C:\Users\x")), PathBuf::from(r"C:\Users\x"));
        assert_eq!(plain(Path::new(r"\\?\UNC\host\share")), PathBuf::from(r"\\host\share"));
        assert_eq!(plain(Path::new(r"\\?\Volume{1}\x")), PathBuf::from(r"\\?\Volume{1}\x"));
    }

    #[test]
    fn guard_counts_files_and_bytes_of_a_real_folder_with_nested_folders() {
        let scratch = Scratch::new("count");
        fs::create_dir_all(scratch.path("site/assets/img")).expect("folders");
        fs::write(scratch.path("site/index.html"), b"12345").expect("a file");
        fs::write(scratch.path("site/assets/app.js"), b"123").expect("a file");
        fs::write(scratch.path("site/assets/img/a.png"), b"12").expect("a file");
        let outcome = scan_folder(
            &scratch.path("site"),
            &KnownFolders::default(),
            GuardLimits::DEFAULT,
            &no_cancel(),
        )
        .expect("the scan answers");
        assert_eq!(outcome, GuardOutcome::Ready { files: 3, bytes: 10 });
        // Sparse files: the size is the length of the file, not the disk it uses.
        let big = fs::File::create(scratch.path("site/big.bin")).expect("a sparse file");
        big.set_len(600 * 1024 * 1024).expect("a length");
        drop(big);
        let outcome = scan_folder(
            &scratch.path("site"),
            &KnownFolders::default(),
            GuardLimits::DEFAULT,
            &no_cancel(),
        )
        .expect("the scan answers");
        assert!(matches!(outcome, GuardOutcome::Large { files: 4, .. }), "{outcome:?}");
        assert!(
            scan_folder(
                &scratch.path("missing"),
                &KnownFolders::default(),
                GuardLimits::DEFAULT,
                &no_cancel()
            )
            .is_err()
        );
    }

    /// Makes a symbolic link to a folder at `at`; `false` when this system does not let the test do that (Windows needs a
    /// privilege for it).
    fn make_dir_link(target: &Path, at: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(target, at);
        made.is_ok()
    }

    #[test]
    fn guard_does_not_follow_links() {
        let scratch = Scratch::new("links");
        fs::create_dir_all(scratch.path("outside")).expect("a folder");
        fs::write(scratch.path("outside/secret.bin"), vec![0_u8; 4096]).expect("a file");
        fs::create_dir_all(scratch.path("site")).expect("a folder");
        fs::write(scratch.path("site/index.html"), b"1").expect("a file");
        if !make_dir_link(&scratch.path("outside"), &scratch.path("site/link")) {
            // This system does not let the test make a link: the walk's rule is still covered by the listing's entry kind.
            return;
        }
        let outcome = scan_folder(
            &scratch.path("site"),
            &KnownFolders::default(),
            GuardLimits::DEFAULT,
            &no_cancel(),
        )
        .expect("the scan answers");
        assert_eq!(
            outcome,
            GuardOutcome::Ready { files: 1, bytes: 1 },
            "the link is neither counted nor entered"
        );
    }
}

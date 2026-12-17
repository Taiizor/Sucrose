//! The first-frame cache of the legacy component (section 4.7): the first decoded frame of a video is kept so that the next
//! lock shows it at once while the decoder starts.
//!
//! A file is `Cache\frame_<16 hex>.bgra`: a 16-byte header (the magic `LVW4`, the width, the height and a pad, each a little-endian
//! 32-bit number) and the BGRA pixels of the canvas. The DLL creates these files only inside the protected `Cache` folder, new
//! names only (`CREATE_NEW`, no reparse point followed), and reads them back through the same trust check; a file is used only
//! when its magic and size match the canvas (T-05-311).

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

use sucrose_core::lock_screen::Fit;

use crate::canvas::Canvas;
use crate::trust::{Open, Trust};

/// The magic of a cache file, `LVW4` as the 32-bit number the legacy component wrote.
const MAGIC: u32 = 0x4C56_5734;

/// The bytes before the pixels.
const HEADER_BYTES: usize = 16;

/// How many cache files [`prune`] keeps.
const KEEP_NEWEST: usize = 5;

/// How old a cache file may get.
const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);

/// The start of a cache file name.
const PREFIX: &str = "frame_";

/// The end of a cache file name.
const SUFFIX: &str = ".bgra";

/// The FNV-1a 64-bit hash of `bytes`.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The word of a fit mode in the cache key.
const fn fit_word(fit: Fit) -> &'static str {
    match fit {
        Fit::Cover => "cover",
        Fit::Fill => "fill",
        Fit::Fit => "fit",
        Fit::Center => "center",
    }
}

/// The file name of the cached first frame of `medium` on `canvas` with `fit`: `frame_<hash>.bgra`, the hash being the FNV-1a 64 of
/// `<medium>|<sha256>|<width>|<height>|<fit>|raw` (the frame is cached before any colour work). The legacy key named the source
/// path of the medium; the protected copy has one path for every video, so the content digest of the copy (`sha256`, from the
/// config the helper wrote) stands in for what the path told apart: another video gives another name.
#[must_use]
pub fn cache_name(medium: &str, sha256: &str, canvas: Canvas, fit: Fit) -> String {
    let key = format!(
        "{medium}|{sha256}|{}|{}|{}|raw",
        canvas.width,
        canvas.height,
        fit_word(fit)
    );
    format!("{PREFIX}{:016x}{SUFFIX}", fnv1a_64(key.as_bytes()))
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// The pixels of the cached frame `name` in `folder`, when the file is there, trusted and fits `canvas`.
#[must_use]
pub fn read_cached(trust: &dyn Trust, folder: &Path, name: &str, canvas: Canvas) -> Option<Vec<u8>> {
    if !trust.folder_is_trusted(folder) {
        return None;
    }
    let mut file = trust.open_existing(&folder.join(name), Open::Read)?;
    let expected = HEADER_BYTES + canvas.bytes();
    if file.metadata().ok()?.len() != u64::try_from(expected).ok()? {
        return None;
    }
    let mut data = Vec::with_capacity(expected);
    file.read_to_end(&mut data).ok()?;
    if data.len() != expected
        || word(&data[0..4]) != MAGIC
        || word(&data[4..8]) != canvas.width
        || word(&data[8..12]) != canvas.height
    {
        return None;
    }
    data.drain(..HEADER_BYTES);
    Some(data)
}

/// Writes `bgra` (the canvas) as the new cache file `name`; false when the folder is not protected, the file exists or the
/// write fails.
#[must_use]
pub fn write_cached(trust: &dyn Trust, folder: &Path, name: &str, canvas: Canvas, bgra: &[u8]) -> bool {
    if bgra.len() != canvas.bytes() || !trust.folder_is_trusted(folder) {
        return false;
    }
    let path = folder.join(name);
    let Some(mut file) = trust.create_new(&path) else {
        return false;
    };
    let mut data = Vec::with_capacity(HEADER_BYTES + bgra.len());
    for number in [MAGIC, canvas.width, canvas.height, 0] {
        data.extend_from_slice(&number.to_le_bytes());
    }
    data.extend_from_slice(bgra);
    if file.write_all(&data).is_ok() {
        return true;
    }
    // A half-written file would never be used (its size is wrong) and its name would stay taken: take it away again.
    drop(file);
    let _ = fs::remove_file(&path);
    false
}

/// Deletes the cache files older than 30 days and all but the 5 newest; returns how many it deleted.
pub fn prune(trust: &dyn Trust, folder: &Path, now: SystemTime) -> usize {
    if !trust.folder_is_trusted(folder) {
        return 0;
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    let mut files: Vec<(SystemTime, std::path::PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // A plain file with a cache name; a link or a folder is left alone.
            name.starts_with(PREFIX) && name.ends_with(SUFFIX) && entry.file_type().is_ok_and(|kind| kind.is_file())
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    let mut deleted = 0;
    for (index, (modified, path)) in files.iter().enumerate() {
        let age = now.duration_since(*modified).unwrap_or(Duration::ZERO);
        if (index >= KEEP_NEWEST || age > MAX_AGE) && fs::remove_file(path).is_ok() {
            deleted += 1;
        }
    }
    deleted
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File, OpenOptions};
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::trust::TestOwnFolder;

    const CANVAS: Canvas = Canvas { width: 4, height: 2 };

    /// A scratch folder of this process under `target/`, removed when it drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target")
                .join(format!("lock-cache-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("the scratch folder");
            Self(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn pixels() -> Vec<u8> {
        (0..CANVAS.bytes())
            .map(|at| u8::try_from(at % 251).unwrap_or(0))
            .collect()
    }

    #[test]
    fn the_cache_name_is_fnv1a_of_the_legacy_key() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        let canvas = Canvas {
            width: 960,
            height: 540,
        };
        let name = cache_name("Media\\Medium.mp4", "ab12", canvas, Fit::Cover);
        assert_eq!(
            name,
            format!(
                "frame_{:016x}.bgra",
                fnv1a_64(b"Media\\Medium.mp4|ab12|960|540|cover|raw")
            )
        );
        assert_eq!(name.len(), "frame_".len() + 16 + ".bgra".len());
        assert!(
            name["frame_".len()..name.len() - 5]
                .chars()
                .all(|c| matches!(c, '0'..='9' | 'a'..='f'))
        );
        assert_ne!(
            name,
            cache_name("Media\\Medium.mp4", "ab12", canvas, Fit::Fill),
            "the fit is part of the key"
        );
        assert_ne!(
            name,
            cache_name(
                "Media\\Medium.mp4",
                "ab12",
                Canvas {
                    width: 960,
                    height: 538
                },
                Fit::Cover
            )
        );
        assert_ne!(name, cache_name("Media\\Medium.webm", "ab12", canvas, Fit::Cover));
        // Two videos with the same extension, screen and fit have the same protected path: only the digest tells them apart.
        assert_ne!(
            name,
            cache_name("Media\\Medium.mp4", "cd34", canvas, Fit::Cover),
            "another video is another cache file"
        );
        assert_eq!(name, cache_name("Media\\Medium.mp4", "ab12", canvas, Fit::Cover));
    }

    #[test]
    fn the_cache_file_round_trips_and_a_wrong_size_is_ignored() {
        let scratch = Scratch::new("round");
        let folder = scratch.0.clone();
        let trust = TestOwnFolder::new(folder.clone());
        let bgra = pixels();
        assert!(write_cached(&trust, &folder, "frame_00.bgra", CANVAS, &bgra));
        assert_eq!(
            read_cached(&trust, &folder, "frame_00.bgra", CANVAS),
            Some(bgra.clone())
        );
        let file = fs::read(folder.join("frame_00.bgra")).expect("the file");
        assert_eq!(file.len(), 16 + bgra.len());
        assert_eq!(file[..4], 0x4C56_5734_u32.to_le_bytes(), "the magic LVW4");
        assert_eq!(file[4..8], 4_u32.to_le_bytes());
        assert_eq!(file[8..12], 2_u32.to_le_bytes());
        // New names only: the same name is never written twice.
        assert!(!write_cached(&trust, &folder, "frame_00.bgra", CANVAS, &bgra));
        // A frame of another size is refused on write, and a file of another canvas is ignored on read.
        assert!(!write_cached(&trust, &folder, "frame_01.bgra", CANVAS, &bgra[..8]));
        assert_eq!(
            read_cached(&trust, &folder, "frame_00.bgra", Canvas { width: 2, height: 2 }),
            None
        );
        assert_eq!(
            read_cached(&trust, &folder, "frame_00.bgra", Canvas { width: 8, height: 1 }),
            None,
            "the same number of pixels in another shape"
        );
        // A wrong magic and a short file are ignored.
        let mut wrong = file.clone();
        wrong[0] ^= 0xFF;
        fs::write(folder.join("frame_02.bgra"), &wrong).expect("a file");
        fs::write(folder.join("frame_03.bgra"), &file[..file.len() - 1]).expect("a file");
        assert_eq!(read_cached(&trust, &folder, "frame_02.bgra", CANVAS), None);
        assert_eq!(read_cached(&trust, &folder, "frame_03.bgra", CANVAS), None);
        assert_eq!(
            read_cached(&trust, &folder, "frame_04.bgra", CANVAS),
            None,
            "no such file"
        );
        // Another folder is not protected.
        let other = TestOwnFolder::new(folder.join("elsewhere"));
        assert!(!write_cached(&other, &folder, "frame_05.bgra", CANVAS, &bgra));
        assert_eq!(read_cached(&other, &folder, "frame_00.bgra", CANVAS), None);
        assert!(!folder.join("frame_05.bgra").exists());
    }

    fn touch(folder: &Path, name: &str, age: Duration, now: SystemTime) {
        let path = folder.join(name);
        fs::write(&path, b"x").expect("a file");
        let file: File = OpenOptions::new().write(true).open(&path).expect("open");
        file.set_modified(now - age).expect("the time");
    }

    #[test]
    fn pruning_keeps_the_five_newest_and_drops_files_older_than_thirty_days() {
        let scratch = Scratch::new("prune");
        let folder = scratch.0.clone();
        let trust = TestOwnFolder::new(folder.clone());
        let now = SystemTime::now();
        let day = Duration::from_secs(24 * 3600);
        // Eight fresh files, one a day older than the one before, two files older than 30 days, and a file that is no cache.
        for number in 0..8_u32 {
            touch(&folder, &format!("frame_{number:016x}.bgra"), day * number, now);
        }
        touch(&folder, "frame_00000000000000f1.bgra", day * 31, now);
        touch(&folder, "frame_00000000000000f2.bgra", day * 40, now);
        touch(&folder, "notes.txt", day * 90, now);
        assert_eq!(prune(&trust, &folder, now), 5, "three over the five and two too old");
        let mut left: Vec<String> = fs::read_dir(&folder)
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let mut expected: Vec<String> = (0..5_u32).map(|number| format!("frame_{number:016x}.bgra")).collect();
        expected.push("notes.txt".to_owned());
        assert_eq!(left, expected);
        // Nothing is deleted from a folder that is not protected.
        let other = TestOwnFolder::new(folder.join("elsewhere"));
        touch(&folder, "frame_00000000000000f3.bgra", day * 50, now);
        assert_eq!(prune(&other, &folder, now), 0);
        assert!(folder.join("frame_00000000000000f3.bgra").exists());
    }
}

//! The legacy `Cache\Store` layout (FMT-05, `docs/legacy/formats.md` section 4).
//!
//! `<cache>/Store/Store.json` and `Pattern.json` hold the index, one folder `<cache>/Store/<CategoryKey>/<FileName-sanitized
//! key>/` holds a card's `SucroseInfo.json` and cover, and `<cache>/Store/Temporary` is where installs and previews stage.
//! Names that come from the store are untrusted: a name that could leave the folder is never turned into a path.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// The folder under the cache folder that holds the store cache (legacy `Cache\Store`).
const STORE_FOLDER: &str = "Store";

/// The folder under the store cache where installs and previews stage.
const TEMPORARY_FOLDER: &str = "Temporary";

/// Which index file: the plain list or the Pattern list that replaces it for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexKind {
    /// `Store.json`.
    Store,
    /// `Pattern.json`.
    Pattern,
}

impl IndexKind {
    /// The file name of this index in the legacy cache.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Store => "Store.json",
            Self::Pattern => "Pattern.json",
        }
    }
}

/// Where the store cache lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheLayout {
    store: PathBuf,
}

impl CacheLayout {
    /// The layout under `cache_dir` (the app's `Cache` folder).
    #[must_use]
    pub fn new(cache_dir: &Path) -> Self {
        Self {
            store: cache_dir.join(STORE_FOLDER),
        }
    }

    /// `<cache>/Store`.
    #[must_use]
    pub fn store_dir(&self) -> &Path {
        &self.store
    }

    /// The file of an index.
    #[must_use]
    pub fn index_file(&self, kind: IndexKind) -> PathBuf {
        self.store.join(kind.file_name())
    }

    /// `<cache>/Store/Temporary`.
    #[must_use]
    pub fn temporary_dir(&self) -> PathBuf {
        self.store.join(TEMPORARY_FOLDER)
    }

    /// The folder of one card: `<cache>/Store/<category>/<sanitized key>`. `None` when a name is empty, only dots or spaces,
    /// or (for the category, which the legacy app does not sanitize) holds a character a file name cannot hold, so no name
    /// from the store can reach a path outside the store cache.
    #[must_use]
    pub fn card_dir(&self, category: &str, key: &str) -> Option<PathBuf> {
        if !is_plain_name(category) {
            return None;
        }
        let key = sanitize_file_name(key);
        if !is_plain_name(&key) {
            return None;
        }
        Some(self.store.join(category).join(key))
    }
}

impl CacheLayout {
    /// The file of a wallpaper's hover preview: `<cache>/Store/Temporary/Preview-<category>-<key>-<live>`, each part with the
    /// characters of a file name that are not allowed removed. `None` when the category or the `Live` name is not one plain
    /// name, or when a part is left with nothing (so no name from the store can reach a path outside the folder).
    #[must_use]
    pub fn preview_file(&self, category: &str, key: &str, live: &str) -> Option<PathBuf> {
        if !is_plain_name(category) || !is_plain_name(live) {
            return None;
        }
        let key = sanitize_file_name(key);
        if !is_plain_name(&key) {
            return None;
        }
        let name = format!("Preview-{category}-{key}-{live}");
        Some(self.temporary_dir().join(name))
    }
}

/// Removes exactly the characters of .NET's `Path.GetInvalidFileNameChars()` on Windows (`"`, `<`, `>`, `|`, `:`, `*`, `?`, `\`,
/// `/` and U+0000..U+001F), as the legacy `Clean.FileName` does.
#[must_use]
pub fn sanitize_file_name(name: &str) -> String {
    name.chars()
        .filter(|&character| !is_invalid_file_name_char(character))
        .collect()
}

const fn is_invalid_file_name_char(character: char) -> bool {
    matches!(character, '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/') || (character as u32) < 0x20
}

/// Whether `name` is one plain path component: not empty, not only dots and spaces (`.`, `..`, `...`), no invalid file name
/// character (so no separator).
#[must_use]
pub fn is_plain_name(name: &str) -> bool {
    !name.chars().all(|character| character == '.' || character == ' ') && !name.chars().any(is_invalid_file_name_char)
}

/// Whether a cache entry written at `modified` is still good at `now` after `hours`: its age is below the hours. A time in
/// the future counts as fresh, as the legacy subtraction (`now - modified >= hours` is the stale test) does.
#[must_use]
pub fn is_fresh(modified: SystemTime, now: SystemTime, hours: u8) -> bool {
    match now.duration_since(modified) {
        Ok(age) => age < Duration::from_secs(u64::from(hours) * 3600),
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_invalid_file_name_characters_are_removed_and_nothing_else() {
        assert_eq!(sanitize_file_name("a:b?c"), "abc");
        assert_eq!(sanitize_file_name("a\\b/c\"d<e>f|g*h"), "abcdefgh");
        assert_eq!(sanitize_file_name("tab\there\u{1f}"), "tabhere");
        assert_eq!(sanitize_file_name("Spaced Name (1) - ü"), "Spaced Name (1) - ü");
    }

    #[test]
    fn card_dirs_use_the_legacy_names() {
        let layout = CacheLayout::new(Path::new("cache"));
        assert_eq!(
            layout.card_dir("Anime", "a:b?c"),
            Some(Path::new("cache").join("Store").join("Anime").join("abc"))
        );
        assert_eq!(
            layout.card_dir("Nature Scenes", "Key 1"),
            Some(Path::new("cache").join("Store").join("Nature Scenes").join("Key 1"))
        );
        assert_eq!(
            layout.index_file(IndexKind::Store),
            Path::new("cache").join("Store").join("Store.json")
        );
        assert_eq!(
            layout.index_file(IndexKind::Pattern),
            Path::new("cache").join("Store").join("Pattern.json")
        );
        assert_eq!(
            layout.temporary_dir(),
            Path::new("cache").join("Store").join("Temporary")
        );
        assert_eq!(
            layout.preview_file("Anime", "a:b?c", "preview.gif"),
            Some(
                Path::new("cache")
                    .join("Store")
                    .join("Temporary")
                    .join("Preview-Anime-abc-preview.gif")
            )
        );
        for (category, key, live) in [
            ("..", "k", "p.gif"),
            ("A", "k", "../p.gif"),
            ("A", "?:", "p.gif"),
            ("A/b", "k", "p.gif"),
            ("A", "k", ""),
        ] {
            assert_eq!(
                layout.preview_file(category, key, live),
                None,
                "{category:?} {key:?} {live:?}"
            );
        }
    }

    #[test]
    fn a_name_that_could_leave_the_store_cache_is_not_a_path() {
        let layout = CacheLayout::new(Path::new("cache"));
        for category in ["", ".", "..", "...", " ", "a/b", "a\\b", "..\\x", "../x", "C:", "a:b"] {
            assert_eq!(layout.card_dir(category, "key"), None, "category {category:?}");
        }
        for key in ["", ".", "..", "...", "/", "\\", "?:", "<>"] {
            assert_eq!(layout.card_dir("Anime", key), None, "key {key:?}");
        }
        // The separators of a key are removed first, so what is left is one plain name inside the category.
        assert_eq!(
            layout.card_dir("Anime", "../x"),
            Some(Path::new("cache").join("Store").join("Anime").join("..x"))
        );
    }

    #[test]
    fn freshness_is_age_below_the_hours_and_the_future_is_fresh() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let ago = |seconds: u64| now - Duration::from_secs(seconds);
        assert!(is_fresh(ago(0), now, 1));
        assert!(is_fresh(ago(3599), now, 1));
        assert!(!is_fresh(ago(3600), now, 1));
        assert!(!is_fresh(ago(3 * 3600), now, 3));
        assert!(is_fresh(ago(3 * 3600 - 1), now, 3));
        assert!(
            is_fresh(now + Duration::from_secs(60), now, 1),
            "a time in the future is fresh"
        );
    }
}

//! The store marker of an installed theme (D-39, FMT-05): `SucroseStore.json` in the theme folder says the theme came from
//! the store. The C# app writes an empty file and only checks that the file exists; the Rust app writes the store identity
//! (category, key, source, version, install time) so a later update feature can match the theme to its store entry. An
//! empty or unreadable marker is a legacy marker and stays valid. Reading never changes a marker.

use std::{
    fs, io,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// The file name of the marker in a theme folder.
pub const STORE_MARKER: &str = "SucroseStore.json";

/// The most bytes of a marker that are read; a legacy marker is empty and a written one is a few hundred bytes.
const MARKER_CAP: u64 = 64 << 10;

/// The store identity of an installed theme, with the legacy JSON names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreMarker {
    /// The store category the theme was installed from.
    #[serde(rename = "Category")]
    pub category: String,
    /// The wallpaper key in the store.
    #[serde(rename = "Key")]
    pub key: String,
    /// The store sub-path the theme lives under.
    #[serde(rename = "Source")]
    pub source: String,
    /// The version of the theme (`SucroseInfo.json` `Version`) when it was installed.
    #[serde(rename = "Version")]
    pub version: String,
    /// When it was installed, as an ISO 8601 UTC time.
    #[serde(rename = "InstalledAt")]
    pub installed_at: String,
}

/// What the marker of a theme folder says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkerState {
    /// The folder has no marker: the theme did not come from the store.
    Absent,
    /// The marker exists but holds no store identity (the C# app's empty file): a store theme without an identity.
    Legacy,
    /// The marker holds the store identity.
    Store(StoreMarker),
}

/// Reads the marker of `dir`. A file that is empty, not JSON or missing a field is [`MarkerState::Legacy`]; the file is
/// never written, so its bytes and modified time stay as they were.
#[must_use]
pub fn read_marker(dir: &Path) -> MarkerState {
    let path = dir.join(STORE_MARKER);
    if fs::symlink_metadata(&path).is_err() {
        return MarkerState::Absent;
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(&path).and_then(|file| file.take(MARKER_CAP).read_to_end(&mut bytes));
    if read.is_err() {
        return MarkerState::Legacy;
    }
    match serde_json::from_slice::<StoreMarker>(&bytes) {
        Ok(marker) => MarkerState::Store(marker),
        Err(_) => MarkerState::Legacy,
    }
}

/// Writes the marker into `dir` through a temporary file and a rename, so a reader sees a whole file or none.
///
/// # Errors
///
/// The error of the write or the rename; no temporary file is left behind.
pub fn write_marker(dir: &Path, marker: &StoreMarker) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(marker).map_err(io::Error::other)?;
    let part = dir.join(format!("{STORE_MARKER}.part"));
    let target = dir.join(STORE_MARKER);
    let result = fs::write(&part, bytes).and_then(|()| fs::rename(&part, &target));
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// `secs` seconds after 1970-01-01 as an ISO 8601 UTC time (`2026-12-04T10:20:30Z`).
#[must_use]
pub fn iso_utc(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    // The civil-from-days algorithm (days since 1970-01-01 to year, month, day).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The current time as an ISO 8601 UTC time, for `InstalledAt`.
#[must_use]
pub fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    iso_utc(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-marker-test-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create scratch folder");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample() -> StoreMarker {
        StoreMarker {
            category: "Nature".to_owned(),
            key: "Lake View-1".to_owned(),
            source: "src/Nature".to_owned(),
            version: "1.0.0.0".to_owned(),
            installed_at: "2026-12-07T10:20:30Z".to_owned(),
        }
    }

    #[test]
    fn store_marker_written_and_read_back_gives_the_same_fields() {
        let scratch = Scratch::new("round-trip");
        write_marker(&scratch.0, &sample()).expect("the marker is written");
        assert_eq!(read_marker(&scratch.0), MarkerState::Store(sample()));
        let text = fs::read_to_string(scratch.0.join(STORE_MARKER)).expect("the marker reads");
        for name in [
            "\"Category\"",
            "\"Key\"",
            "\"Source\"",
            "\"Version\"",
            "\"InstalledAt\"",
        ] {
            assert!(text.contains(name), "{name} in {text}");
        }
    }

    #[test]
    fn store_marker_write_leaves_no_temporary_file() {
        let scratch = Scratch::new("no-part");
        write_marker(&scratch.0, &sample()).expect("the marker is written");
        let mut names: Vec<String> = fs::read_dir(&scratch.0)
            .expect("the folder reads")
            .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, [STORE_MARKER]);
    }

    #[test]
    fn store_marker_failed_write_leaves_no_temporary_file() {
        let scratch = Scratch::new("failed");
        // A folder where the marker goes: the rename fails.
        fs::create_dir(scratch.0.join(STORE_MARKER)).expect("obstacle");
        assert!(write_marker(&scratch.0, &sample()).is_err());
        assert!(!scratch.0.join(format!("{STORE_MARKER}.part")).exists());
    }

    #[test]
    fn store_marker_empty_or_garbage_or_partial_reads_as_legacy() {
        let scratch = Scratch::new("legacy");
        assert_eq!(read_marker(&scratch.0), MarkerState::Absent);
        for content in ["", "not json", "[]", "{\"Category\":\"A\"}", "\u{0}\u{0}"] {
            fs::write(scratch.0.join(STORE_MARKER), content).expect("write");
            assert_eq!(read_marker(&scratch.0), MarkerState::Legacy, "{content:?}");
        }
    }

    #[test]
    fn reading_a_legacy_marker_does_not_rewrite_it() {
        let scratch = Scratch::new("no-rewrite");
        let path = scratch.0.join(STORE_MARKER);
        fs::write(&path, b"").expect("write");
        let before = fs::metadata(&path).expect("metadata").modified().expect("modified");
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(read_marker(&scratch.0), MarkerState::Legacy);
        let after = fs::metadata(&path).expect("metadata");
        assert_eq!(after.len(), 0);
        assert_eq!(after.modified().expect("modified"), before);
    }

    #[test]
    fn store_marker_time_is_iso_8601_utc() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_000_000_000), "2001-09-09T01:46:40Z");
        assert_eq!(iso_utc(1_781_000_000), "2026-06-09T10:13:20Z");
        let now = now_iso();
        assert_eq!(now.len(), 20, "{now}");
        assert!(now.ends_with('Z'));
    }
}

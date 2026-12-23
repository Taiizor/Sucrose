//! What Sucrose changed on the user's desktop and what was there before, so that it can be given back after a crash or a
//! kill of the service (D-23). The file is `State.json` in the folder `Desktop` of the data folder, outside the settings and
//! the cache, so that a reset and Clear Cache leave it alone (D-52 item 3 of 06-CONTEXT). Only macOS has something to
//! record, so the folder exists only there.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sucrose_platform::IconsSetting;

/// The folder of the data folder that holds the state.
pub const FOLDER: &str = "Desktop";

/// The state file in [`FOLDER`].
const FILE: &str = "State.json";

/// The name the next state is written under before it replaces [`FILE`].
const TEMPORARY: &str = "State.json.tmp";

/// What the state file records. A file of a version that knows fewer fields reads with the others empty, and a field a
/// newer version wrote is kept as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DesktopState {
    /// The file manager's preference for the desktop icons before Sucrose hid them; never Sucrose's own `Hidden`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icons_previous: Option<IconsSetting>,
    /// Fields this version does not know.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// The state in `folder`. A file that is missing is an empty state; one that cannot be read or understood is an empty state
/// with a warning, and stays where it is.
pub fn load(folder: &Path) -> DesktopState {
    let text = match fs::read(folder.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return DesktopState::default(),
        Err(error) => {
            tracing::warn!(%error, "the desktop state cannot be read");
            return DesktopState::default();
        }
    };
    serde_json::from_slice(&text).unwrap_or_else(|error| {
        tracing::warn!(%error, "the desktop state cannot be understood");
        DesktopState::default()
    })
}

/// Replaces the state in `folder` whole (a temporary file, then a rename), so that a kill leaves the old state or the new
/// one. An empty state removes the file.
///
/// # Errors
/// When the folder cannot be made or the file cannot be written, renamed or removed; the old state is then unchanged.
pub fn save(folder: &Path, state: &DesktopState) -> io::Result<()> {
    let file = folder.join(FILE);
    if *state == DesktopState::default() {
        return match fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    fs::create_dir_all(folder)?;
    let temporary = folder.join(TEMPORARY);
    let text = serde_json::to_vec_pretty(state)?;
    let mut written = File::create(&temporary)?;
    written.write_all(&text)?;
    written.sync_all()?;
    drop(written);
    fs::rename(&temporary, file)
}

/// Reads the state, applies `change` and saves it, one caller of this process at a time: every writer of the state goes
/// through here. A change that changes nothing writes nothing, so a file that could not be read is not removed by it.
///
/// # Errors
/// As [`save`].
pub fn update(folder: &Path, change: impl FnOnce(&mut DesktopState)) -> io::Result<()> {
    static WRITERS: Mutex<()> = Mutex::new(());
    let _one = WRITERS.lock().unwrap_or_else(PoisonError::into_inner);
    let before = load(folder);
    let mut state = before.clone();
    change(&mut state);
    if state == before {
        return Ok(());
    }
    save(folder, &state)
}

/// What the tests of the desktop state and of its writers share.
#[cfg(test)]
pub(crate) mod test_support {
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU32, Ordering},
    };

    /// A scratch folder of this test process that starts empty and is removed on drop.
    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new(tag: &str) -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "sucrose-desktop-{}-{}-{tag}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{test_support::Scratch, *};

    fn holding(setting: IconsSetting) -> DesktopState {
        DesktopState {
            icons_previous: Some(setting),
            ..DesktopState::default()
        }
    }

    /// The names of what lies in `folder`.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_state_file_is_replaced_whole_and_goes_when_empty() {
        let scratch = Scratch::new("replace");
        let folder = scratch.0.join(FOLDER);
        assert_eq!(load(&folder), DesktopState::default(), "no folder is an empty state");
        save(&folder, &DesktopState::default()).expect("removing nothing");
        assert!(!folder.exists(), "an empty state makes no folder");

        save(&folder, &holding(IconsSetting::Default)).expect("the first state");
        assert_eq!(load(&folder), holding(IconsSetting::Default));
        // What a killed write left behind is not read, and the next write takes its name over.
        fs::write(folder.join(TEMPORARY), "half a st").expect("a left temporary file");
        assert_eq!(load(&folder), holding(IconsSetting::Default));
        save(&folder, &holding(IconsSetting::Shown)).expect("the second state");
        assert_eq!(load(&folder), holding(IconsSetting::Shown));
        assert_eq!(names(&folder), [FILE], "one file, replaced whole");

        save(&folder, &DesktopState::default()).expect("the empty state");
        assert_eq!(names(&folder), Vec::<String>::new());
    }

    #[test]
    fn the_desktop_state_keeps_fields_it_does_not_know() {
        let scratch = Scratch::new("unknown");
        let folder = scratch.0.clone();
        fs::write(
            folder.join(FILE),
            r#"{"icons_previous":"Shown","pictures":[{"id":1}],"next_picture":2}"#,
        )
        .expect("a newer file");

        assert_eq!(load(&folder).icons_previous, Some(IconsSetting::Shown));
        update(&folder, |state| state.icons_previous = None).expect("the change");

        let text = fs::read_to_string(folder.join(FILE)).expect("the file stays for the other fields");
        let value: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(value, serde_json::json!({"pictures": [{"id": 1}], "next_picture": 2}));
    }

    #[test]
    fn a_desktop_state_that_cannot_be_understood_is_not_removed() {
        let scratch = Scratch::new("unreadable");
        let folder = scratch.0.clone();
        for text in ["not JSON", r#"{"icons_previous":"Sideways"}"#] {
            fs::write(folder.join(FILE), text).expect("the file");
            assert_eq!(load(&folder), DesktopState::default());
            update(&folder, |state| state.icons_previous = None).expect("a change of nothing");
            assert_eq!(fs::read_to_string(folder.join(FILE)).expect("still there"), text);
        }
    }
}

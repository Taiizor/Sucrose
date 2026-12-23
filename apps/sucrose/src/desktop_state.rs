//! What Sucrose changed on the user's desktop and what was there before, so that it can be given back after a crash or a
//! kill of the service (D-23). The file is `State.json` in the folder `Desktop` of the data folder, outside the settings and
//! the cache, so that a reset and Clear Cache leave it alone (D-52 item 3 of 06-CONTEXT). Beside the file lie the copies of
//! the desktop pictures Sucrose set, one for each record. Only macOS has something to record, so the folder exists only
//! there.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sucrose_platform::{IconsSetting, PictureLayout};

/// The folder of the data folder that holds the state.
pub const FOLDER: &str = "Desktop";

/// The state file in [`FOLDER`].
const FILE: &str = "State.json";

/// The name the next state is written under before it replaces [`FILE`].
const TEMPORARY: &str = "State.json.tmp";

/// The most picture records kept: macOS does not say publicly which Space is open, so a record of a Space that was closed
/// for good is never used. Which record goes is [`DesktopState::add_picture`]'s rule.
pub const PICTURE_LIMIT: usize = 32;

/// How long a picture is owed to a Space that does not show its copy, in seconds: 30 days, counted from the first
/// restore that did not meet the copy since Sucrose last set a picture ([`DesktopState::age_pictures`]).
pub const OWED_SECONDS: u64 = 30 * 24 * 60 * 60;

/// One desktop picture Sucrose set on a Space (D-51, D-52 item 3). The copy's own name is what tells, when a Space is
/// open, which record it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureRecord {
    /// The number of the record, never used twice.
    pub id: u64,
    /// The display the picture was set on (its UUID).
    pub display: String,
    /// The copy's file name in [`FOLDER`].
    pub file: String,
    /// What the Space showed before; empty when that is not known. Never a copy of Sucrose's own.
    pub previous: PathBuf,
    /// How that picture was laid; `None` when the OS did not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<PictureLayout>,
    /// The picture from before was given back, or a newer copy took this one's place, on the Space that was written. The
    /// record and its copy stay until [`PICTURE_LIMIT`] pushes them out: the same copy can be on show on other Spaces (a
    /// new Space can take over the picture of the open one, and macOS can show one picture on all Spaces), which must
    /// neither lose their file nor the way back. Such a record is owed nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    /// Since when a restore has been missing this record's copy, in seconds since the Unix epoch; `None` while none has
    /// since the last picture was set. After [`OWED_SECONDS`] the record is done: the person gave that Space another
    /// picture, or closed it, and nothing would ever end the wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owed_since: Option<u64>,
}

impl PictureRecord {
    /// Whether both gave the same way back: the same display, the same picture from before, laid the same.
    fn same_way_back(&self, other: &Self) -> bool {
        self.display.eq_ignore_ascii_case(&other.display)
            && self.previous == other.previous
            && self.layout == other.layout
    }
}

/// What the state file records. A file of a version that knows fewer fields reads with the others empty, and a field a
/// newer version wrote is kept as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DesktopState {
    /// The file manager's preference for the desktop icons before Sucrose hid them; never Sucrose's own `Hidden`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icons_previous: Option<IconsSetting>,
    /// The desktop pictures that are on a Space, the oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<PictureRecord>,
    /// The number of the next picture record. It stays when the records are gone, so that no copy gets the name of an
    /// earlier one: macOS keeps a desktop picture by its path.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_picture: u64,
    /// Fields this version does not know.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde passes the field by reference")]
fn is_zero(number: &u64) -> bool {
    *number == 0
}

impl DesktopState {
    /// Records a picture for `display` whose Space showed `previous` laid as `layout`, and names its copy with
    /// `extension` (none when empty). Returns the record and those that no longer fit in [`PICTURE_LIMIT`], whose copies
    /// the caller removes.
    ///
    /// Every theme change adds a record, so what has to survive is each way back, not each copy: a record whose way back
    /// a newer one of the same display holds goes first (a done one before an owed one), and only when there is none does
    /// the oldest done one, and at last the oldest, go. A Space that still shows the copy of a record that went gets the
    /// picture of [`DesktopState::newest_of`] its display.
    pub fn add_picture(
        &mut self,
        display: &str,
        extension: &str,
        previous: PathBuf,
        layout: Option<PictureLayout>,
    ) -> (PictureRecord, Vec<PictureRecord>) {
        let id = self.next_picture;
        self.next_picture = id.saturating_add(1);
        let file = if extension.is_empty() {
            format!("picture-{id}")
        } else {
            format!("picture-{id}.{extension}")
        };
        let record = PictureRecord {
            id,
            display: display.to_owned(),
            file,
            previous,
            layout,
            done: false,
            owed_since: None,
        };
        // Sucrose is setting pictures, so no record has been waiting in vain.
        for waiting in &mut self.pictures {
            waiting.owed_since = None;
        }
        self.pictures.push(record.clone());
        let mut over = Vec::new();
        while self.pictures.len() > PICTURE_LIMIT {
            over.push(self.pictures.remove(self.first_to_go()));
        }
        (record, over)
    }

    /// Which record gives way at the limit, by the rule of [`DesktopState::add_picture`].
    fn first_to_go(&self) -> usize {
        let held_by_a_newer_one = |at: &usize| {
            let record = &self.pictures[*at];
            self.pictures[at + 1..].iter().any(|newer| record.same_way_back(newer))
        };
        let all = 0..self.pictures.len();
        all.clone()
            .find(|at| self.pictures[*at].done && held_by_a_newer_one(at))
            .or_else(|| all.clone().find(held_by_a_newer_one))
            .or_else(|| self.pictures.iter().position(|record| record.done))
            .unwrap_or(0)
    }

    /// The newest record of `display` that knows a picture from before: the best that is known for a copy the display
    /// shows that has no record.
    pub fn newest_of(&self, display: &str) -> Option<&PictureRecord> {
        self.pictures
            .iter()
            .rev()
            .find(|record| record.display.eq_ignore_ascii_case(display) && !record.previous.as_os_str().is_empty())
    }

    /// Ages the records a restore left owed, at `now` (seconds since the Unix epoch): one that did not wait yet waits from
    /// now on, and one that has waited [`OWED_SECONDS`] is done. It stays with its copy like every done record, so its
    /// Space still gets its picture from a restore that finds it open.
    pub fn age_pictures(&mut self, now: u64) {
        for record in self.pictures.iter_mut().filter(|record| !record.done) {
            match record.owed_since {
                None => record.owed_since = Some(now),
                Some(since) => record.done = now.saturating_sub(since) >= OWED_SECONDS,
            }
        }
    }

    /// Marks the record `id` done ([`PictureRecord::done`]).
    pub fn finish_picture(&mut self, id: u64) {
        if let Some(record) = self.pictures.iter_mut().find(|record| record.id == id) {
            record.done = true;
        }
    }

    /// The record whose copy has the file name of `path`. Whether the path lies in the folder is for the caller to see.
    pub fn record_of(&self, path: &Path) -> Option<&PictureRecord> {
        let name = path.file_name()?;
        self.pictures.iter().find(|record| name == record.file.as_str())
    }

    /// Takes the record `id` out.
    pub fn drop_picture(&mut self, id: u64) -> Option<PictureRecord> {
        let at = self.pictures.iter().position(|record| record.id == id)?;
        Some(self.pictures.remove(at))
    }
}

/// The state in `folder` as the file says it. A file that is missing is an empty state.
///
/// # Errors
/// When the file is there but cannot be read or understood.
fn read(folder: &Path) -> io::Result<DesktopState> {
    let text = match fs::read(folder.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(DesktopState::default()),
        Err(error) => return Err(error),
    };
    serde_json::from_slice(&text).map_err(io::Error::from)
}

/// The state in `folder`, for a caller that only looks. A file that is missing is an empty state; one that cannot be read
/// or understood is an empty state with a warning, and stays where it is ([`update`] writes nothing over it).
pub fn load(folder: &Path) -> DesktopState {
    read(folder).unwrap_or_else(|error| {
        tracing::warn!(%error, "the desktop state cannot be read");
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
/// through here. A change that changes nothing writes nothing. A file that is there but cannot be read or understood is
/// never written over: its records and the value from before would be lost, and the numbers would start again.
///
/// # Errors
/// When the file cannot be read or understood (`change` is then not run), and as [`save`].
pub fn update(folder: &Path, change: impl FnOnce(&mut DesktopState)) -> io::Result<()> {
    static WRITERS: Mutex<()> = Mutex::new(());
    let _one = WRITERS.lock().unwrap_or_else(PoisonError::into_inner);
    let before = read(folder)?;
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
            r#"{"icons_previous":"Shown","later":[{"id":1}],"more":2}"#,
        )
        .expect("a newer file");

        assert_eq!(load(&folder).icons_previous, Some(IconsSetting::Shown));
        update(&folder, |state| state.icons_previous = None).expect("the change");

        let text = fs::read_to_string(folder.join(FILE)).expect("the file stays for the other fields");
        let value: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(value, serde_json::json!({"later": [{"id": 1}], "more": 2}));
    }

    #[test]
    fn a_state_with_only_the_icons_still_reads_and_the_picture_number_stays() {
        let scratch = Scratch::new("pictures");
        let folder = scratch.0.clone();
        fs::write(folder.join(FILE), r#"{"icons_previous":"Shown"}"#).expect("a file of 06-18");
        assert_eq!(load(&folder), holding(IconsSetting::Shown));

        update(&folder, |state| {
            state.icons_previous = None;
            let (record, gone) = state.add_picture("a", "png", PathBuf::from("/before.jpg"), None);
            assert_eq!((record.id, record.file.as_str(), gone.len()), (0, "picture-0.png", 0));
        })
        .expect("a record");
        let state = load(&folder);
        assert_eq!(
            state
                .record_of(Path::new("/anywhere/picture-0.png"))
                .map(|record| record.id),
            Some(0)
        );
        assert_eq!(state.record_of(Path::new("/anywhere/picture-1.png")), None);

        update(&folder, |state| assert!(state.drop_picture(0).is_some())).expect("the record goes");
        let state = load(&folder);
        assert!(state.pictures.is_empty());
        assert_eq!(state.next_picture, 1, "the number is not used again");
    }

    #[test]
    fn a_done_record_goes_before_one_that_is_still_owed() {
        let mut state = DesktopState::default();
        for _ in 0..PICTURE_LIMIT {
            state.add_picture("a", "png", PathBuf::from("/before.jpg"), None);
        }
        state.finish_picture(5);

        let (_, gone) = state.add_picture("a", "png", PathBuf::from("/before.jpg"), None);
        assert_eq!(gone.iter().map(|record| record.id).collect::<Vec<_>>(), [5]);
        let (_, gone) = state.add_picture("a", "png", PathBuf::from("/before.jpg"), None);
        assert_eq!(
            gone.iter().map(|record| record.id).collect::<Vec<_>>(),
            [0],
            "then the oldest"
        );
        assert_eq!(state.pictures.len(), PICTURE_LIMIT);
    }

    #[test]
    fn a_record_waits_thirty_days_from_the_restore_that_first_missed_it() {
        let mut state = DesktopState::default();
        state.add_picture("a", "png", PathBuf::from("/before.jpg"), None);
        let waits = |state: &DesktopState| (state.pictures[0].owed_since, state.pictures[0].done);

        state.age_pictures(1_000);
        assert_eq!(waits(&state), (Some(1_000), false));
        state.age_pictures(1_000 + OWED_SECONDS - 1);
        assert_eq!(waits(&state), (Some(1_000), false));
        // A clock that went back ends nothing.
        state.age_pictures(10);
        assert_eq!(waits(&state), (Some(1_000), false));

        // A picture that is set again starts the wait anew.
        state.add_picture("b", "png", PathBuf::from("/before.jpg"), None);
        assert_eq!(waits(&state), (None, false));
        state.age_pictures(2_000);
        state.age_pictures(2_000 + OWED_SECONDS);
        assert_eq!(waits(&state), (Some(2_000), true));
        assert!(state.pictures.iter().all(|record| record.done));
    }

    #[test]
    fn a_way_back_that_only_one_record_holds_outlives_the_limit() {
        let ids = |records: &[PictureRecord]| records.iter().map(|record| record.id).collect::<Vec<_>>();
        let mut state = DesktopState::default();
        // One Space keeps its own picture while the theme changes over and over on another.
        state.add_picture("a", "png", PathBuf::from("/first.jpg"), None);
        state.finish_picture(0);
        state.add_picture("b", "png", PathBuf::from("/other-display.jpg"), None);
        for _ in 0..3 * PICTURE_LIMIT {
            state.add_picture("a", "png", PathBuf::from("/second.jpg"), None);
        }

        assert_eq!(state.pictures.len(), PICTURE_LIMIT);
        assert_eq!(ids(&state.pictures)[..3], [0, 1, 68]);
        assert_eq!(state.newest_of("A").map(|record| record.id), Some(97));
        assert_eq!(state.newest_of("b").map(|record| record.id), Some(1));
        assert_eq!(state.newest_of("c"), None);

        // A record that knows no picture from before is no answer.
        state.add_picture("b", "png", PathBuf::new(), None);
        assert_eq!(state.newest_of("b").map(|record| record.id), Some(1));
    }

    #[test]
    fn a_desktop_state_that_cannot_be_understood_is_never_written_over() {
        let scratch = Scratch::new("unreadable");
        let folder = scratch.0.clone();
        for text in ["not JSON", r#"{"icons_previous":"Sideways"}"#] {
            fs::write(folder.join(FILE), text).expect("the file");
            assert_eq!(load(&folder), DesktopState::default());
            let mut ran = false;
            let refused = update(&folder, |state| {
                ran = true;
                state.add_picture("a", "png", PathBuf::new(), None);
            })
            .expect_err("a change over an unread file");
            assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
            assert!(!ran, "no number is given out");
            assert_eq!(fs::read_to_string(folder.join(FILE)).expect("still there"), text);
            assert_eq!(names(&folder), [FILE]);
        }
        // A file that cannot be read at all is left alone too.
        fs::remove_file(folder.join(FILE)).expect("the file goes");
        fs::create_dir(folder.join(FILE)).expect("a folder where the file should be");
        assert!(update(&folder, |state| state.icons_previous = Some(IconsSetting::Shown)).is_err());
    }
}

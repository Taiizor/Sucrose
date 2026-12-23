//! The Windows desktop picture and slideshow rows (DESK-09, 05-12).
//!
//! The rules are pure and tested without a desktop: which monitor gets which file ([plan]), which pictures are Sucrose's
//! own and with that what is saved and what is put back ([Ours], [should_save_previous]), how a thumbnail becomes a file
//! the OS can set ([thumbnail_file], [wallpaper_file]), and the order of an apply ([apply_background]), a restore
//! ([restore_background]) and the slideshow rule ([slideshow_rule], [slideshow_toggle]). They talk to the OS through [OsWallpaperOps], whose system implementation
//! calls the `Platform` methods; the tests use a fake that records the calls, because no test may write the
//! maintainer's desktop picture or slideshow.
//!
//! [Driver] is the service's side: it compares what the settings and the placed wallpapers ask for with what was started
//! last, runs one job at a time on a short-lived worker (COM and image decoding never run on the service loop, D-012) and
//! keeps a newer request from being overwritten by the result of an older one. Nothing is written while Background Image
//! is off and no slideshow is active.
//!
//! Where a picture holds only for the Space that is open on a display (macOS, D-51), [SpacedOps] stands between these
//! rules and the OS: every picture it sets is a copy with a name of its own, recorded with what that Space showed before
//! ([desktop_state]), and a restore goes by those records instead of the one stored path.

use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Path, PathBuf},
    thread,
    time::SystemTime,
};

use sucrose_core::{settings::DisplayScreenType, theme};
use sucrose_ipc::portal::{PortalEvent, SettingChange};
use sucrose_platform::{OsWallpaper, PictureLayout, Platform, SpacePicture};

use crate::{
    desktop_state::{self, DesktopState, PictureRecord},
    settings_host::SettingsHost,
};

/// The folder of the Cache the converted thumbnails go to (`Cache/Wallpaper/<theme folder>.png`, each with its
/// `<theme folder>.key`): never the library.
pub const CACHE_FOLDER: &str = "Wallpaper";

/// The pictures the OS takes as they are; every other thumbnail type is converted to PNG first.
const NATIVE: [&str; 4] = ["png", "jpg", "jpeg", "bmp"];

/// The picture types a saved path may name when it is restored: the ones Windows takes as a desktop picture (a browser
/// saves many JPEGs as `.jfif`). A stored path of another type, or without one, is not handed to the OS (T-05-26); a
/// type of this list the OS refuses is its own error.
const IMAGE_TYPES: [&str; 16] = [
    "png", "jpg", "jpeg", "jpe", "jfif", "bmp", "dib", "gif", "webp", "tif", "tiff", "wdp", "jxr", "heic", "heif",
    "avif",
];

/// The largest side and memory a thumbnail may need to be decoded: a theme is untrusted input (T-05-25).
const MAX_SIDE: u32 = 16_384;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;

/// Why the picture or the slideshow could not be changed. The text never holds a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsWallpaperError(String);

impl OsWallpaperError {
    /// An error with this text.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl fmt::Display for OsWallpaperError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OsWallpaperError {}

/// How often a display is looked at again when another Space came up before the picture could be written to it.
const SPACE_TRIES: usize = 3;

/// The OS took a picture and does not show it.
fn not_kept() -> OsWallpaperError {
    OsWallpaperError::new("the OS kept another picture")
}

/// What the OS is asked to do. The system implementation is [SystemOps].
pub trait OsWallpaperOps {
    /// The monitors of the OS picture in the shell's index order with the picture each shows. Reads only.
    ///
    /// # Errors
    /// When the shell cannot be read: that is never an empty list or a monitor without a picture.
    fn monitors(&mut self) -> Result<Vec<OsWallpaper>, OsWallpaperError>;
    /// Whether the background is a slideshow. Reads only.
    fn slideshow_active(&mut self) -> Option<bool>;
    /// Turns the slideshow off; whether anything changed.
    fn disable_slideshow(&mut self) -> Result<bool, OsWallpaperError>;
    /// Sets `file` as the picture of one monitor (its shell path) or of every monitor (`None`).
    fn set_wallpaper(&mut self, monitor: Option<&str>, file: &Path) -> Result<(), OsWallpaperError>;

    /// Sets `file` on one display where a picture holds only for the open Space, only while that Space still shows
    /// `expected`, laid as `layout` says (`None`: filled), and tells a refusal from a call that was taken without the
    /// picture being seen afterwards ([Platform::set_os_wallpaper_over]). Only [SpacedOps] asks for it.
    ///
    /// # Errors
    /// When the OS refused the picture: the Space shows what it showed.
    fn set_wallpaper_over(
        &mut self,
        monitor: &str,
        file: &Path,
        expected: &Path,
        layout: Option<&PictureLayout>,
    ) -> Result<SpacePicture, OsWallpaperError> {
        let _ = (expected, layout);
        self.set_wallpaper(Some(monitor), file).map(|()| SpacePicture::Shown)
    }

    /// Whether setting `picture`, one a monitor showed before, brings back what it showed then
    /// ([Platform::os_picture_restorable]). Only [SpacedOps] asks for it.
    fn can_bring_back(&self, _picture: &Path) -> bool {
        true
    }

    /// Gets what is ours for the job that starts, and adds to it what only these operations know.
    fn judge_by(&mut self, _ours: &mut Ours) {}

    /// Puts back what the records hold for every monitor, whether one was changed; `None` where no records are kept, and
    /// [restore_background] puts the stored path back.
    ///
    /// # Errors
    /// When the monitors cannot be read, or the first refusal of the OS once every monitor was tried.
    fn restore_recorded(&mut self) -> Option<Result<bool, OsWallpaperError>> {
        None
    }

    /// Whether a restore of these operations found a monitor whose picture from before is not known or gone.
    fn previous_unknown(&self) -> bool {
        false
    }

    /// Whether a record remains whose picture from before can be put back.
    fn owed_spaces(&self) -> bool {
        false
    }

    /// Whether the job finished a record: its copy stays and may be on show on other Spaces.
    fn copies_left(&self) -> bool {
        false
    }
}

/// [OsWallpaperOps] over the platform of the running OS.
pub struct SystemOps(Box<dyn Platform>);

impl SystemOps {
    /// The operations of the running OS.
    pub fn new() -> Self {
        Self(sucrose_platform::current())
    }

    /// The operations of the running OS, behind the records of [SpacedOps] where a picture holds only for the open Space.
    pub fn wrapped() -> Box<dyn OsWallpaperOps> {
        let system = Self::new();
        if !system.0.os_wallpaper_is_per_space() {
            return Box::new(system);
        }
        // Without a data folder [SpacedOps] sets nothing, and the service asks for no job then.
        let folder = sucrose_core::paths::data_dir()
            .map(|dir| dir.join(desktop_state::FOLDER))
            .unwrap_or_default();
        Box::new(SpacedOps::new(system, folder))
    }
}

impl OsWallpaperOps for SystemOps {
    fn monitors(&mut self) -> Result<Vec<OsWallpaper>, OsWallpaperError> {
        self.0
            .os_wallpapers()
            .map_err(|error| OsWallpaperError::new(error.to_string()))
    }

    fn slideshow_active(&mut self) -> Option<bool> {
        self.0.slideshow_active()
    }

    fn can_bring_back(&self, picture: &Path) -> bool {
        self.0.os_picture_restorable(picture)
    }

    fn disable_slideshow(&mut self) -> Result<bool, OsWallpaperError> {
        self.0
            .disable_slideshow()
            .map_err(|error| OsWallpaperError::new(error.to_string()))
    }

    fn set_wallpaper(&mut self, monitor: Option<&str>, file: &Path) -> Result<(), OsWallpaperError> {
        self.0
            .set_os_wallpaper(monitor, file)
            .map_err(|error| OsWallpaperError::new(error.to_string()))
    }

    fn set_wallpaper_over(
        &mut self,
        monitor: &str,
        file: &Path,
        expected: &Path,
        layout: Option<&PictureLayout>,
    ) -> Result<SpacePicture, OsWallpaperError> {
        self.0
            .set_os_wallpaper_over(monitor, file, expected, layout)
            .map_err(|error| OsWallpaperError::new(error.to_string()))
    }
}

/// [OsWallpaperOps] where a picture holds only for the Space that is open on a display (macOS, D-51, D-52 item 3).
///
/// **A set of a picture of ours** (the library, the cache or the folder of the copies) puts a copy with a name of its own
/// into the folder, records it with the display and what that Space showed before, saves the record and only then sets
/// the copy. A Space that shows one of ours already keeps the first picture from before, so what is kept is never a
/// picture of Sucrose's (D-25). The record of the copy a Space showed is done once the new one is set.
///
/// **A set of any other picture, and a restore** give each display that shows a recorded copy the picture of its record,
/// laid as it was, and the record is done. A display that shows anything else is left alone. A record whose picture from
/// before is not known, gone or one that its path does not bring back ([OsWallpaperOps::can_bring_back]: the system's
/// default, an Aerial, a dynamic picture) stays, the copy stays on show, and [OsWallpaperOps::previous_unknown] says
/// so: setting such a path would show another picture and call it restored.
///
/// **A set that is not seen** keeps its record and copy. When the display then shows neither the copy nor what was
/// there, another Space was opened right after the set, and the picture counts as set; else the set failed.
///
/// **A copy without a record** that a display shows (its record went at the limit) has the picture of the newest record
/// of that display ([DesktopState::newest_of]), for a restore and as what a new record keeps; without one it stays and
/// [OsWallpaperOps::previous_unknown] says so.
///
/// **A done record** and its copy stay until [desktop_state::PICTURE_LIMIT] pushes them out: the copy can be on show on
/// other Spaces too, and each of them gets the picture back from it at a restore that finds it open. It is owed nothing
/// ([PictureRecord::done]), and a job that finished one says so ([OsWallpaperOps::copies_left]), so that the service goes
/// on looking at the Spaces that are opened.
///
/// Only the open Space of a display is read and written, so a record of another one waits until that Space is open
/// while the service runs. The wait ends: a record that restores have missed for [desktop_state::OWED_SECONDS] is done,
/// as that of a Space the person gave another picture or closed would otherwise wait for ever.
#[derive(Debug)]
pub struct SpacedOps<O> {
    /// The calls of the OS.
    inner: O,
    /// The folder of the copies and of their records.
    folder: PathBuf,
    /// What is ours for the job that runs.
    ours: Ours,
    /// [OsWallpaperOps::previous_unknown].
    previous_unknown: bool,
    /// [OsWallpaperOps::copies_left], of the job that runs.
    copies_left: bool,
}

impl<O: OsWallpaperOps> SpacedOps<O> {
    /// Records in `folder` around `inner`.
    pub fn new(inner: O, folder: PathBuf) -> Self {
        Self {
            inner,
            folder,
            ours: Ours::default(),
            previous_unknown: false,
            copies_left: false,
        }
    }

    /// The displays `monitor` names, each with what it shows.
    fn displays(&mut self, monitor: Option<&str>) -> Result<Vec<OsWallpaper>, OsWallpaperError> {
        let mut displays = self.inner.monitors()?;
        if let Some(named) = monitor {
            displays.retain(|display| display.monitor_path.eq_ignore_ascii_case(named));
        }
        Ok(displays)
    }

    /// Whether `picture` lies in the folder of the copies ([in_copies]).
    fn in_folder(&self, picture: &Path) -> bool {
        in_copies(&self.folder, picture)
    }

    /// The record of the copy `picture`, when it is one.
    fn record_shown(&self, state: &DesktopState, picture: &Path) -> Option<PictureRecord> {
        if !self.in_folder(picture) {
            return None;
        }
        state.record_of(picture).cloned()
    }

    fn change(&self, change: impl FnOnce(&mut DesktopState)) -> Result<(), OsWallpaperError> {
        desktop_state::update(&self.folder, change).map_err(|error| {
            tracing::warn!(%error, "the desktop state cannot be written");
            OsWallpaperError::new("the picture cannot be recorded")
        })
    }

    fn remove_copy(&self, record: &PictureRecord) {
        // The name comes from a file: nothing outside the folder is removed.
        if !single_name(&record.file) {
            return;
        }
        if let Err(error) = fs::remove_file(self.folder.join(&record.file))
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::debug!(%error, record = record.id, "a copy of a picture cannot be removed");
        }
    }

    /// Drops the record and its copy, unless an open display still shows that copy or the displays cannot be read.
    fn forget_unshown(&mut self, record: &PictureRecord) {
        let Ok(displays) = self.inner.monitors() else {
            return;
        };
        let on_show = displays.iter().any(|display| self.is_copy_of(&display.file, record));
        if on_show {
            return;
        }
        // A record that cannot be dropped waits; its copy stays with it.
        if self
            .change(|state| {
                state.drop_picture(record.id);
            })
            .is_ok()
        {
            self.remove_copy(record);
        }
    }

    /// What the display `monitor` shows at this moment: the Space open on it can change at any time, so it is read right
    /// before each write. `None` when the display is not there.
    fn open_on(&mut self, monitor: &str) -> Result<Option<OsWallpaper>, OsWallpaperError> {
        Ok(self.displays(Some(monitor))?.into_iter().next())
    }

    /// Drops a record whose copy was never set anywhere, and the copy.
    fn drop_unused(&self, record: &PictureRecord) {
        if self
            .change(|state| {
                state.drop_picture(record.id);
            })
            .is_ok()
        {
            self.remove_copy(record);
        }
    }

    /// Whether `picture` is the copy of `record`.
    fn is_copy_of(&self, picture: &Path, record: &PictureRecord) -> bool {
        self.in_folder(picture) && picture.file_name().is_some_and(|name| name == record.file.as_str())
    }

    /// Whether the picture from before of a record is there and setting it brings it back.
    fn comes_back(&self, previous: &Path) -> bool {
        previous.is_file() && self.inner.can_bring_back(previous)
    }

    /// Marks `record` done: what was to be done on the Space that was written is done, and the copy stays for the other
    /// Spaces that may show it ([PictureRecord::done]). A record that cannot be marked stays owed.
    fn finish(&mut self, record: &PictureRecord) {
        if self.change(|state| state.finish_picture(record.id)).is_ok() {
            self.copies_left = true;
        }
    }

    /// Sets a copy of `source` on the open Space of the display `monitor`, looking again when another Space came up before
    /// the write.
    fn set_copy(&mut self, monitor: &str, source: &Path) -> Result<(), OsWallpaperError> {
        for _ in 0..SPACE_TRIES {
            let Some(open) = self.open_on(monitor)? else {
                return Err(OsWallpaperError::new("the display is not there"));
            };
            // A copy is set again only to undo a later one (the rollback of a failed apply). A Space that shows no copy
            // has nothing to undo: it is another one, or the user chose its picture.
            if self.in_folder(source) && !self.in_folder(&open.file) {
                return Ok(());
            }
            if self.set_copy_over(&open, source)? {
                return Ok(());
            }
        }
        Err(OsWallpaperError::new("another Space is open"))
    }

    /// Sets a copy of `source` on the Space that `open` was read from, with the record of what that Space showed first.
    /// `false` when another Space is open by now: nothing was written and nothing is recorded.
    fn set_copy_over(&mut self, open: &OsWallpaper, source: &Path) -> Result<bool, OsWallpaperError> {
        let state = desktop_state::load(&self.folder);
        let earlier = self.record_shown(&state, &open.file);
        let (previous, layout) = match &earlier {
            Some(record) => (record.previous.clone(), record.layout.clone()),
            // A copy without a record (its record went at the limit, or the state was lost) has the way back of the
            // newest record of its display, and none without one: a copy is never kept as the picture from before.
            None if self.in_folder(&open.file) => state
                .newest_of(&open.monitor_path)
                .map(|record| (record.previous.clone(), record.layout.clone()))
                .unwrap_or_default(),
            None => (open.file.clone(), open.layout.clone()),
        };
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mut added = None;
        self.change(|state| added = Some(state.add_picture(&open.monitor_path, &extension, previous, layout)))?;
        let Some((record, dropped)) = added else {
            return Err(OsWallpaperError::new("the picture cannot be recorded"));
        };
        for old in &dropped {
            self.remove_copy(old);
        }
        let copy = self.folder.join(&record.file);
        if let Err(error) = fs::copy(source, &copy) {
            tracing::warn!(%error, "the picture cannot be copied");
            self.forget_unshown(&record);
            return Err(OsWallpaperError::new("the picture cannot be copied"));
        }
        match self
            .inner
            .set_wallpaper_over(&open.monitor_path, &copy, &open.file, None)
        {
            Ok(SpacePicture::Shown) => {}
            Ok(SpacePicture::OtherSpace) => {
                self.drop_unused(&record);
                return Ok(false);
            }
            // The OS took the call: the copy may be on that Space even though another Space answers now or the answer
            // came late, so its record and copy stay, like those of a Space that is not open. One more look tells the
            // cases apart: a display that shows neither the copy nor what was there has another Space open, which is
            // no failure of the set.
            Ok(SpacePicture::Unconfirmed) => match self.open_on(&open.monitor_path) {
                // The answer came late: the picture is there.
                Ok(Some(now)) if self.is_copy_of(&now.file, &record) => {}
                Ok(Some(now)) if !now.file.as_os_str().is_empty() && !same_picture(&now.file, &open.file) => {
                    tracing::info!(monitor = %open.monitor_path, record = record.id, "another Space is open, the picture counts as set");
                    // What was on the Space that was left is not known, so the record of an earlier copy stays as it is.
                    return Ok(true);
                }
                _ => {
                    tracing::info!(monitor = %open.monitor_path, record = record.id, "the picture is not seen, its record stays");
                    return Err(not_kept());
                }
            },
            Err(error) => {
                // Nothing was set: the copy goes unless a display shows it.
                self.forget_unshown(&record);
                return Err(error);
            }
        }
        tracing::info!(monitor = %open.monitor_path, record = record.id, "a picture was set on the open Space");
        if let Some(earlier) = earlier {
            self.finish(&earlier);
        }
        Ok(true)
    }

    /// Gives each display `monitor` names that shows a recorded copy the picture of its record; how many got theirs.
    fn put_recorded_back(&mut self, monitor: Option<&str>) -> Result<usize, OsWallpaperError> {
        let displays = self.displays(monitor)?;
        let state = desktop_state::load(&self.folder);
        let mut restored = 0;
        let mut refused = None;
        for named in &displays {
            let Some(open) = self.open_on(&named.monitor_path)? else {
                continue;
            };
            if !self.in_folder(&open.file) {
                continue;
            }
            // A copy without a record gets what the newest record of its display holds; that record is another copy's and
            // is left as it is.
            let own = self.record_shown(&state, &open.file);
            let Some(record) = own.clone().or_else(|| state.newest_of(&open.monitor_path).cloned()) else {
                self.previous_unknown = true;
                tracing::info!(
                    monitor = %open.monitor_path,
                    "the picture from before is not known or gone, the picture stays"
                );
                continue;
            };
            // The path goes to the picture call and nowhere else; one that is no file is only reported (T-06-46), and so
            // is one that the call would not bring back.
            if !self.comes_back(&record.previous) {
                self.previous_unknown = true;
                tracing::info!(
                    monitor = %open.monitor_path,
                    record = record.id,
                    "the picture from before is not known or gone, the picture stays"
                );
                continue;
            }
            let layout = record.layout.as_ref();
            match self
                .inner
                .set_wallpaper_over(&open.monitor_path, &record.previous, &open.file, layout)
            {
                Ok(SpacePicture::Shown) => {
                    restored += 1;
                    // The copy that was on show may be on other Spaces too.
                    self.copies_left = true;
                    if let Some(own) = &own {
                        self.finish(own);
                    }
                }
                // Another Space came up between the look and the write: nothing was written, and the record waits.
                Ok(SpacePicture::OtherSpace) => {
                    tracing::info!(monitor = %open.monitor_path, record = record.id, "another Space is open, the picture waits");
                }
                // The record stays: the Space may still show the copy.
                Ok(SpacePicture::Unconfirmed) => {
                    refused.get_or_insert_with(not_kept);
                }
                Err(error) => {
                    refused.get_or_insert(error);
                }
            }
        }
        // What no display showed waits, and not for ever ([DesktopState::age_pictures]).
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let _ = self.change(|state| state.age_pictures(now));
        match refused {
            Some(error) => Err(error),
            None => Ok(restored),
        }
    }
}

impl<O: OsWallpaperOps> OsWallpaperOps for SpacedOps<O> {
    fn monitors(&mut self) -> Result<Vec<OsWallpaper>, OsWallpaperError> {
        self.inner.monitors()
    }

    fn slideshow_active(&mut self) -> Option<bool> {
        self.inner.slideshow_active()
    }

    fn disable_slideshow(&mut self) -> Result<bool, OsWallpaperError> {
        self.inner.disable_slideshow()
    }

    fn set_wallpaper(&mut self, monitor: Option<&str>, file: &Path) -> Result<(), OsWallpaperError> {
        if !self.ours.holds(file) && !self.in_folder(file) {
            return self.put_recorded_back(monitor).map(|_| ());
        }
        if self.folder.as_os_str().is_empty() {
            return Err(OsWallpaperError::new("there is no folder for the picture's copy"));
        }
        let displays = self.displays(monitor)?;
        if displays.is_empty() && monitor.is_some() {
            return Err(OsWallpaperError::new("the display is not there"));
        }
        for display in &displays {
            self.set_copy(&display.monitor_path, file)?;
        }
        Ok(())
    }

    fn judge_by(&mut self, ours: &mut Ours) {
        // Called once as each job starts.
        self.copies_left = false;
        ours.desktop.clone_from(&self.folder);
        self.ours.clone_from(ours);
    }

    fn restore_recorded(&mut self) -> Option<Result<bool, OsWallpaperError>> {
        Some(self.put_recorded_back(None).map(|restored| {
            if restored > 0 {
                tracing::info!(monitors = restored, "os wallpaper restored");
            } else {
                tracing::info!(
                    reason = "no recorded picture to put back",
                    "os wallpaper restore skipped"
                );
            }
            restored > 0
        }))
    }

    fn previous_unknown(&self) -> bool {
        self.previous_unknown
    }

    fn owed_spaces(&self) -> bool {
        desktop_state::load(&self.folder)
            .pictures
            .iter()
            .any(|record| !record.done && self.comes_back(&record.previous))
    }

    fn copies_left(&self) -> bool {
        self.copies_left
    }
}

/// Whether both answers of the OS name one picture, however the way there is spelled.
fn same_picture(one: &Path, other: &Path) -> bool {
    same_path(one, other) || matches!((fs::canonicalize(one), fs::canonicalize(other)), (Ok(a), Ok(b)) if a == b)
}

/// Whether `picture` lies in `folder`, the folder of the copies, however macOS spells its way there.
fn in_copies(folder: &Path, picture: &Path) -> bool {
    lies_under(picture, folder)
        || picture
            .parent()
            .and_then(|parent| fs::canonicalize(parent).ok())
            .is_some_and(|parent| fs::canonicalize(folder).is_ok_and(|folder| folder == parent))
}

/// A monitor that plays a theme: its shell path (the display path's device path) and the theme's folder name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanTarget {
    /// The display path's device path; `None` when the OS reported none (the monitor cannot be named to the shell).
    pub device_path: Option<String>,
    /// The theme's folder name in the library.
    pub theme: String,
}

/// What [plan] decides from.
pub struct Inputs<'a> {
    /// The display mode.
    pub mode: DisplayScreenType,
    /// The monitors that play, in device-name order.
    pub targets: &'a [PlanTarget],
    /// The shell's monitor paths in its index order.
    pub os_monitors: &'a [String],
    /// The file to set for each theme.
    pub files: &'a BTreeMap<String, PathBuf>,
}

/// Which file goes to which monitor, in the shell's index order (the same inputs give the same plan). Per display each
/// monitor that plays gets the file of its theme, a monitor that plays nothing is left alone, and a monitor the shell
/// does not know by its path is skipped (an entry of the shell without a path names no monitor and is never matched).
/// Span and Duplicate give one file for every monitor (`None`).
pub fn plan(inputs: &Inputs<'_>) -> Vec<(Option<String>, PathBuf)> {
    match inputs.mode {
        DisplayScreenType::PerDisplay => inputs
            .os_monitors
            .iter()
            .filter(|monitor| !monitor.is_empty())
            .filter_map(|monitor| {
                let target = inputs.targets.iter().find(|target| {
                    target
                        .device_path
                        .as_deref()
                        .is_some_and(|path| path.eq_ignore_ascii_case(monitor))
                })?;
                let file = inputs.files.get(&target.theme)?;
                Some((Some(monitor.clone()), file.clone()))
            })
            .collect(),
        DisplayScreenType::SpanAcross | DisplayScreenType::SameDuplicate => inputs
            .targets
            .first()
            .and_then(|target| inputs.files.get(&target.theme))
            .map(|file| (None, file.clone()))
            .into_iter()
            .collect(),
    }
}

/// The path as comparable text: lower case, forward slashes, no trailing slash.
fn comparable(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// Whether `path` lies under `root`.
fn lies_under(path: &Path, root: &Path) -> bool {
    let root = comparable(root);
    if root.is_empty() {
        return false;
    }
    let path = comparable(path);
    path == root || path.starts_with(&format!("{root}/"))
}

/// Whether both name the same file or folder.
fn same_path(one: &Path, other: &Path) -> bool {
    comparable(one) == comparable(other)
}

/// The rule of the user's own picture (DESK-09): what tells a picture Sucrose set from one of the user's own, and with
/// that what is saved before a change and what a restore touches.
///
/// **Ours.** A picture the shell reports is one of ours when it lies under the library, under Sucrose's cache (where
/// the converted thumbnails go), under the folder of the copies where one is kept ([SpacedOps]), under a library folder this run of the service used before (the library was moved or
/// its location changed while the service ran), or is a file an apply of this run set. Every other picture is the
/// user's own; an empty path is nobody's.
///
/// **Saved.** [apply_background] stores one path in `Engine.BackgroundImagePath` (the legacy key holds one), before its
/// first write and only while no monitor shows a picture of ours: the first picture, in the shell's index order, of the
/// monitors this apply changes (of every monitor in Span and Duplicate), unless that path is stored already. While a
/// picture of ours is on show nothing is stored, so a thumbnail never becomes "the user's picture" and a later Use on
/// another monitor never replaces the path that was saved first. Pictures that differ per monitor are therefore not kept
/// one by one.
///
/// **Restored.** [restore_background] sets the stored path, when it names an existing picture file, on exactly the
/// monitors that show a picture of ours now and not the stored one already. A monitor that shows the user's own picture
/// is left alone, so turning Background Image off while no picture of ours is on show writes nothing.
///
/// The earlier library folders and the files that were set are remembered for one run of the service ([Driver] keeps
/// them); after a restart the library and the cache alone tell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ours {
    /// The library folder.
    pub library: PathBuf,
    /// Sucrose's cache folder.
    pub cache: PathBuf,
    /// The library folders this run of the service used before the current one.
    pub earlier_libraries: Vec<PathBuf>,
    /// The files the applies of this run set.
    pub set: Vec<PathBuf>,
    /// The folder of the copies [SpacedOps] sets; empty where none are made.
    pub desktop: PathBuf,
}

impl Ours {
    /// Whether `picture` is one Sucrose set, by the rule above.
    pub fn holds(&self, picture: &Path) -> bool {
        !picture.as_os_str().is_empty()
            && (lies_under(picture, &self.library)
                || lies_under(picture, &self.cache)
                || lies_under(picture, &self.desktop)
                || self.earlier_libraries.iter().any(|root| lies_under(picture, root))
                || self.set.iter().any(|file| same_path(picture, file)))
    }
}

/// Whether `path`, a picture the OS shows now, is the user's own and so may be saved before Sucrose changes it: not when
/// it is empty and not when it is one of ours ([Ours]), so a second Use never stores the first thumbnail as the user's
/// picture (DESK-09).
pub fn should_save_previous(path: &Path, ours: &Ours) -> bool {
    !path.as_os_str().is_empty() && !ours.holds(path)
}

/// Whether the folder name is one name inside the library (no separator, no `..`).
pub(crate) fn single_name(folder: &str) -> bool {
    let mut parts = Path::new(folder).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) && !folder.contains(['/', '\\'])
}

/// Whether an open Space shows a copy of the data folder `data_root`, by what the displays show now (`shown`): only then
/// can a look at a Space that was opened put anything back ([Driver::space_opened]).
pub fn shows_a_copy(data_root: &Path, shown: &[OsWallpaper]) -> bool {
    let folder = data_root.join(desktop_state::FOLDER);
    shown.iter().any(|display| in_copies(&folder, &display.file))
}

/// Whether an earlier run left records of pictures to put back in the data folder `data_root`.
pub fn records_left(data_root: &Path) -> bool {
    desktop_state::load(&data_root.join(desktop_state::FOLDER))
        .pictures
        .iter()
        .any(|record| !record.done)
}

/// The thumbnail file of the theme `folder` of the library: named by its `SucroseInfo.json`, a plain relative name that
/// stays inside the theme folder once links are resolved, and an existing file (T-05-25).
///
/// # Errors
/// When the theme or its thumbnail is missing or leaves the folder.
pub fn thumbnail_file(library: &Path, folder: &str) -> Result<PathBuf, OsWallpaperError> {
    let dir = library.join(folder);
    if !single_name(folder) || !dir.is_dir() {
        return Err(OsWallpaperError::new("the theme folder is missing"));
    }
    let info = theme::read_info(&dir).map_err(|_| OsWallpaperError::new("the theme's info file cannot be read"))?;
    let name = info.thumbnail;
    if name.is_empty() {
        return Err(OsWallpaperError::new("the theme names no thumbnail"));
    }
    if name.starts_with(['/', '\\']) || name.contains([':', '\0']) || name.split(['/', '\\']).any(|part| part == "..") {
        return Err(OsWallpaperError::new("the theme's thumbnail leaves its folder"));
    }
    let file = dir.join(&name);
    if !file.is_file() {
        return Err(OsWallpaperError::new("the theme has no thumbnail file"));
    }
    let real = fs::canonicalize(&file).map_err(|_| OsWallpaperError::new("the theme's thumbnail cannot be read"))?;
    let root = fs::canonicalize(&dir).map_err(|_| OsWallpaperError::new("the theme folder cannot be read"))?;
    if !real.starts_with(&root) {
        return Err(OsWallpaperError::new("the theme's thumbnail leaves its folder"));
    }
    Ok(file)
}

/// Whether `path` has one of the extensions (case does not matter).
fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| list.iter().any(|known| extension.eq_ignore_ascii_case(known)))
}

/// What a converted picture was made from: the thumbnail's path, its length and its modification time. `None` when
/// the file's length or time cannot be read, which never matches a stored key.
fn source_key(thumbnail: &Path) -> Option<String> {
    let meta = fs::metadata(thumbnail).ok()?;
    let modified = match meta.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => after.as_nanos().to_string(),
        Err(before) => format!("-{}", before.duration().as_nanos()),
    };
    Some(format!("{}\n{}\n{modified}", thumbnail.display(), meta.len()))
}

/// Writes `content` to `target` through `<target>.part` and a rename, so a file that is there is whole.
fn write_whole(target: &Path, content: &[u8]) -> std::io::Result<()> {
    let mut partial = target.as_os_str().to_owned();
    partial.push(".part");
    let partial = PathBuf::from(partial);
    fs::write(&partial, content)
        .and_then(|()| fs::rename(&partial, target))
        .inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })
}

/// The file the OS sets for `thumbnail`, the thumbnail of the theme `folder`: a PNG, JPEG or bitmap as it is; anything
/// else (a WebP, a GIF) decoded and written as `<cache>/Wallpaper/<folder>.png`, so nothing is ever written into the
/// library (05-RESEARCH Pitfall 12) and two themes never share a file, wherever in its theme the thumbnail lies. Next to
/// the PNG, `<folder>.key` holds what it was converted from ([source_key]). A converted file is used again only while
/// that key is the one of the thumbnail now: a thumbnail that was replaced, also by a file with an older modification
/// time, or that is another file of the theme, is converted again. The key is removed before the PNG is replaced and
/// written after it, so a key never stands next to a PNG of another source.
///
/// # Errors
/// When `folder` is not one folder name, the picture cannot be decoded within the limits or the PNG cannot be written.
pub fn wallpaper_file(thumbnail: &Path, folder: &str, cache: &Path) -> Result<PathBuf, OsWallpaperError> {
    if has_extension(thumbnail, &NATIVE) {
        return Ok(thumbnail.to_path_buf());
    }
    if !single_name(folder) {
        return Err(OsWallpaperError::new("the theme folder is missing"));
    }
    let target_dir = cache.join(CACHE_FOLDER);
    let target = target_dir.join(format!("{folder}.png"));
    let key_file = target_dir.join(format!("{folder}.key"));
    let key = source_key(thumbnail);
    if let Some(key) = &key
        && target.is_file()
        && fs::read_to_string(&key_file).is_ok_and(|stored| stored == *key)
    {
        return Ok(target);
    }
    let mut reader = image::ImageReader::open(thumbnail)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|_| OsWallpaperError::new("the thumbnail cannot be read"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|_| OsWallpaperError::new("the thumbnail cannot be decoded"))?;
    fs::create_dir_all(&target_dir).map_err(|_| OsWallpaperError::new("the cache folder cannot be created"))?;
    match fs::remove_file(&key_file) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(OsWallpaperError::new("the converted picture cannot be written")),
    }
    let partial = target_dir.join(format!("{folder}.png.part"));
    decoded
        .save_with_format(&partial, image::ImageFormat::Png)
        .map_err(|_| OsWallpaperError::new("the converted picture cannot be written"))?;
    fs::rename(&partial, &target).map_err(|_| {
        let _ = fs::remove_file(&partial);
        OsWallpaperError::new("the converted picture cannot be written")
    })?;
    // Without its key the PNG is whole and is the picture of this thumbnail: it is set, and converted again next time.
    if let Some(key) = key
        && let Err(error) = write_whole(&key_file, key.as_bytes())
    {
        tracing::debug!(%error, "the key of a converted thumbnail cannot be written, it is converted again next time");
    }
    Ok(target)
}

/// What an apply needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundRequest {
    /// What tells a picture of ours ([Ours]); its library is where the thumbnails come from and its cache where a
    /// converted one goes. [run_job] takes it from its job.
    pub ours: Ours,
    /// The display mode.
    pub mode: DisplayScreenType,
    /// The monitors that play.
    pub targets: Vec<PlanTarget>,
    /// `Engine.DisableSlideshow`: the slideshow is turned off before the pictures are set.
    pub disable_slideshow: bool,
    /// `Engine.BackgroundImagePath` as stored now. [run_job] takes it from its job.
    pub saved: String,
}

/// The monitor an entry of the shell's list names to [OsWallpaperOps::set_wallpaper]: its path, or every monitor for the
/// one entry without a path (the shell object is missing and the old call answered).
fn named(monitor: &OsWallpaper) -> Option<&str> {
    (!monitor.monitor_path.is_empty()).then_some(monitor.monitor_path.as_str())
}

/// Undoes the sets of an apply that failed part-way: every monitor that shows another picture now than in `before` gets
/// the picture it showed then. The shell is read again to know which monitors changed (the OS can refuse the position
/// after it took the picture), so a set that was refused outright causes no further write: a set fills the position
/// and ends a slideshow even when the picture is the same. Best effort: a monitor that showed no picture keeps what it
/// got, and what cannot be read or put back is logged.
fn put_back(ops: &mut dyn OsWallpaperOps, before: &[OsWallpaper]) {
    let now = match ops.monitors() {
        Ok(now) => now,
        Err(error) => {
            tracing::warn!(%error, "os wallpaper rollback failed");
            return;
        }
    };
    let (mut restored, mut refused, mut left) = (0_usize, 0_usize, 0_usize);
    for monitor in before {
        let changed = now
            .iter()
            .find(|shown| shown.monitor_path == monitor.monitor_path)
            .is_some_and(|shown| !same_path(&shown.file, &monitor.file));
        if !changed {
            continue;
        }
        if monitor.file.as_os_str().is_empty() {
            left += 1;
            continue;
        }
        match ops.set_wallpaper(named(monitor), &monitor.file) {
            Ok(()) => restored += 1,
            Err(error) => {
                refused += 1;
                tracing::warn!(%error, "os wallpaper rollback failed");
            }
        }
    }
    tracing::warn!(restored, refused, left, "os wallpaper rolled back");
}

/// The picture to store before `planned` is written, by the rule on [Ours]: none while a monitor shows a picture of
/// ours; else the first picture, in the shell's index order, of the monitors `planned` changes (of every monitor for the
/// entry that names them all), unless it is the path stored already.
fn picture_to_save<'a>(
    monitors: &'a [OsWallpaper],
    planned: &[(Option<String>, PathBuf)],
    request: &BackgroundRequest,
) -> Option<&'a Path> {
    if monitors.iter().any(|monitor| request.ours.holds(&monitor.file)) {
        return None;
    }
    let changed = |monitor: &OsWallpaper| {
        planned.iter().any(|(target, _)| {
            target
                .as_deref()
                .is_none_or(|path| path.eq_ignore_ascii_case(&monitor.monitor_path))
        })
    };
    monitors
        .iter()
        .filter(|monitor| changed(monitor))
        .map(|monitor| monitor.file.as_path())
        .find(|file| should_save_previous(file, &request.ours))
        .filter(|file| file.to_string_lossy() != request.saved)
}

/// What an apply did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    /// The files that were set, one for each planned monitor in the shell's index order (one in all for the entry that
    /// names every monitor): pictures of ours from now on.
    Set(Vec<PathBuf>),
    /// The shell is not ready for this apply: its monitors and their pictures cannot be read (Explorer is not up yet,
    /// or is going down), or none of the monitors it lists is a monitor that plays (a display without a device path, or
    /// one the shell does not list). Nothing was saved and nothing was written. That is not a failure: Background Image
    /// stays on and the request is owed, which [Driver] tries again when the shell starts or the displays change.
    NotReady {
        /// How many monitors play.
        targets: usize,
        /// How many monitors the shell lists; `None` when they cannot be read.
        monitors: Option<usize>,
    },
}

/// Sets the Windows picture from the themes' thumbnails. In this order, and the first step that fails ends it: every
/// thumbnail is resolved and checked (the file exists, a WebP decodes and its PNG is written to the Cache) with no OS or
/// settings write; the shell's monitors and their pictures are read, and when they cannot be read, or none of them is a
/// monitor that plays, the apply ends there as [Applied::NotReady], logged once as a warning with the counts; the
/// picture the user has is saved through `save` when the rule on [Ours] says so; the slideshow is turned off when
/// asked; then each planned monitor is set in the shell's index order. A missing thumbnail therefore changes nothing,
/// and neither does a shell that cannot be read: nothing is written before the picture it would replace is known, and
/// that is no failure. A set that fails ends the apply and the monitors it had changed until then get the pictures back
/// that they showed before (`put_back`); a slideshow that was turned off stays off.
///
/// # Errors
/// The reason the picture could not be set; it never names a path.
pub fn apply_background(
    ops: &mut dyn OsWallpaperOps,
    request: &BackgroundRequest,
    save: &mut dyn FnMut(&str) -> Result<(), OsWallpaperError>,
) -> Result<Applied, OsWallpaperError> {
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for target in &request.targets {
        if files.contains_key(&target.theme) {
            continue;
        }
        let thumbnail = thumbnail_file(&request.ours.library, &target.theme)?;
        files.insert(
            target.theme.clone(),
            wallpaper_file(&thumbnail, &target.theme, &request.ours.cache)?,
        );
    }
    let targets = request.targets.len();
    let monitors = match ops.monitors() {
        Ok(monitors) => monitors,
        Err(error) => {
            tracing::warn!(targets, %error, reason = "the shell cannot be read", "os wallpaper skipped");
            return Ok(Applied::NotReady {
                targets,
                monitors: None,
            });
        }
    };
    let paths: Vec<String> = monitors.iter().map(|monitor| monitor.monitor_path.clone()).collect();
    let planned = plan(&Inputs {
        mode: request.mode,
        targets: &request.targets,
        os_monitors: &paths,
        files: &files,
    });
    if planned.is_empty() {
        let monitors = monitors.len();
        tracing::warn!(
            targets,
            monitors,
            reason = "no monitor of the shell is a monitor that plays",
            "os wallpaper skipped"
        );
        return Ok(Applied::NotReady {
            targets,
            monitors: Some(monitors),
        });
    }
    if let Some(current) = picture_to_save(&monitors, &planned, request) {
        save(&current.to_string_lossy())?;
    }
    if request.disable_slideshow {
        ops.disable_slideshow()?;
    }
    for (index, (monitor, file)) in planned.iter().enumerate() {
        if let Err(error) = ops.set_wallpaper(monitor.as_deref(), file) {
            put_back(ops, &monitors);
            return Err(error);
        }
        match monitor {
            Some(_) => tracing::info!(monitor = index, "os wallpaper set"),
            None => tracing::info!(monitor = "all", "os wallpaper set"),
        }
    }
    Ok(Applied::Set(planned.into_iter().map(|(_, file)| file).collect()))
}

/// Puts the picture stored in `Engine.BackgroundImagePath` back (the legacy `ResetDefault`), by the rule on [Ours]: on
/// the monitors that show a picture of ours now and not the stored one already, each of which is tried. A stored path
/// that is empty, missing or not a picture file sets nothing and asks the OS nothing (T-05-26); with no picture of ours
/// on show nothing is set either. Returns whether a picture was restored.
///
/// # Errors
/// When the shell cannot be read (nothing is written then), or the first refusal of the OS once every monitor was tried.
pub fn restore_background(ops: &mut dyn OsWallpaperOps, saved: &str, ours: &Ours) -> Result<bool, OsWallpaperError> {
    let path = Path::new(saved);
    let reason = if saved.trim().is_empty() {
        Some("none saved")
    } else if !path.is_file() {
        Some("missing")
    } else if !has_extension(path, &IMAGE_TYPES) {
        Some("not an image")
    } else {
        None
    };
    if let Some(reason) = reason {
        tracing::info!(reason, "os wallpaper restore skipped");
        return Ok(false);
    }
    let monitors = ops.monitors()?;
    let shown: Vec<&OsWallpaper> = monitors.iter().filter(|monitor| ours.holds(&monitor.file)).collect();
    let stale: Vec<&OsWallpaper> = shown
        .iter()
        .copied()
        .filter(|monitor| !same_path(&monitor.file, path))
        .collect();
    if stale.is_empty() {
        let reason = if shown.is_empty() { "not ours" } else { "already shown" };
        tracing::info!(reason, "os wallpaper restore skipped");
        return Ok(false);
    }
    let mut refused = None;
    for monitor in &stale {
        if let Err(error) = ops.set_wallpaper(named(monitor), path) {
            refused.get_or_insert(error);
        }
    }
    match refused {
        Some(error) => Err(error),
        None => {
            tracing::info!(monitors = stale.len(), "os wallpaper restored");
            Ok(true)
        }
    }
}

/// The slideshow rule of a wallpaper that is applied: the slideshow is turned off only when it is active (nothing is
/// written otherwise), and the check is logged. Returns (active, changed).
///
/// # Errors
/// When the slideshow is active and cannot be turned off.
pub fn slideshow_rule(ops: &mut dyn OsWallpaperOps) -> Result<(bool, bool), OsWallpaperError> {
    let active = ops.slideshow_active().unwrap_or(false);
    let changed = if active { ops.disable_slideshow()? } else { false };
    tracing::info!(active, changed, "os slideshow checked");
    Ok((active, changed))
}

/// Windows Slideshow turned on (UI-SPEC E2): while a wallpaper is applied and the slideshow is active it is turned off
/// first, and a slideshow that cannot be turned off refuses the change. Every other case needs no OS call.
///
/// # Errors
/// When the slideshow cannot be turned off.
pub fn slideshow_toggle(
    ops: &mut dyn OsWallpaperOps,
    wanted: bool,
    wallpaper_applied: bool,
) -> Result<(), OsWallpaperError> {
    if !wanted || !wallpaper_applied || ops.slideshow_active() != Some(true) {
        return Ok(());
    }
    ops.disable_slideshow().map(|_| ())
}

/// A failed apply: Background Image is stored as off and the Portal is told, in this order, the new value and then the
/// failure. A failure to save the value is logged; the Portal is told the same.
pub fn background_failed(host: &mut SettingsHost) -> Vec<PortalEvent> {
    if let Err(reason) = host.update(|settings| settings.engine.background_image = false) {
        tracing::warn!(%reason, "Background Image cannot be turned off in the settings");
    }
    vec![
        PortalEvent::Changed(SettingChange::WallpaperBackgroundImage(false)),
        PortalEvent::BackgroundImageFailed,
    ]
}

/// What the settings and the placed wallpapers ask of the OS picture now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// `Engine.BackgroundImage`.
    pub background: bool,
    /// `Engine.DisableSlideshow`.
    pub disable_slideshow: bool,
    /// `Engine.DisableSlideshowLive`.
    pub live: bool,
    /// The display mode.
    pub mode: DisplayScreenType,
    /// The monitors that play and what, in device-name order.
    pub targets: Vec<PlanTarget>,
    /// The library folder.
    pub library: PathBuf,
    /// Sucrose's cache folder.
    pub cache: PathBuf,
}

impl Wanted {
    /// Whether this asks for an apply: Background Image is on and a wallpaper is placed.
    fn applies(&self) -> bool {
        self.background && !self.targets.is_empty()
    }
}

/// One run of the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Put the saved picture back (Background Image went off, the wallpaper stopped, or an apply failed).
    pub restore: bool,
    /// Set the pictures (Background Image is on and a wallpaper is placed).
    pub apply: Option<BackgroundRequest>,
    /// Apply the slideshow rule (Windows Slideshow is on and a wallpaper is placed).
    pub live: bool,
    /// `Engine.BackgroundImagePath` as stored when the job starts.
    pub saved: String,
    /// What tells a picture of ours when the job starts ([Ours]): the restore and the apply both judge by it.
    pub ours: Ours,
}

/// What a job did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ran {
    /// Why the apply failed, if it did.
    pub failed: Option<OsWallpaperError>,
    /// The shell was not ready for the apply ([Applied::NotReady]): nothing was written and nothing failed.
    pub not_ready: bool,
    /// The files the apply set: pictures of ours from now on ([Ours]).
    pub set: Vec<PathBuf>,
    /// A restore found a monitor whose picture from before is not known or gone: the picture stayed.
    pub previous_unknown: bool,
    /// Records of pictures to put back remain ([SpacedOps]).
    pub owed_spaces: bool,
    /// The job finished a record: its copy may be on show on other Spaces ([OsWallpaperOps::copies_left]).
    pub copies_left: bool,
}

/// Runs a job: the restore first, then the apply, then the slideshow rule. Returns why the apply failed, if it did,
/// whether the shell was not ready for it, and the files it set; a restore or a slideshow failure is logged and changes
/// no setting.
pub fn run_job(
    ops: &mut dyn OsWallpaperOps,
    job: &Job,
    save: &mut dyn FnMut(&str) -> Result<(), OsWallpaperError>,
) -> Ran {
    let mut ours = job.ours.clone();
    ops.judge_by(&mut ours);
    if job.restore {
        let restored = match ops.restore_recorded() {
            Some(restored) => restored,
            None => restore_background(ops, &job.saved, &ours),
        };
        if let Err(error) = restored {
            tracing::warn!(%error, "os wallpaper restore failed");
        }
    }
    let mut ran = Ran::default();
    if let Some(request) = &job.apply {
        let request = BackgroundRequest {
            saved: job.saved.clone(),
            ours,
            ..request.clone()
        };
        match apply_background(ops, &request, save) {
            Ok(Applied::Set(set)) => ran.set = set,
            // Nothing was set and nothing failed: the setting stays as it is and the request is owed.
            Ok(Applied::NotReady { .. }) => ran.not_ready = true,
            Err(error) => {
                tracing::warn!(%error, "os wallpaper failed");
                ran.failed = Some(error);
            }
        }
    }
    if job.live
        && let Err(error) = slideshow_rule(ops)
    {
        tracing::warn!(%error, "os slideshow disable failed");
    }
    ran.previous_unknown = ops.previous_unknown();
    ran.owed_spaces = ops.owed_spaces();
    ran.copies_left = ops.copies_left();
    ran
}

/// What the worker reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// The generation of the job that ended.
    pub generation: u64,
    /// Why the apply failed, if it did.
    pub failed: Option<String>,
    /// The shell was not ready for the apply ([Ran::not_ready]).
    pub not_ready: bool,
    /// The files the apply set ([Ran::set]).
    pub set: Vec<PathBuf>,
    /// The picture from before is not known or gone ([Ran::previous_unknown]).
    pub previous_unknown: bool,
    /// Records of pictures to put back remain ([Ran::owed_spaces]).
    pub owed_spaces: bool,
    /// The job finished a record ([Ran::copies_left]).
    pub copies_left: bool,
    /// The job was to put pictures back ([Job::restore]).
    pub restored: bool,
}

impl Finished {
    /// Whether the job leaves a picture that should be back and is not: one from before that is lost, or, after a
    /// restore, one that waits for its Space. Records that remain after a set are the normal state.
    pub fn not_back_everywhere(&self) -> bool {
        self.previous_unknown || (self.restored && self.owed_spaces)
    }
}

/// Starts a job on a short-lived thread; `deliver` gets the outcome, also when the job panics. `false` when the
/// thread cannot start.
pub fn spawn_job(
    generation: u64,
    job: Job,
    deliver: impl FnOnce(Finished) + Send + 'static,
    mut save: impl FnMut(&str) -> Result<(), OsWallpaperError> + Send + 'static,
) -> bool {
    let started = thread::Builder::new().name("os-wallpaper".to_owned()).spawn(move || {
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_job(SystemOps::wrapped().as_mut(), &job, &mut save)
        }))
        .unwrap_or_else(|_| {
            tracing::error!("the OS wallpaper worker panicked");
            Ran {
                failed: job.apply.as_ref().map(|_| OsWallpaperError::new("the worker panicked")),
                ..Ran::default()
            }
        });
        deliver(Finished {
            generation,
            failed: ran.failed.map(|error| error.to_string()),
            not_ready: ran.not_ready,
            set: ran.set,
            previous_unknown: ran.previous_unknown,
            owed_spaces: ran.owed_spaces,
            copies_left: ran.copies_left,
            restored: job.restore,
        });
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the os-wallpaper thread");
            false
        }
    }
}

/// Starts the check of Windows Slideshow turned on on a short-lived thread; `deliver` gets the result. `false` when the
/// thread cannot start.
pub fn spawn_toggle(deliver: impl FnOnce(Result<(), OsWallpaperError>) + Send + 'static) -> bool {
    let started = thread::Builder::new().name("os-slideshow".to_owned()).spawn(move || {
        let result = std::panic::catch_unwind(|| slideshow_toggle(&mut SystemOps::new(), true, true))
            .unwrap_or_else(|_| Err(OsWallpaperError::new("the slideshow check panicked")));
        if let Err(error) = &result {
            tracing::warn!(%error, "os slideshow disable failed");
        }
        deliver(result);
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the os-slideshow thread");
            false
        }
    }
}

/// The answer of [Driver::hold_toggle].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// The change goes on as it is.
    Pass,
    /// The OS is asked first (on a worker); the change is stored only if that works.
    Check,
}

/// What the service remembers between two looks at the OS picture. This comment is the contract of the driver; each of
/// its statements has a test.
///
/// **A look** ([Driver::follow]) compares what is wanted now ([Wanted]) with what the last look saw. When that changed
/// it hands out one job: an apply while Background Image is on and a wallpaper is placed; a restore when Background
/// Image went off after it was on, and when it stays on and the wallpaper stopped, which is when the monitors that play
/// go from some to none (the tray Close, a rule that closed every wallpaper, the service closing: the legacy engine
/// puts the picture back at every stop); and the slideshow rule while Windows Slideshow is on and a wallpaper is
/// placed. A wallpaper that is placed again is applied again. The same look again hands out nothing, an OS without
/// the capability is never asked, and while Background Image and Windows Slideshow have both been off since the
/// service started no look hands out anything.
///
/// **One job at a time.** While a job runs a newer one waits; a still newer one replaces the one that waits, and keeps
/// its restore unless it applies itself. A result that is not the running job's changes nothing, except that the files
/// it set are remembered.
///
/// **Spaces** (macOS, D-51). A picture holds only for the Space that is open, so a restore leaves records of the other
/// Spaces behind. While one remains, and for the rest of the run once a job has finished a record (another Space can show
/// the same copy: a new one takes over the open one's picture), and the restore condition holds (Background Image off or
/// no wallpaper placed), [Driver::watches_spaces] asks the service to watch for another Space, and each one that is opened
/// showing a copy ([Driver::space_opened]) hands out one restore-only job, after the running job when there is one. A
/// start that finds records ([Driver::records_found]) puts back what is on show at its first look when Background Image
/// is off.
///
/// **A picture that is lost** (the job says the picture from before is not known or gone) is told to the Portal once
/// for each time Background Image goes off after it was on ([Next::tell_previous_unknown]): by the restore of that
/// turn, or by the first later one of a Space opened after it. A stop, a start and every further restore say nothing.
///
/// **After a job** ([Driver::done]) the driver remembers, by the outcome of the apply:
/// - *Set*: the files, as pictures of ours ([Ours]), next to the library folders used before the current one.
/// - *Not ready* ([Applied::NotReady]): that the request is owed. Background Image stays on and the same look hands out
///   nothing. The next start of the shell or change of the displays ([Driver::shell_changed]) hands the apply out once
///   more, without the slideshow rule, which ran already: one job for any number of such events before the next look,
///   none while nothing is owed, and never by a timer. A newer request replaces the owed one.
/// - *Failed* (a thumbnail, the save, a write): that Background Image is to be turned off ([Next::turn_off]), when the
///   request still is what is asked, and the request itself, which is not tried again while the same is asked, whether
///   or not the off value could be stored. Any other request forgets it. One restore starts at once ([Next::job]): off
///   means the user's own picture is back, so the saved picture goes where a thumbnail of an earlier apply is still on
///   show, and nothing is written where none is. The look at the stored off value starts no second restore.
#[derive(Debug)]
pub struct Driver {
    /// Whether this OS can set the picture ([sucrose_platform::Capabilities::os_wallpaper]).
    capable: bool,
    /// What the last started job was for.
    last: Option<Wanted>,
    /// The generation of the job that runs, if one does.
    running: Option<u64>,
    /// The newest job that waits for the running one; a newer request replaces it.
    pending: Option<Job>,
    /// The generation of the last job that was started.
    generation: u64,
    /// The Windows Slideshow change the worker approved, to be let through once.
    approved: bool,
    /// The library folders this run used before the current one ([Ours::earlier_libraries]).
    earlier_libraries: Vec<PathBuf>,
    /// The files the applies of this run set ([Ours::set]).
    set: Vec<PathBuf>,
    /// The request whose apply failed, as it was asked (Background Image on): it is not tried again while the same is
    /// asked, whether or not the off value could be stored.
    failed_for: Option<Wanted>,
    /// The shell was not ready for the apply of the last look: it is owed.
    owed: bool,
    /// The shell started or the displays changed since the last job started ([Driver::shell_changed]).
    nudged: bool,
    /// A record of a picture to put back remains: what the last job said, or what the start found
    /// ([Driver::records_found]).
    records_owed: bool,
    /// A job of this run finished a record: its copy may be on show on a Space that was not looked at.
    copies_out: bool,
    /// A Space was opened while a job ran: it is looked at when that job has ended.
    space_waits: bool,
    /// The person turned Background Image off and no picture has been reported as lost for that yet
    /// ([Next::tell_previous_unknown]).
    tell_owed: bool,
}

/// Adds `path` to `list` unless it is empty or there already.
fn remember(list: &mut Vec<PathBuf>, path: &Path) {
    if !path.as_os_str().is_empty() && !list.iter().any(|known| same_path(known, path)) {
        list.push(path.to_path_buf());
    }
}

/// What the end of a job leaves to do.
#[derive(Debug, PartialEq, Eq)]
pub struct Next {
    /// The job that starts now: the one that waited, or the restore that follows a failed apply.
    pub job: Option<(u64, Job)>,
    /// Background Image is to be turned off (the apply failed and nothing newer was asked).
    pub turn_off: bool,
    /// The Portal is to be told that the picture from before could not be brought back.
    pub tell_previous_unknown: bool,
}

impl Driver {
    /// A driver for an OS that can (`capable`) or cannot set the picture.
    pub fn new(capable: bool) -> Self {
        Self {
            capable,
            last: None,
            running: None,
            pending: None,
            generation: 0,
            approved: false,
            earlier_libraries: Vec::new(),
            set: Vec::new(),
            failed_for: None,
            owed: false,
            nudged: false,
            records_owed: false,
            copies_out: false,
            space_waits: false,
            tell_owed: false,
        }
    }

    /// Looks at what is wanted now. Returns the job to start now: none when nothing changed since the last look, when
    /// nothing is asked (Background Image off with no earlier on, no slideshow rule), or when a job runs (the job
    /// waits, and a newer one replaces it). Background Image going off after it was on asks for a restore, which puts the
    /// saved picture back where a picture of ours is on show ([Ours]); so does a wallpaper that stops while Background
    /// Image stays on (the monitors that play go from some to none), as the legacy engine does at every stop. A
    /// library folder that is not the one of the last look is remembered as an earlier one, so its thumbnails stay ours
    /// after a move.
    ///
    /// A request whose apply failed is not tried again while the same is asked: the failure turns Background Image off,
    /// but where that value cannot be stored (no settings file, a file of a newer build, a write error) the settings
    /// keep asking for it, and every new try would fail, toast and ask again without end. A look that asks anything
    /// else (another theme, another monitor, the setting off) forgets the failure, so a real change tries once more.
    ///
    /// A request the shell was not ready for is owed: the same look hands out nothing, and the look after the shell
    /// started or the displays changed ([Driver::shell_changed]) hands its apply out once more.
    pub fn follow(&mut self, wanted: Wanted, saved: &str) -> Option<(u64, Job)> {
        if !self.capable || self.failed_for.as_ref() == Some(&wanted) {
            return None;
        }
        self.failed_for = None;
        let first = self.last.is_none();
        let unchanged = self.last.as_ref() == Some(&wanted);
        // A nudge counts once, and only while no job runs: one that comes while a job runs is kept until that job has
        // ended, because the job may have read the shell before it.
        let again = self.running.is_none() && std::mem::take(&mut self.nudged) && self.owed && unchanged;
        if unchanged && !again {
            return None;
        }
        // What was owed is tried again now, or a newer request replaces it.
        self.owed = false;
        if let Some(last) = &self.last
            && !same_path(&last.library, &wanted.library)
        {
            remember(&mut self.earlier_libraries, &last.library);
        }
        let ours = self.ours(&wanted);
        let was_on = self.last.as_ref().is_some_and(|last| last.background);
        if wanted.background {
            self.tell_owed = false;
        } else if was_on {
            self.tell_owed = true;
        }
        let placed = !wanted.targets.is_empty();
        // The wallpaper stopped while Background Image stays on: the thumbnails go, the user's picture comes back.
        let stopped = wanted.background && !placed && self.last.as_ref().is_some_and(Wanted::applies);
        let mut job = Job {
            // At a start, a picture an earlier run left on show goes back when the setting is off.
            restore: (was_on && !wanted.background) || stopped || (first && self.records_owed && !wanted.background),
            apply: (wanted.background && placed).then(|| BackgroundRequest {
                ours: ours.clone(),
                mode: wanted.mode,
                targets: wanted.targets.clone(),
                disable_slideshow: wanted.disable_slideshow,
                saved: saved.to_owned(),
            }),
            // The slideshow rule ran with the job that is tried again.
            live: wanted.live && placed && !again,
            saved: saved.to_owned(),
            ours,
        };
        self.last = Some(wanted);
        if !job.restore && job.apply.is_none() && !job.live {
            return None;
        }
        if self.running.is_some() {
            // A restore that waits is not lost to a newer look that asks for nothing to put back.
            if let Some(waiting) = self.pending.take()
                && waiting.restore
                && job.apply.is_none()
            {
                job.restore = true;
            }
            self.pending = Some(job);
            return None;
        }
        Some(self.start(job))
    }

    /// What tells a picture of ours for a job of `wanted` that starts now ([Ours]).
    fn ours(&self, wanted: &Wanted) -> Ours {
        Ours {
            library: wanted.library.clone(),
            cache: wanted.cache.clone(),
            earlier_libraries: self.earlier_libraries.clone(),
            set: self.set.clone(),
            desktop: PathBuf::new(),
        }
    }

    /// A job that only puts back what was there, judged by `wanted`.
    fn restore_only(&self, wanted: &Wanted, saved: &str) -> Job {
        Job {
            restore: true,
            apply: None,
            live: false,
            saved: saved.to_owned(),
            ours: self.ours(wanted),
        }
    }

    fn start(&mut self, job: Job) -> (u64, Job) {
        // A restore looks at the open Spaces from now on.
        if job.restore {
            self.space_waits = false;
        }
        self.generation += 1;
        self.running = Some(self.generation);
        // The job reads the shell from now on: a start of the shell or a display change before it is spent.
        self.nudged = false;
        (self.generation, job)
    }

    /// Whether a job runs now. One that waits starts when it ends, so the driver has nothing left to do once this is
    /// `false`: the exit of the service waits for that.
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The shell started (again) or the displays changed: when the shell was not ready for the request of the last
    /// look, the next look hands its apply out once more ([Driver::follow]). Nothing happens while nothing is owed.
    pub fn shell_changed(&mut self) {
        self.nudged = true;
    }

    /// The start found records of pictures an earlier run set ([records_left]).
    pub fn records_found(&mut self) {
        self.records_owed = true;
    }

    /// Whether a record of a picture to put back remains.
    pub fn owes_spaces(&self) -> bool {
        self.records_owed
    }

    /// Whether the change of the open Space is to be watched: a picture is still owed to a Space, or a copy may be on show
    /// on one that was not looked at, and it is not to show one of Sucrose's (Background Image off or no wallpaper
    /// placed).
    pub fn watches_spaces(&self) -> bool {
        self.capable && (self.records_owed || self.copies_out) && self.last.as_ref().is_some_and(|last| !last.applies())
    }

    /// Another Space was opened on a display. Returns the restore that starts now: none while no Space is watched, none
    /// while no display shows a copy (`shows_a_copy`, asked only while a Space is watched: one read of the pictures, so
    /// that a switch of the Space costs no job), and none while a job runs, after which it starts ([Driver::done]).
    pub fn space_opened(&mut self, saved: &str, shows_a_copy: impl FnOnce() -> bool) -> Option<(u64, Job)> {
        if !self.watches_spaces() || !shows_a_copy() {
            return None;
        }
        if self.running.is_some() {
            self.space_waits = true;
            return None;
        }
        let job = self.restore_only(self.last.as_ref()?, saved);
        Some(self.start(job))
    }

    /// [`Driver::space_opened`], and whether the Space is to be looked at once more, a moment later: macOS can still
    /// answer for the Space that is being left while it posts the change, and a look that saw no copy would then leave the
    /// copy on the Space that came up until that Space is opened again. `true` only after a look that was made and saw
    /// none.
    pub fn space_looked(&mut self, saved: &str, shows_a_copy: impl FnOnce() -> bool) -> (Option<(u64, Job)>, bool) {
        let mut saw_none = false;
        let job = self.space_opened(saved, || {
            let shows = shows_a_copy();
            saw_none = !shows;
            shows
        });
        (job, saw_none)
    }

    /// A job ended. The files it set are remembered as ours. A failed apply turns Background Image off only when it still
    /// is what was asked: a result that comes after a newer request (a job waiting, or the setting changed meanwhile)
    /// changes nothing (05-08 review N-1). The request that failed is remembered as it was asked, so the same request
    /// is not tried again ([Driver::follow]), and one restore starts at once: the setting is off from now on, so the
    /// saved picture goes back where a picture of ours is still on show, which is the thumbnail of an earlier apply
    /// (the failed apply itself left the pictures alone or put back what it had changed). An apply the shell was not
    /// ready for is owed when it still is what is asked: nothing is turned off. The job that waited starts now, with
    /// `saved` as stored now and the files that were set until now.
    pub fn done(&mut self, finished: &Finished, saved: &str) -> Next {
        for file in &finished.set {
            remember(&mut self.set, file);
        }
        self.copies_out |= finished.copies_left;
        if self.running != Some(finished.generation) {
            tracing::debug!(generation = finished.generation, "a result of an older job was ignored");
            return Next {
                job: None,
                turn_off: false,
                tell_previous_unknown: false,
            };
        }
        self.running = None;
        // Every later restore meets the same record, also at a start or a stop: it is said once, for the turn off.
        let tell_previous_unknown = finished.previous_unknown && self.tell_owed;
        self.tell_owed &= !tell_previous_unknown;
        self.records_owed = finished.owed_spaces;
        let waiting = self.pending.take();
        self.owed = finished.not_ready && waiting.is_none() && self.last.as_ref().is_some_and(Wanted::applies);
        let still_asked =
            finished.failed.is_some() && waiting.is_none() && self.last.as_ref().is_some_and(|last| last.background);
        // The restore of a failed apply. It touches only monitors that show a picture of ours ([Ours]), so it writes
        // nothing when the failed apply was the first one.
        let restore = self
            .last
            .as_ref()
            .filter(|_| still_asked)
            .map(|last| self.restore_only(last, saved));
        if still_asked && let Some(last) = self.last.as_mut() {
            // The setting goes off. The off value is remembered, so the look at it starts no second restore.
            self.failed_for = Some(last.clone());
            last.background = false;
        } else if let Some(reason) = &finished.failed {
            tracing::info!(%reason, "a failed apply of an older request was ignored");
        }
        let job = waiting
            .map(|mut job| {
                job.saved = saved.to_owned();
                job.ours.set.clone_from(&self.set);
                job
            })
            .or(restore)
            .map(|job| self.start(job))
            // A Space that was opened while the job ran: the job may have looked at the displays before it.
            .or_else(|| {
                if !std::mem::take(&mut self.space_waits) || !self.watches_spaces() {
                    return None;
                }
                let job = self.restore_only(self.last.as_ref()?, saved);
                Some(self.start(job))
            });
        Next {
            job,
            turn_off: still_asked,
            tell_previous_unknown,
        }
    }

    /// Whether a Windows Slideshow change must be checked with the OS before it is stored: turning it on while a wallpaper
    /// is applied. The change the worker approved passes once.
    pub fn hold_toggle(&mut self, change: &SettingChange, wallpaper_applied: bool) -> Hold {
        if !matches!(change, SettingChange::DisableSlideshowLive(true)) || !self.capable || !wallpaper_applied {
            return Hold::Pass;
        }
        if std::mem::take(&mut self.approved) {
            return Hold::Pass;
        }
        Hold::Check
    }

    /// The worker approved the Windows Slideshow change: it passes the next time it is offered.
    pub fn approve_toggle(&mut self) {
        self.approved = true;
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::*;

    /// A scratch folder of this test process that starts empty and is removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-os-wallpaper-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }

        fn library(&self) -> PathBuf {
            let dir = self.0.join("Library");
            fs::create_dir_all(&dir).expect("the library folder");
            dir
        }

        fn cache(&self) -> PathBuf {
            self.0.join("Cache")
        }

        /// The folder of the copies and their records.
        fn desktop(&self) -> PathBuf {
            self.0.join(desktop_state::FOLDER)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A theme folder in `library` whose info names `thumbnail`; the picture is written when `picture` is set.
    fn theme_folder(library: &Path, folder: &str, thumbnail: &str, picture: Option<image::ImageFormat>) {
        let dir = library.join(folder);
        fs::create_dir_all(&dir).expect("the theme folder");
        fs::write(
            dir.join("SucroseInfo.json"),
            format!(r#"{{"Thumbnail":"{thumbnail}","Type":0,"Source":"a.gif"}}"#),
        )
        .expect("the info file");
        if let Some(format) = picture {
            image::RgbImage::new(2, 2)
                .save_with_format(dir.join(thumbnail), format)
                .expect("the picture");
        }
    }

    /// The calls a fake received, shared with the save callback so the order of both can be read.
    type Log = Rc<RefCell<Vec<String>>>;

    /// A shell that records its calls and shows what it was given: a set changes the picture of the monitor it names (of
    /// every monitor without a name), so a later read reports it, as the real shell does.
    struct Fake {
        log: Log,
        monitors: Vec<OsWallpaper>,
        /// The shell cannot be read.
        unreadable: bool,
        /// The shell cannot be read any more after so many reads.
        unreadable_after: Option<usize>,
        reads: usize,
        slideshow: Option<bool>,
        disable: Result<bool, OsWallpaperError>,
        /// The set calls (counted from 0) the OS refuses.
        refused_sets: Vec<usize>,
        /// The set calls (counted from 0) whose picture lands but is not seen afterwards: the read-back fails or comes late.
        unconfirmed_sets: Vec<usize>,
        /// What the display shows after such a set, where that is not what it showed: another Space, or the picture that
        /// came late.
        shows_after_unseen: Option<PathBuf>,
        /// Space switches, one before each write over a Space until none is left (the last first): the display then shows
        /// the picture of the other Space.
        switches: Vec<(String, PathBuf)>,
        /// Whether a refused set changed the picture all the same, as when the position is refused after the picture
        /// was taken.
        refused_changes: bool,
        sets: usize,
    }

    impl Fake {
        fn new(log: &Log, monitors: &[(&str, &str)]) -> Self {
            Self {
                log: Rc::clone(log),
                monitors: monitors
                    .iter()
                    .map(|(path, file)| OsWallpaper {
                        monitor_path: (*path).to_owned(),
                        file: PathBuf::from(file),
                        layout: None,
                    })
                    .collect(),
                unreadable: false,
                unreadable_after: None,
                reads: 0,
                slideshow: Some(false),
                disable: Ok(true),
                refused_sets: Vec::new(),
                unconfirmed_sets: Vec::new(),
                shows_after_unseen: None,
                switches: Vec::new(),
                refused_changes: true,
                sets: 0,
            }
        }

        /// The picture each monitor shows now, in the shell's order.
        fn pictures(&self) -> Vec<PathBuf> {
            self.monitors.iter().map(|monitor| monitor.file.clone()).collect()
        }
    }

    impl OsWallpaperOps for Fake {
        fn monitors(&mut self) -> Result<Vec<OsWallpaper>, OsWallpaperError> {
            self.log.borrow_mut().push("monitors".to_owned());
            self.reads += 1;
            if self.unreadable || self.unreadable_after.is_some_and(|reads| self.reads > reads) {
                return Err(OsWallpaperError::new("the shell cannot be read"));
            }
            Ok(self.monitors.clone())
        }

        fn slideshow_active(&mut self) -> Option<bool> {
            self.log.borrow_mut().push("slideshow_active".to_owned());
            self.slideshow
        }

        fn disable_slideshow(&mut self) -> Result<bool, OsWallpaperError> {
            self.log.borrow_mut().push("disable_slideshow".to_owned());
            self.disable.clone()
        }

        /// The rule of macOS in short: a picture that changes with the time is not brought back by its path.
        fn can_bring_back(&self, picture: &Path) -> bool {
            picture.extension().is_none_or(|extension| extension != "heic")
        }

        fn set_wallpaper_over(
            &mut self,
            monitor: &str,
            file: &Path,
            expected: &Path,
            layout: Option<&PictureLayout>,
        ) -> Result<SpacePicture, OsWallpaperError> {
            if let Some((path, other)) = self.switches.pop() {
                for shown in &mut self.monitors {
                    if shown.monitor_path == path {
                        shown.file.clone_from(&other);
                    }
                }
            }
            if !self
                .monitors
                .iter()
                .any(|shown| shown.monitor_path == monitor && shown.file == expected)
            {
                self.log.borrow_mut().push(format!("other space {monitor}"));
                return Ok(SpacePicture::OtherSpace);
            }
            if self.unconfirmed_sets.contains(&self.sets) {
                // The picture went to a Space that no longer answers: what is read stays as it was.
                self.sets += 1;
                self.log.borrow_mut().push(format!("set {monitor}"));
                if let Some(picture) = &self.shows_after_unseen {
                    for shown in &mut self.monitors {
                        if shown.monitor_path == monitor {
                            shown.file.clone_from(picture);
                        }
                    }
                }
                return Ok(SpacePicture::Unconfirmed);
            }
            self.set_wallpaper(Some(monitor), file)?;
            for shown in &mut self.monitors {
                if shown.monitor_path == monitor {
                    shown.layout = layout.cloned();
                }
            }
            Ok(SpacePicture::Shown)
        }

        fn set_wallpaper(&mut self, monitor: Option<&str>, file: &Path) -> Result<(), OsWallpaperError> {
            let index = self.sets;
            self.sets += 1;
            self.log.borrow_mut().push(format!("set {}", monitor.unwrap_or("all")));
            let refused = self.refused_sets.contains(&index);
            if !refused || self.refused_changes {
                for shown in &mut self.monitors {
                    if monitor.is_none_or(|path| shown.monitor_path == path) {
                        shown.file = file.to_path_buf();
                    }
                }
            }
            if refused {
                return Err(OsWallpaperError::new("the OS refused the picture"));
            }
            Ok(())
        }
    }

    fn new_log() -> Log {
        Rc::new(RefCell::new(Vec::new()))
    }

    /// The calls that write: a set, a slideshow change.
    fn writes(log: &Log) -> Vec<String> {
        log.borrow()
            .iter()
            .filter(|call| call.starts_with("set ") || *call == "disable_slideshow")
            .cloned()
            .collect()
    }

    fn target(path: Option<&str>, theme: &str) -> PlanTarget {
        PlanTarget {
            device_path: path.map(str::to_owned),
            theme: theme.to_owned(),
        }
    }

    fn files(list: &[(&str, &str)]) -> BTreeMap<String, PathBuf> {
        list.iter()
            .map(|(theme, file)| ((*theme).to_owned(), PathBuf::from(file)))
            .collect()
    }

    /// The rule of a service that just started on the scratch folders: its library and cache, nothing remembered.
    fn ours(scratch: &Scratch) -> Ours {
        Ours {
            library: scratch.library(),
            cache: scratch.cache(),
            ..Ours::default()
        }
    }

    fn request(scratch: &Scratch, mode: DisplayScreenType, targets: Vec<PlanTarget>) -> BackgroundRequest {
        BackgroundRequest {
            ours: ours(scratch),
            mode,
            targets,
            disable_slideshow: false,
            saved: String::new(),
        }
    }

    /// Runs the apply on a shell that shows `monitors` and returns what it saved as the user's picture.
    fn saved_by(asked: &BackgroundRequest, monitors: &[(&str, &str)]) -> Vec<String> {
        let log = new_log();
        let mut ops = Fake::new(&log, monitors);
        let mut saves = Vec::new();
        apply_background(&mut ops, asked, &mut |path| {
            saves.push(path.to_owned());
            Ok(())
        })
        .expect("the apply");
        saves
    }

    /// A one-pixel picture file.
    fn picture_file(path: &Path) -> String {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).expect("the folder of the picture");
        }
        image::RgbImage::new(1, 1).save(path).expect("a picture");
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn per_display_each_monitor_gets_the_file_of_its_theme_and_a_monitor_that_plays_nothing_is_left_alone() {
        let os = ["m-a".to_owned(), "m-b".to_owned(), "m-c".to_owned()];
        let targets = [target(Some("m-a"), "A"), target(Some("m-c"), "B")];
        let planned = plan(&Inputs {
            mode: DisplayScreenType::PerDisplay,
            targets: &targets,
            os_monitors: &os,
            files: &files(&[("A", "a.png"), ("B", "b.png")]),
        });
        assert_eq!(
            planned,
            vec![
                (Some("m-a".to_owned()), PathBuf::from("a.png")),
                (Some("m-c".to_owned()), PathBuf::from("b.png"))
            ]
        );
        // Only the target monitor plays: only it is planned.
        let planned = plan(&Inputs {
            mode: DisplayScreenType::PerDisplay,
            targets: &targets[..1],
            os_monitors: &os,
            files: &files(&[("A", "a.png")]),
        });
        assert_eq!(planned, vec![(Some("m-a".to_owned()), PathBuf::from("a.png"))]);
        // The device path matches whatever its case.
        let planned = plan(&Inputs {
            mode: DisplayScreenType::PerDisplay,
            targets: &[target(Some("M-B"), "A")],
            os_monitors: &os,
            files: &files(&[("A", "a.png")]),
        });
        assert_eq!(planned, vec![(Some("m-b".to_owned()), PathBuf::from("a.png"))]);
        // A monitor with no device path cannot be named to the shell.
        let planned = plan(&Inputs {
            mode: DisplayScreenType::PerDisplay,
            targets: &[target(None, "A")],
            os_monitors: &os,
            files: &files(&[("A", "a.png")]),
        });
        assert!(planned.is_empty());
        // The entry without a path (the shell object is missing) names no monitor, whatever a target says.
        let planned = plan(&Inputs {
            mode: DisplayScreenType::PerDisplay,
            targets: &[target(Some(""), "A"), target(Some("m-a"), "A")],
            os_monitors: &[String::new()],
            files: &files(&[("A", "a.png")]),
        });
        assert!(planned.is_empty());
    }

    #[test]
    fn span_and_duplicate_plan_one_file_for_every_monitor() {
        let os = ["m-a".to_owned(), "m-b".to_owned()];
        for mode in [DisplayScreenType::SpanAcross, DisplayScreenType::SameDuplicate] {
            let planned = plan(&Inputs {
                mode,
                targets: &[target(Some("m-a"), "A"), target(Some("m-b"), "A")],
                os_monitors: &os,
                files: &files(&[("A", "a.png")]),
            });
            assert_eq!(planned, vec![(None, PathBuf::from("a.png"))], "{mode:?}");
            let none = plan(&Inputs {
                mode,
                targets: &[],
                os_monitors: &os,
                files: &files(&[]),
            });
            assert!(none.is_empty());
        }
    }

    #[test]
    fn monitors_are_planned_in_index_order() {
        // The targets come in device-name order, the shell lists its monitors in another one: the shell's index decides, and
        // the same inputs give the same plan.
        let os = ["m-z".to_owned(), "m-a".to_owned()];
        let targets = [target(Some("m-a"), "A"), target(Some("m-z"), "B")];
        let by_theme = files(&[("A", "a.png"), ("B", "b.png")]);
        let inputs = Inputs {
            mode: DisplayScreenType::PerDisplay,
            targets: &targets,
            os_monitors: &os,
            files: &by_theme,
        };
        let first = plan(&inputs);
        assert_eq!(
            first.iter().map(|(monitor, _)| monitor.as_deref()).collect::<Vec<_>>(),
            vec![Some("m-z"), Some("m-a")]
        );
        assert_eq!(first, plan(&inputs));
    }

    #[test]
    fn the_users_picture_is_saved_unless_it_is_empty_or_one_of_ours() {
        let ours = Ours {
            library: PathBuf::from(r"D:\Library"),
            cache: PathBuf::from(r"C:\Users\x\AppData\Roaming\Sucrose\Cache"),
            earlier_libraries: vec![PathBuf::from(r"D:\Old\Library")],
            set: vec![PathBuf::from(r"E:\Elsewhere\Theme\thumb.png")],
            ..Ours::default()
        };
        assert!(should_save_previous(Path::new(r"C:\Pictures\mine.jpg"), &ours));
        // An empty path is nobody's: it is not ours and it is not saved.
        assert!(!ours.holds(Path::new("")));
        assert!(!should_save_previous(Path::new(""), &ours));
        for (picture, why) in [
            (r"D:\Library\Theme\thumb.png", "under the library"),
            (
                r"d:/library/Theme/thumb.png",
                "under the library, whatever the case and the slashes",
            ),
            (
                r"C:\Users\x\AppData\Roaming\Sucrose\Cache\Wallpaper\Theme.png",
                "under the cache",
            ),
            (
                r"D:\Old\Library\Theme\thumb.png",
                "under a library folder this run used before",
            ),
            (r"e:\elsewhere\theme\THUMB.png", "a file an apply of this run set"),
        ] {
            assert!(ours.holds(Path::new(picture)), "{why}");
            assert!(!should_save_previous(Path::new(picture), &ours), "{why}");
        }
        // A folder that only starts with the same letters is not under the library, and a file beside one that was set
        // is not that file.
        assert!(should_save_previous(Path::new(r"D:\Library-Pictures\a.png"), &ours));
        assert!(should_save_previous(Path::new(r"E:\Elsewhere\Theme\other.png"), &ours));
        // After a restart nothing is remembered: the library and the cache alone tell.
        let fresh = Ours {
            earlier_libraries: Vec::new(),
            set: Vec::new(),
            ..ours
        };
        assert!(fresh.holds(Path::new(r"D:\Library\Theme\thumb.png")));
        assert!(!fresh.holds(Path::new(r"D:\Old\Library\Theme\thumb.png")));
        assert!(!fresh.holds(Path::new(r"E:\Elsewhere\Theme\thumb.png")));
        // An empty library or cache names nothing.
        assert!(should_save_previous(Path::new(r"C:\a.png"), &Ours::default()));
    }

    #[test]
    fn a_thumbnail_is_resolved_inside_its_theme_folder() {
        let scratch = Scratch::new("thumbnail");
        let library = scratch.library();
        theme_folder(&library, "Good", "thumb.png", Some(image::ImageFormat::Png));
        assert_eq!(
            thumbnail_file(&library, "Good").expect("the thumbnail"),
            library.join("Good").join("thumb.png")
        );
        theme_folder(&library, "Gone", "thumb.png", None);
        assert!(thumbnail_file(&library, "Gone").is_err(), "a missing file");
        theme_folder(&library, "Escapes", "../Good/thumb.png", None);
        assert!(thumbnail_file(&library, "Escapes").is_err(), "a name with ..");
        theme_folder(&library, "Absolute", "C:/x.png", None);
        assert!(thumbnail_file(&library, "Absolute").is_err(), "a drive");
        assert!(
            thumbnail_file(&library, "../Good").is_err(),
            "a folder that leaves the library"
        );
        assert!(thumbnail_file(&library, "Nobody").is_err(), "no such theme");
    }

    #[test]
    fn a_webp_thumbnail_becomes_a_png_in_the_cache_and_the_library_is_not_written() {
        let scratch = Scratch::new("webp");
        let library = scratch.library();
        theme_folder(&library, "Theme", "thumb.webp", Some(image::ImageFormat::WebP));
        let before: Vec<_> = fs::read_dir(library.join("Theme"))
            .expect("the theme")
            .flatten()
            .map(|e| e.file_name())
            .collect();
        let thumbnail = thumbnail_file(&library, "Theme").expect("the thumbnail");

        let file = wallpaper_file(&thumbnail, "Theme", &scratch.cache()).expect("the converted picture");

        assert_eq!(file, scratch.cache().join(CACHE_FOLDER).join("Theme.png"));
        assert_eq!(
            image::ImageReader::open(&file)
                .expect("open")
                .with_guessed_format()
                .expect("guess")
                .format(),
            Some(image::ImageFormat::Png)
        );
        let after: Vec<_> = fs::read_dir(library.join("Theme"))
            .expect("the theme")
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(before, after, "nothing is written into the library");
        // A PNG or a JPEG is used as it is.
        assert_eq!(
            wallpaper_file(Path::new("a/b.PNG"), "a", &scratch.cache()).expect("png"),
            PathBuf::from("a/b.PNG")
        );
        assert_eq!(
            wallpaper_file(Path::new("a/b.jpg"), "a", &scratch.cache()).expect("jpg"),
            PathBuf::from("a/b.jpg")
        );
        // The name of the cache file is one folder name, never a path.
        for folder in ["", "..", "a/b", r"a\b"] {
            assert!(
                wallpaper_file(&thumbnail, folder, &scratch.cache()).is_err(),
                "{folder:?}"
            );
        }
    }

    /// A theme folder whose info names `thumbnail`, a WebP of one colour, which may lie in a subfolder of the theme.
    fn webp_theme(library: &Path, folder: &str, thumbnail: &str, colour: [u8; 3]) -> PathBuf {
        theme_folder(library, folder, thumbnail, None);
        let file = library.join(folder).join(thumbnail);
        fs::create_dir_all(file.parent().expect("a parent")).expect("the thumbnail's folder");
        image::RgbImage::from_pixel(2, 2, image::Rgb(colour))
            .save_with_format(&file, image::ImageFormat::WebP)
            .expect("the picture");
        file
    }

    /// The colour of the first pixel of the picture `file`.
    fn colour_of(file: &Path) -> [u8; 3] {
        image::open(file)
            .expect("the picture decodes")
            .to_rgb8()
            .get_pixel(0, 0)
            .0
    }

    #[test]
    fn two_themes_whose_thumbnails_lie_in_a_subfolder_of_the_same_name_each_get_their_own_converted_picture() {
        const RED: [u8; 3] = [255, 0, 0];
        const BLUE: [u8; 3] = [0, 0, 255];
        let scratch = Scratch::new("subfolder");
        let library = scratch.library();
        webp_theme(&library, "A", "sub/thumb.webp", RED);
        webp_theme(&library, "B", "sub/thumb.webp", BLUE);
        let converted = |theme: &str| scratch.cache().join(CACHE_FOLDER).join(format!("{theme}.png"));

        // One Per display job plays A on the first monitor and B on the second: A is converted first, B right after it.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", ""), ("m-b", "")]);
        let asked = request(
            &scratch,
            DisplayScreenType::PerDisplay,
            vec![target(Some("m-a"), "A"), target(Some("m-b"), "B")],
        );
        let applied = apply_background(&mut ops, &asked, &mut |_| panic!("no picture to save"));

        assert_eq!(applied, Ok(Applied::Set(vec![converted("A"), converted("B")])));
        assert_eq!(ops.pictures(), [converted("A"), converted("B")]);
        assert_eq!(colour_of(&converted("A")), RED, "A.png is the picture of A");
        assert_eq!(colour_of(&converted("B")), BLUE, "B.png is the picture of B");
        assert!(
            !scratch.cache().join(CACHE_FOLDER).join("sub.png").exists(),
            "no file is named after the subfolder"
        );
        // The library is not written.
        for theme in ["A", "B"] {
            let names: Vec<_> = fs::read_dir(library.join(theme).join("sub"))
                .expect("the subfolder")
                .flatten()
                .map(|entry| entry.file_name())
                .collect();
            assert_eq!(names, ["thumb.webp"], "{theme}");
        }
    }

    #[test]
    fn a_converted_picture_is_used_again_only_for_the_thumbnail_it_was_made_from() {
        const RED: [u8; 3] = [255, 0, 0];
        const BLUE: [u8; 3] = [0, 0, 255];
        let scratch = Scratch::new("cache-key");
        let library = scratch.library();
        let cache = scratch.cache();
        let thumbnail = webp_theme(&library, "A", "thumb.webp", RED);
        let age = |file: &Path, seconds: u64| {
            let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
            fs::File::options()
                .write(true)
                .open(file)
                .and_then(|file| file.set_modified(time))
                .expect("the modification time is set");
        };
        let modified = |file: &Path| fs::metadata(file).and_then(|meta| meta.modified()).expect("a time");

        let converted = wallpaper_file(&thumbnail, "A", &cache).expect("the first conversion");
        assert_eq!(colour_of(&converted), RED);
        assert!(
            cache.join(CACHE_FOLDER).join("A.key").is_file(),
            "the key is next to the PNG"
        );
        // The same thumbnail again: the converted file is used as it is. Its time is set back so a second conversion
        // would show.
        age(&converted, 1_000_000_000);
        let kept = modified(&converted);
        assert_eq!(wallpaper_file(&thumbnail, "A", &cache), Ok(converted.clone()));
        assert_eq!(modified(&converted), kept, "not converted again");

        // The thumbnail is replaced by another picture whose modification time is older than the cached PNG (a copied
        // file keeps the time of its source): it is converted again.
        image::RgbImage::from_pixel(2, 2, image::Rgb(BLUE))
            .save_with_format(&thumbnail, image::ImageFormat::WebP)
            .expect("the other picture");
        age(&thumbnail, 900_000_000);
        assert!(modified(&thumbnail) < modified(&converted), "older than the cached PNG");
        assert_eq!(wallpaper_file(&thumbnail, "A", &cache), Ok(converted.clone()));
        assert_eq!(colour_of(&converted), BLUE, "the picture of the thumbnail as it is now");

        // The theme names another file as its thumbnail, with the length and the time of the old one: the key differs
        // by the name, so it is converted again.
        let other = library.join("A").join("other.webp");
        fs::copy(&thumbnail, &other).expect("the copy");
        age(&other, 900_000_000);
        age(&converted, 1_000_000_000);
        let kept = modified(&converted);
        assert_eq!(wallpaper_file(&other, "A", &cache), Ok(converted.clone()));
        assert_ne!(modified(&converted), kept, "converted again");
        assert_eq!(colour_of(&converted), BLUE);

        // A PNG whose key is gone (a cache of an earlier version, or a conversion that was cut short) is not trusted.
        fs::remove_file(cache.join(CACHE_FOLDER).join("A.key")).expect("the key is removed");
        fs::write(&converted, b"not the picture").expect("the cache file is overwritten");
        assert_eq!(wallpaper_file(&other, "A", &cache), Ok(converted.clone()));
        assert_eq!(colour_of(&converted), BLUE);
        // No .part file is left behind.
        let left: Vec<_> = fs::read_dir(cache.join(CACHE_FOLDER))
            .expect("the cache folder")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".part"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn a_missing_thumbnail_changes_nothing() {
        let scratch = Scratch::new("missing");
        theme_folder(&scratch.library(), "Theme", "thumb.png", None);
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\mine.jpg")]);
        let saved = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&saved);

        let result = apply_background(
            &mut ops,
            &request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "Theme")],
            ),
            &mut |path| {
                seen.borrow_mut().push(path.to_owned());
                Ok(())
            },
        );

        assert!(result.is_err());
        assert!(log.borrow().is_empty(), "no OS call at all: {:?}", log.borrow());
        assert!(saved.borrow().is_empty(), "the previous picture is not saved");
    }

    #[test]
    fn a_broken_webp_changes_nothing() {
        let scratch = Scratch::new("broken-webp");
        theme_folder(&scratch.library(), "Theme", "thumb.webp", None);
        fs::write(scratch.library().join("Theme").join("thumb.webp"), b"RIFF not a webp").expect("the broken file");
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\mine.jpg")]);
        let mut saves = 0;

        let result = apply_background(
            &mut ops,
            &request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "Theme")],
            ),
            &mut |_| {
                saves += 1;
                Ok(())
            },
        );

        assert!(result.is_err());
        assert!(log.borrow().is_empty(), "no OS call at all: {:?}", log.borrow());
        assert_eq!(saves, 0);
        assert!(
            !scratch.cache().join(CACHE_FOLDER).join("Theme.png").exists(),
            "no half-written PNG is left"
        );
    }

    #[test]
    fn the_previous_picture_is_saved_before_the_slideshow_is_turned_off_and_before_the_first_picture_is_set() {
        let scratch = Scratch::new("order");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", Some(image::ImageFormat::Png));
        let log = new_log();
        let mut ops = Fake::new(
            &log,
            &[("m-b", r"C:\Pictures\mine.jpg"), ("m-a", r"C:\Pictures\mine.jpg")],
        );
        let mut asked = request(
            &scratch,
            DisplayScreenType::PerDisplay,
            vec![target(Some("m-a"), "A"), target(Some("m-b"), "B")],
        );
        asked.disable_slideshow = true;
        let order = Rc::clone(&log);

        let set = apply_background(&mut ops, &asked, &mut |path| {
            assert_eq!(path, r"C:\Pictures\mine.jpg");
            order.borrow_mut().push("save".to_owned());
            Ok(())
        })
        .expect("the apply");

        let thumbnails = [
            scratch.library().join("B").join("thumb.png"),
            scratch.library().join("A").join("thumb.png"),
        ];
        assert_eq!(
            set,
            Applied::Set(thumbnails.to_vec()),
            "the files that were set, in the shell's index order"
        );
        assert_eq!(ops.pictures(), thumbnails);
        let calls = log.borrow().clone();
        assert_eq!(
            calls,
            vec!["monitors", "save", "disable_slideshow", "set m-b", "set m-a"],
            "the shell's index order, the save first"
        );
    }

    #[test]
    fn a_picture_that_is_ours_or_already_saved_is_not_saved_again() {
        let scratch = Scratch::new("saved-rule");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let ours = scratch.library().join("A").join("thumb.png");
        let log = new_log();
        let mut saves = Vec::new();
        for (current, stored) in [
            (ours.to_string_lossy().into_owned(), String::new()),
            (r"C:\Pictures\mine.jpg".to_owned(), r"C:\Pictures\mine.jpg".to_owned()),
        ] {
            let mut ops = Fake::new(&log, &[("m-a", &current)]);
            let mut asked = request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "A")],
            );
            asked.saved = stored;
            apply_background(&mut ops, &asked, &mut |path| {
                saves.push(path.to_owned());
                Ok(())
            })
            .expect("the apply");
        }
        assert!(saves.is_empty(), "{saves:?}");
    }

    #[test]
    fn a_thumbnail_of_an_earlier_library_is_not_saved_as_the_users_picture() {
        // The library moved from "Old" to the scratch library while the service ran: the shell still reports the
        // thumbnail under the old folder, and the user's real picture is the stored one.
        let scratch = Scratch::new("moved-library");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let old_library = scratch.0.join("Old");
        let old_thumbnail = old_library.join("A").join("thumb.png");
        let shown = old_thumbnail.to_string_lossy().into_owned();
        let asked = |ours: Ours| BackgroundRequest {
            ours,
            saved: r"C:\Pictures\mine.jpg".to_owned(),
            ..request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "A")],
            )
        };
        // The file is one an apply of this run set.
        let by_file = Ours {
            set: vec![old_thumbnail],
            ..ours(&scratch)
        };
        assert!(saved_by(&asked(by_file), &[("m-a", &shown)]).is_empty());
        // The folder is a library this run used before.
        let by_folder = Ours {
            earlier_libraries: vec![old_library],
            ..ours(&scratch)
        };
        assert!(saved_by(&asked(by_folder), &[("m-a", &shown)]).is_empty());
        // Without that memory (the service started again in between) the library and the cache alone tell.
        assert_eq!(saved_by(&asked(ours(&scratch)), &[("m-a", &shown)]), [shown.as_str()]);
    }

    #[test]
    fn the_saved_picture_is_the_one_of_a_monitor_this_apply_changes() {
        let scratch = Scratch::new("saved-candidate");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let (first, second) = (r"C:\Pictures\first.jpg", r"C:\Pictures\second.jpg");
        let second_plays = request(&scratch, DisplayScreenType::PerDisplay, vec![target(Some("m-b"), "A")]);
        // Per display, only the second monitor plays: its picture is the one that is replaced, so it is the one kept.
        assert_eq!(saved_by(&second_plays, &[("m-a", first), ("m-b", second)]), [second]);
        // The monitor that is changed shows no picture: nothing is saved, not the picture of a monitor that is left alone.
        assert!(saved_by(&second_plays, &[("m-a", first), ("m-b", "")]).is_empty());
        // Every monitor is changed: the first one that shows a picture, in the shell's order.
        let all = request(&scratch, DisplayScreenType::SpanAcross, vec![target(Some("m-a"), "A")]);
        assert_eq!(saved_by(&all, &[("m-a", ""), ("m-b", second)]), [second]);
    }

    #[test]
    fn nothing_is_saved_while_a_picture_of_ours_is_on_show() {
        let scratch = Scratch::new("ours-on-show");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let (first, second) = (r"C:\Pictures\first.jpg", r"C:\Pictures\second.jpg");
        // The first monitor got its thumbnail earlier and the first picture was saved then. A Use on the second monitor
        // does not replace that path with the second monitor's picture (the legacy key holds one path).
        let second_plays = BackgroundRequest {
            saved: first.to_owned(),
            ..request(&scratch, DisplayScreenType::PerDisplay, vec![target(Some("m-b"), "A")])
        };
        assert!(saved_by(&second_plays, &[("m-a", &thumbnail.to_string_lossy()), ("m-b", second)]).is_empty());
        // The same with nothing stored: a thumbnail on show means the user's picture is not known any more.
        let nothing_stored = BackgroundRequest {
            saved: String::new(),
            ..second_plays
        };
        assert!(
            saved_by(
                &nothing_stored,
                &[("m-a", &thumbnail.to_string_lossy()), ("m-b", second)]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_failing_save_stops_before_any_write() {
        let scratch = Scratch::new("save-fails");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\mine.jpg")]);
        let mut asked = request(
            &scratch,
            DisplayScreenType::SameDuplicate,
            vec![target(Some("m-a"), "A")],
        );
        asked.disable_slideshow = true;

        let result = apply_background(&mut ops, &asked, &mut |_| Err(OsWallpaperError::new("not saved")));

        assert!(result.is_err());
        assert!(writes(&log).is_empty(), "{:?}", log.borrow());
    }

    #[test]
    fn a_set_that_fails_puts_back_the_pictures_the_apply_had_changed() {
        let scratch = Scratch::new("rollback");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", Some(image::ImageFormat::Png));
        let before = [
            ("m-b", r"C:\Pictures\second.jpg"),
            ("m-a", r"C:\Pictures\first.jpg"),
            ("m-c", r"C:\Pictures\third.jpg"),
        ];
        let pictures = before.map(|(_, file)| PathBuf::from(file));
        let two = request(
            &scratch,
            DisplayScreenType::PerDisplay,
            vec![target(Some("m-a"), "A"), target(Some("m-b"), "B")],
        );
        // The second set is refused after it changed the picture (the position after the picture): both monitors get
        // their pictures back, in the shell's order, and the monitor that was not planned is never written.
        let log = new_log();
        let mut ops = Fake::new(&log, &before);
        ops.refused_sets = vec![1];
        assert!(apply_background(&mut ops, &two, &mut |_| Ok(())).is_err());
        assert_eq!(
            *log.borrow(),
            vec!["monitors", "set m-b", "set m-a", "monitors", "set m-b", "set m-a"]
        );
        assert_eq!(ops.pictures(), pictures);
        // A put-back the OS refuses too is tried for every monitor, and the answer stays the failure of the apply.
        let log = new_log();
        let mut ops = Fake::new(&log, &before);
        ops.refused_sets = vec![1, 2, 3];
        assert!(apply_background(&mut ops, &two, &mut |_| Ok(())).is_err());
        assert_eq!(writes(&log), vec!["set m-b", "set m-a", "set m-b", "set m-a"]);
        // The first set is refused outright: nothing changed, so nothing is written again.
        let log = new_log();
        let mut ops = Fake::new(&log, &before);
        ops.refused_sets = vec![0];
        ops.refused_changes = false;
        assert!(apply_background(&mut ops, &two, &mut |_| Ok(())).is_err());
        assert_eq!(*log.borrow(), vec!["monitors", "set m-b", "monitors"]);
        assert_eq!(ops.pictures(), pictures);
        // The entry for every monitor: each monitor gets its own picture back, and one that showed none keeps what it got.
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let all = request(
            &scratch,
            DisplayScreenType::SameDuplicate,
            vec![target(Some("m-a"), "A")],
        );
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\first.jpg"), ("m-b", "")]);
        ops.refused_sets = vec![0];
        assert!(apply_background(&mut ops, &all, &mut |_| Ok(())).is_err());
        assert_eq!(*log.borrow(), vec!["monitors", "set all", "monitors", "set m-a"]);
        assert_eq!(ops.pictures(), [PathBuf::from(r"C:\Pictures\first.jpg"), thumbnail]);
        // A shell that cannot be read after the failure: nothing more is written.
        let log = new_log();
        let mut ops = Fake::new(&log, &before);
        ops.refused_sets = vec![0];
        ops.unreadable_after = Some(1);
        assert!(apply_background(&mut ops, &two, &mut |_| Ok(())).is_err());
        assert_eq!(*log.borrow(), vec!["monitors", "set m-b", "monitors"]);
    }

    #[test]
    fn an_apply_that_fails_after_its_first_set_turns_the_setting_off_with_the_pictures_put_back() {
        let scratch = Scratch::new("rollback-driver");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", Some(image::ImageFormat::Png));
        let before = [("m-a", r"C:\Pictures\first.jpg"), ("m-b", r"C:\Pictures\second.jpg")];
        let log = new_log();
        let mut ops = Fake::new(&log, &before);
        ops.refused_sets = vec![1];
        let mut driver = Driver::new(true);
        let wanted = Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(true, false, vec![target(Some("m-a"), "A"), target(Some("m-b"), "B")])
        };
        let mut stored = String::new();

        let (generation, job) = driver.follow(wanted.clone(), "").expect("an apply");
        let ran = run_job(&mut ops, &job, &mut |path| {
            stored = path.to_owned();
            Ok(())
        });
        let next = driver.done(&reported(generation, &ran), &stored);

        assert!(ran.failed.is_some() && ran.set.is_empty());
        assert!(next.turn_off);
        assert_eq!(ops.pictures(), before.map(|(_, file)| PathBuf::from(file)));
        assert_eq!(
            stored, r"C:\Pictures\first.jpg",
            "the picture was saved before the first set"
        );
        // The restore that follows the failure finds the pictures put back already: it writes nothing more.
        let (restore, job) = next.job.expect("the restore after the failure");
        assert!(job.restore && job.apply.is_none());
        let written = writes(&log).len();
        assert_eq!(
            run_job(&mut ops, &job, &mut |_| panic!("nothing is saved by a restore")),
            Ran::default()
        );
        assert_eq!(writes(&log).len(), written);
        assert!(driver.done(&finished(restore, Vec::new()), &stored).job.is_none());
        // The stored value follows as off: no second restore starts.
        let off = Wanted {
            background: false,
            ..wanted
        };
        assert!(driver.follow(off, &stored).is_none());
    }

    #[test]
    fn a_shell_that_cannot_be_read_changes_nothing() {
        let scratch = Scratch::new("unreadable");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        // Every monitor in Duplicate and Span, one monitor in Per display: the picture that would be replaced is not
        // known, so nothing is saved and nothing is written. The shell is not ready: that is no failure.
        for mode in [
            DisplayScreenType::SameDuplicate,
            DisplayScreenType::SpanAcross,
            DisplayScreenType::PerDisplay,
        ] {
            let log = new_log();
            let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\mine.jpg")]);
            ops.unreadable = true;
            let mut asked = request(&scratch, mode, vec![target(Some("m-a"), "A")]);
            asked.disable_slideshow = true;
            let mut saves = 0;

            let result = apply_background(&mut ops, &asked, &mut |_| {
                saves += 1;
                Ok(())
            });

            assert_eq!(
                result,
                Ok(Applied::NotReady {
                    targets: 1,
                    monitors: None
                }),
                "{mode:?}"
            );
            assert_eq!(*log.borrow(), vec!["monitors"], "{mode:?}");
            assert_eq!(saves, 0, "{mode:?}");
        }
    }

    #[test]
    fn an_apply_that_matches_no_monitor_of_the_shell_writes_nothing_and_is_no_failure() {
        let scratch = Scratch::new("no-monitor");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let shown = [("m-a", r"C:\Pictures\mine.jpg"), ("m-b", r"C:\Pictures\mine.jpg")];
        // Per display with a display that has no device path, and with one the shell does not list: nothing is saved,
        // the slideshow is left alone and nothing is set, and the answer is neither a failure nor "set".
        for targets in [vec![target(None, "A")], vec![target(Some("m-x"), "A")]] {
            let log = new_log();
            let mut ops = Fake::new(&log, &shown);
            let mut asked = request(&scratch, DisplayScreenType::PerDisplay, targets);
            asked.disable_slideshow = true;

            let applied = apply_background(&mut ops, &asked, &mut |_| panic!("nothing is saved"));

            assert_eq!(
                applied,
                Ok(Applied::NotReady {
                    targets: 1,
                    monitors: Some(2)
                })
            );
            assert_eq!(*log.borrow(), vec!["monitors"]);
        }
        // Through the driver: no failure, so Background Image is not turned off, the same look does not run again, and
        // a change of the monitors that play (the display got its path) is a new apply.
        let log = new_log();
        let mut ops = Fake::new(&log, &shown);
        let mut driver = Driver::new(true);
        let wanted = |path: Option<&str>| Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(true, false, vec![target(path, "A")])
        };
        let (generation, job) = driver.follow(wanted(None), "").expect("an apply");
        let ran = run_job(&mut ops, &job, &mut |_| panic!("nothing is saved"));
        assert_eq!(
            ran,
            Ran {
                not_ready: true,
                ..Ran::default()
            }
        );
        let next = driver.done(&reported(generation, &ran), "");
        assert!(!next.turn_off && next.job.is_none());
        assert!(driver.follow(wanted(None), "").is_none());
        let (_, job) = driver.follow(wanted(Some("m-a")), "").expect("a new apply");
        assert_eq!(run_job(&mut ops, &job, &mut |_| Ok(())).failed, None);
        assert_eq!(*log.borrow(), vec!["monitors", "monitors", "set m-a"]);
    }

    #[test]
    fn an_apply_the_shell_was_not_ready_for_is_owed_until_the_shell_starts_or_the_displays_change() {
        let scratch = Scratch::new("owed");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", Some(image::ImageFormat::Png));
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\mine.jpg")]);
        // The service started before the shell: its monitors cannot be read yet.
        ops.unreadable = true;
        let mut driver = Driver::new(true);
        // Windows Slideshow is on too, so a new request also runs the slideshow rule.
        let wanted = |theme: &str| Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(true, true, vec![target(Some("m-a"), theme)])
        };
        let run = |driver: &mut Driver, ops: &mut Fake, (generation, job): (u64, Job)| {
            let ran = run_job(ops, &job, &mut |_| Ok(()));
            let next = driver.done(&reported(generation, &ran), "");
            (ran, next)
        };

        let first = driver.follow(wanted("A"), "").expect("an apply");
        assert!(first.1.apply.is_some() && first.1.live);
        let (ran, next) = run(&mut driver, &mut ops, first);
        // Not ready: nothing failed, Background Image is not turned off, nothing was saved or written.
        assert!(ran.not_ready && ran.failed.is_none() && ran.set.is_empty());
        assert!(!next.turn_off && next.job.is_none());
        assert!(writes(&log).is_empty(), "{:?}", log.borrow());
        // The same look hands out nothing, however often it comes: no timer and no polling.
        assert!(driver.follow(wanted("A"), "").is_none());
        assert!(driver.follow(wanted("A"), "").is_none());

        // The shell starts: the apply is handed out once more, without the slideshow rule, and once only.
        driver.shell_changed();
        let again = driver.follow(wanted("A"), "stored").expect("the owed apply");
        assert!(again.1.apply.is_some() && !again.1.restore && !again.1.live);
        assert_eq!(again.1.saved, "stored", "with the path as stored now");
        assert!(driver.follow(wanted("A"), "").is_none(), "one job for one event");
        // The shell is still not ready: the request is owed again and nothing runs until the next event.
        let (ran, next) = run(&mut driver, &mut ops, again);
        assert!(ran.not_ready && !next.turn_off && next.job.is_none());
        assert!(driver.follow(wanted("A"), "").is_none());

        // Two events before one look are one job. This time the shell answers: the picture is set.
        driver.shell_changed();
        driver.shell_changed();
        let again = driver.follow(wanted("A"), "").expect("the owed apply");
        assert!(driver.follow(wanted("A"), "").is_none());
        ops.unreadable = false;
        let (ran, next) = run(&mut driver, &mut ops, again);
        assert!(!ran.not_ready && ran.failed.is_none());
        assert_eq!(ran.set, [scratch.library().join("A").join("thumb.png")]);
        assert!(!next.turn_off && next.job.is_none());
        assert_eq!(writes(&log), vec!["set m-a"]);
        // Nothing is owed any more: an event hands out nothing, and it is spent.
        driver.shell_changed();
        assert!(driver.follow(wanted("A"), "").is_none(), "nothing is owed");
        ops.unreadable = true;
        let other = driver.follow(wanted("B"), "").expect("another theme is a new request");
        assert!(other.1.live, "a new request runs the slideshow rule");
        let (ran, _) = run(&mut driver, &mut ops, other);
        assert!(ran.not_ready);
        assert!(
            driver.follow(wanted("B"), "").is_none(),
            "an event from before the job is not used for it"
        );

        // An event that arrives while a job runs is kept: when that job ends not ready, the apply runs once more.
        driver.shell_changed();
        let running = driver.follow(wanted("B"), "").expect("the owed apply");
        driver.shell_changed();
        assert!(driver.follow(wanted("B"), "").is_none(), "the job runs");
        let (ran, next) = run(&mut driver, &mut ops, running);
        assert!(ran.not_ready && next.job.is_none());
        let once_more = driver
            .follow(wanted("B"), "")
            .expect("the event came while the job ran");
        let (ran, _) = run(&mut driver, &mut ops, once_more);
        assert!(ran.not_ready);
        assert!(driver.follow(wanted("B"), "").is_none());

        // A write that fails after the shell was read stays the failure of the plan: Background Image goes off.
        ops.unreadable = false;
        ops.refused_sets = vec![ops.sets];
        let newer = driver
            .follow(wanted("A"), "")
            .expect("a newer request replaces the owed one");
        let (ran, next) = run(&mut driver, &mut ops, newer);
        assert!(ran.failed.is_some() && !ran.not_ready);
        assert!(next.turn_off);

        // A not-ready result that comes after a newer request is not owed: the newer job starts, and once it has
        // ended an event hands out nothing.
        let mut driver = Driver::new(true);
        let (first, _) = driver.follow(wanted("A"), "").expect("an apply");
        assert!(driver.follow(wanted("B"), "").is_none(), "waits");
        let late = Finished {
            not_ready: true,
            ..finished(first, Vec::new())
        };
        let (second, job) = driver.done(&late, "").job.expect("the waiting job");
        assert_eq!(job.apply.expect("an apply").targets, wanted("B").targets);
        assert!(driver.done(&finished(second, Vec::new()), "").job.is_none());
        driver.shell_changed();
        assert!(driver.follow(wanted("B"), "").is_none());
    }

    #[test]
    fn the_one_picture_of_a_missing_shell_object_is_saved_before_every_monitor_is_set() {
        let scratch = Scratch::new("old-call");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        // The shell object cannot be created: the read answers with the one picture of the old call, under no path.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("", r"C:\Pictures\mine.jpg")]);
        let order = Rc::clone(&log);

        let set = apply_background(
            &mut ops,
            &request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "A")],
            ),
            &mut |path| {
                assert_eq!(path, r"C:\Pictures\mine.jpg");
                order.borrow_mut().push("save".to_owned());
                Ok(())
            },
        )
        .expect("the apply");

        assert_eq!(set, Applied::Set(vec![scratch.library().join("A").join("thumb.png")]));
        assert_eq!(*log.borrow(), vec!["monitors", "save", "set all"]);
    }

    #[test]
    fn a_missing_saved_picture_is_not_restored() {
        let scratch = Scratch::new("restore");
        let rule = ours(&scratch);
        // A thumbnail of the library is on show.
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &thumbnail.to_string_lossy())]);
        // Nothing saved, a path that does not exist, a file that is not an image: no platform call.
        assert_eq!(restore_background(&mut ops, "", &rule), Ok(false));
        assert_eq!(restore_background(&mut ops, "   ", &rule), Ok(false));
        assert_eq!(
            restore_background(&mut ops, &scratch.0.join("gone.png").to_string_lossy(), &rule),
            Ok(false)
        );
        let text = scratch.0.join("notes.txt");
        fs::write(&text, "x").expect("a text file");
        assert_eq!(restore_background(&mut ops, &text.to_string_lossy(), &rule), Ok(false));
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        // A file without a type is not handed to the OS either.
        let untyped = scratch.0.join("mine");
        fs::write(&untyped, "x").expect("a file without a type");
        assert_eq!(
            restore_background(&mut ops, &untyped.to_string_lossy(), &rule),
            Ok(false)
        );
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        // An existing image goes to the monitor that shows the picture of ours.
        let picture = scratch.0.join("mine.png");
        let saved = picture_file(&picture);
        assert_eq!(restore_background(&mut ops, &saved, &rule), Ok(true));
        assert_eq!(*log.borrow(), vec!["monitors", "set m-a"]);
        assert_eq!(ops.pictures(), [picture]);
        // So does every other type Windows takes as a desktop picture, whatever the case of its ending (only the name
        // and the existence of the file are looked at).
        for ending in [
            "jpg", "jpeg", "jpe", "jfif", "JFIF", "bmp", "dib", "gif", "webp", "tif", "tiff", "wdp", "jxr", "heic",
            "heif", "avif",
        ] {
            let picture = scratch.0.join(format!("mine.{ending}"));
            fs::write(&picture, "x").expect("a picture file");
            let log = new_log();
            let mut ops = Fake::new(&log, &[("m-a", &thumbnail.to_string_lossy())]);
            assert_eq!(
                restore_background(&mut ops, &picture.to_string_lossy(), &rule),
                Ok(true),
                "{ending}"
            );
            assert_eq!(*log.borrow(), vec!["monitors", "set m-a"], "{ending}");
        }
    }

    #[test]
    fn a_restore_touches_only_the_monitors_that_show_a_picture_of_ours() {
        let scratch = Scratch::new("restore-ours");
        let rule = ours(&scratch);
        let mine = scratch.0.join("mine.png");
        let saved = picture_file(&mine);
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let thumbnail = thumbnail.to_string_lossy();
        let converted = scratch.cache().join(CACHE_FOLDER).join("B.png");
        let converted = converted.to_string_lossy();
        let other = r"C:\Pictures\other.jpg";
        // The first monitor shows a picture of the user's own, the others a thumbnail and a converted one: only those
        // two are set.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", other), ("m-b", &thumbnail), ("m-c", &converted)]);
        assert_eq!(restore_background(&mut ops, &saved, &rule), Ok(true));
        assert_eq!(*log.borrow(), vec!["monitors", "set m-b", "set m-c"]);
        assert_eq!(ops.pictures(), [PathBuf::from(other), mine.clone(), mine]);
        // The entry without a path (the shell object is missing) stands for every monitor.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("", &thumbnail)]);
        assert_eq!(restore_background(&mut ops, &saved, &rule), Ok(true));
        assert_eq!(*log.borrow(), vec!["monitors", "set all"]);
        // Every monitor is tried, and the first refusal is the answer.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &thumbnail), ("m-b", &thumbnail)]);
        ops.refused_sets = vec![0];
        assert!(restore_background(&mut ops, &saved, &rule).is_err());
        assert_eq!(*log.borrow(), vec!["monitors", "set m-a", "set m-b"]);
        // A shell that cannot be read: nothing is written.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &thumbnail)]);
        ops.unreadable = true;
        assert!(restore_background(&mut ops, &saved, &rule).is_err());
        assert_eq!(*log.borrow(), vec!["monitors"]);
    }

    #[test]
    fn a_restore_with_no_picture_of_ours_on_show_writes_nothing() {
        let scratch = Scratch::new("restore-not-ours");
        let rule = ours(&scratch);
        let saved = picture_file(&scratch.0.join("mine.png"));
        // Pictures of the user's own, the stored one among them, and a monitor with none: nothing is set, although the
        // stored path names an existing picture that is not on show everywhere.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\now.jpg"), ("m-b", &saved), ("m-c", "")]);
        assert_eq!(restore_background(&mut ops, &saved, &rule), Ok(false));
        assert_eq!(*log.borrow(), vec!["monitors"]);
        // A stored path that is itself one of ours and is on show already is not set again (the legacy rule).
        let inside = picture_file(&scratch.library().join("A").join("thumb.png"));
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &inside)]);
        assert_eq!(restore_background(&mut ops, &inside, &rule), Ok(false));
        assert_eq!(*log.borrow(), vec!["monitors"]);
    }

    #[test]
    fn slideshow_toggle_with_a_failing_disable_is_refused() {
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", "x")]);
        ops.slideshow = Some(true);
        ops.disable = Err(OsWallpaperError::new("the OS refused"));

        let result = slideshow_toggle(&mut ops, true, true);

        assert!(result.is_err());
        assert_eq!(
            *log.borrow(),
            vec!["slideshow_active", "disable_slideshow"],
            "nothing else is called"
        );
    }

    #[test]
    fn slideshow_toggle_without_an_active_slideshow_writes_nothing() {
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", "x")]);
        ops.slideshow = Some(false);
        assert_eq!(slideshow_toggle(&mut ops, true, true), Ok(()));
        assert!(writes(&log).is_empty(), "{:?}", log.borrow());
        // Off, or no wallpaper applied: the OS is not even asked.
        let quiet = new_log();
        let mut ops = Fake::new(&quiet, &[]);
        ops.slideshow = Some(true);
        assert_eq!(slideshow_toggle(&mut ops, false, true), Ok(()));
        assert_eq!(slideshow_toggle(&mut ops, true, false), Ok(()));
        assert!(quiet.borrow().is_empty());
        // An active slideshow that is turned off passes.
        assert_eq!(slideshow_toggle(&mut ops, true, true), Ok(()));
        assert_eq!(*quiet.borrow(), vec!["slideshow_active", "disable_slideshow"]);
    }

    #[test]
    fn the_slideshow_rule_writes_only_while_a_slideshow_is_active() {
        let log = new_log();
        let mut ops = Fake::new(&log, &[]);
        ops.slideshow = Some(false);
        assert_eq!(slideshow_rule(&mut ops), Ok((false, false)));
        ops.slideshow = None;
        assert_eq!(slideshow_rule(&mut ops), Ok((false, false)));
        assert!(writes(&log).is_empty());
        ops.slideshow = Some(true);
        assert_eq!(slideshow_rule(&mut ops), Ok((true, true)));
        assert_eq!(writes(&log), vec!["disable_slideshow"]);
    }

    #[test]
    fn a_failed_apply_turns_background_image_off_and_reports_it() {
        let scratch = Scratch::new("failed-apply");
        let settings = scratch.0.join("Setting");
        let (mut host, _) = SettingsHost::open(&settings, None);
        host.apply(SettingChange::WallpaperBackgroundImage(true))
            .expect("Background Image on");
        assert!(host.view().wallpaper_background_image);
        // A theme whose thumbnail file is missing.
        theme_folder(&scratch.library(), "Theme", "thumb.png", None);
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\mine.jpg")]);
        let job = Job {
            restore: false,
            apply: Some(request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "Theme")],
            )),
            live: false,
            saved: String::new(),
            ours: ours(&scratch),
        };

        let ran = run_job(&mut ops, &job, &mut |_| Ok(()));
        let events = background_failed(&mut host);

        assert!(ran.failed.is_some() && ran.set.is_empty());
        assert!(log.borrow().is_empty(), "no OS call is recorded: {:?}", log.borrow());
        assert!(!host.view().wallpaper_background_image, "the stored value is false");
        assert!(!host.settings().engine.background_image);
        assert_eq!(
            events,
            vec![
                PortalEvent::Changed(SettingChange::WallpaperBackgroundImage(false)),
                PortalEvent::BackgroundImageFailed
            ]
        );
    }

    #[test]
    fn a_job_restores_first_then_applies_then_checks_the_slideshow() {
        let scratch = Scratch::new("job-order");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let saved = picture_file(&scratch.0.join("mine.png"));
        // A converted thumbnail of an earlier apply is on show.
        let earlier = scratch.cache().join(CACHE_FOLDER).join("Earlier.png");
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &earlier.to_string_lossy())]);
        ops.slideshow = Some(true);
        let job = Job {
            restore: true,
            apply: Some(request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "A")],
            )),
            live: true,
            saved,
            ours: ours(&scratch),
        };
        let mut saves = 0;

        let ran = run_job(&mut ops, &job, &mut |_| {
            saves += 1;
            Ok(())
        });

        assert_eq!(ran.failed, None);
        assert_eq!(ran.set, [scratch.library().join("A").join("thumb.png")]);
        assert_eq!(
            saves, 0,
            "the apply finds the stored picture on show, put back by the restore"
        );
        assert_eq!(
            *log.borrow(),
            vec![
                "monitors",
                "set m-a",
                "monitors",
                "set all",
                "slideshow_active",
                "disable_slideshow"
            ]
        );
    }

    /// What a service on its default settings asks of the OS picture while `targets` play: Background Image, its checkbox
    /// and Windows Slideshow as `Settings::default()` has them.
    fn quiet(targets: Vec<PlanTarget>) -> Wanted {
        let engine = sucrose_config::model::Settings::default().engine;
        Wanted {
            background: engine.background_image,
            disable_slideshow: engine.disable_slideshow,
            live: engine.disable_slideshow_live,
            mode: DisplayScreenType::PerDisplay,
            targets,
            library: PathBuf::from("lib"),
            cache: PathBuf::from("cache"),
        }
    }

    /// The result of a job that ran without a failure and set `set`.
    fn finished(generation: u64, set: Vec<PathBuf>) -> Finished {
        Finished {
            generation,
            failed: None,
            not_ready: false,
            set,
            previous_unknown: false,
            owed_spaces: false,
            copies_left: false,
            restored: false,
        }
    }

    /// What the worker reports of the job `generation` that ran as `ran`.
    fn reported(generation: u64, ran: &Ran) -> Finished {
        Finished {
            generation,
            failed: ran.failed.as_ref().map(ToString::to_string),
            not_ready: ran.not_ready,
            set: ran.set.clone(),
            previous_unknown: ran.previous_unknown,
            owed_spaces: ran.owed_spaces,
            copies_left: ran.copies_left,
            restored: false,
        }
    }

    #[test]
    fn a_service_on_default_settings_writes_nothing_to_the_windows_picture() {
        let defaults = quiet(Vec::new());
        assert!(!defaults.background && !defaults.disable_slideshow && !defaults.live);
        let one = vec![target(Some("m-a"), "A")];
        let two = vec![target(Some("m-a"), "A"), target(Some("m-b"), "A")];
        let log = new_log();
        let mut ops = Fake::new(
            &log,
            &[("m-a", r"C:\Pictures\mine.jpg"), ("m-b", r"C:\Pictures\mine.jpg")],
        );
        let mut driver = Driver::new(true);
        // An older path is stored (a migrated C# setting has one). Whatever job the driver hands out runs on the fake.
        let stored = r"C:\Pictures\old.jpg";
        let mut jobs = 0;
        for (step, targets) in [
            ("the start, nothing placed yet", Vec::new()),
            ("a wallpaper placed", one),
            ("a monitor change while it runs", two.clone()),
            ("the tray Close, nothing is placed any more", Vec::new()),
            ("Open Wallpaper", two.clone()),
            ("a rule closes every wallpaper", Vec::new()),
            ("the rule lets go", two),
            ("the exit, the service is closing", Vec::new()),
        ] {
            if let Some((generation, job)) = driver.follow(quiet(targets), stored) {
                jobs += 1;
                let ran = run_job(&mut ops, &job, &mut |_| panic!("a save at {step}"));
                driver.done(&finished(generation, ran.set), stored);
            }
        }
        assert_eq!(jobs, 0, "with both rows off no job is ever handed out");
        assert!(
            log.borrow().is_empty(),
            "no OS call, not even a read: {:?}",
            log.borrow()
        );
        // And a job that has nothing asked runs no OS call.
        let nothing = Job {
            restore: false,
            apply: None,
            live: false,
            saved: stored.to_owned(),
            ours: Ours::default(),
        };
        assert_eq!(run_job(&mut ops, &nothing, &mut |_| Ok(())), Ran::default());
        assert!(log.borrow().is_empty());
        // An OS that cannot set the picture is never asked either.
        let mut incapable = Driver::new(false);
        let mut asking = quiet(vec![target(Some("m-a"), "A")]);
        asking.background = true;
        asking.live = true;
        assert!(incapable.follow(asking, "").is_none());
    }

    fn asking(background: bool, live: bool, targets: Vec<PlanTarget>) -> Wanted {
        Wanted {
            background,
            live,
            ..quiet(targets)
        }
    }

    #[test]
    fn the_driver_applies_when_the_wallpaper_is_placed_and_restores_when_background_image_goes_off() {
        let mut driver = Driver::new(true);
        let placed = vec![target(Some("m-a"), "A")];
        assert!(
            driver.follow(asking(true, false, Vec::new()), "").is_none(),
            "no wallpaper yet"
        );
        let (first, job) = driver
            .follow(asking(true, false, placed.clone()), "")
            .expect("an apply");
        assert!(job.apply.is_some() && !job.restore && !job.live);
        assert_eq!(driver.done(&finished(first, Vec::new()), "").job, None);
        // The same look again does nothing.
        assert!(driver.follow(asking(true, false, placed.clone()), "").is_none());
        // Off after on: the saved picture is put back.
        let (_, job) = driver
            .follow(asking(false, false, placed), r"C:\mine.png")
            .expect("a restore");
        assert!(job.restore && job.apply.is_none());
        assert_eq!(job.saved, r"C:\mine.png");
    }

    #[test]
    fn a_newer_request_waits_for_the_running_job_and_replaces_an_older_waiting_one() {
        let mut driver = Driver::new(true);
        let one = vec![target(Some("m-a"), "A")];
        let two = vec![target(Some("m-a"), "B")];
        let three = vec![target(Some("m-a"), "C")];
        let (first, _) = driver.follow(asking(true, false, one), "").expect("started");
        assert!(driver.follow(asking(true, false, two), "").is_none(), "waits");
        assert!(
            driver.follow(asking(true, false, three.clone()), "").is_none(),
            "replaces the waiting one"
        );

        let next = driver.done(&finished(first, Vec::new()), "saved");

        let (second, job) = next.job.expect("the waiting job starts");
        assert_eq!(job.apply.expect("an apply").targets, three);
        assert_eq!(job.saved, "saved");
        assert!(second > first);
        assert!(!next.turn_off);
    }

    #[test]
    fn a_restore_that_waits_is_not_lost_to_a_newer_look_that_puts_nothing_back() {
        let mut driver = Driver::new(true);
        let placed = vec![target(Some("m-a"), "A")];
        let (first, _) = driver
            .follow(asking(true, false, placed.clone()), "")
            .expect("an apply");
        // Off while the apply runs: a restore waits; then the monitors change with Background Image still off.
        assert!(driver.follow(asking(false, false, placed), "").is_none());
        assert!(
            driver
                .follow(
                    asking(false, true, vec![target(Some("m-a"), "A"), target(Some("m-b"), "A")]),
                    ""
                )
                .is_none()
        );

        let (_, job) = driver
            .done(&finished(first, Vec::new()), "kept")
            .job
            .expect("the waiting job");

        assert!(job.restore, "the restore survived");
        assert!(job.live);
    }

    #[test]
    fn a_failed_apply_turns_the_setting_off_and_one_restore_follows_only_when_nothing_newer_was_asked() {
        let scratch = Scratch::new("failed-restore");
        // Theme A has its thumbnail, theme B names one that is missing: a Use of B fails before any write.
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", None);
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let mine = scratch.0.join("mine.png");
        let saved = picture_file(&mine);
        let other = PathBuf::from(r"C:\Pictures\other.jpg");
        let wanted = |theme: &str| Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(true, false, vec![target(Some("m-a"), theme)])
        };
        let off = Wanted {
            background: false,
            ..wanted("B")
        };

        // The first apply of all fails: the shell shows only pictures of the user's own.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &saved), ("m-b", &other.to_string_lossy())]);
        let mut driver = Driver::new(true);
        let (generation, job) = driver.follow(wanted("B"), &saved).expect("an apply");
        let ran = run_job(&mut ops, &job, &mut |_| panic!("nothing is saved"));
        assert!(ran.failed.is_some());
        let next = driver.done(&reported(generation, &ran), &saved);
        // The setting goes off and exactly one job follows: a restore with no apply.
        assert!(next.turn_off);
        let (restore, job) = next.job.expect("the restore after the failure");
        assert!(job.restore && job.apply.is_none() && !job.live);
        assert_eq!(job.saved, saved);
        assert_eq!(
            run_job(&mut ops, &job, &mut |_| panic!("nothing is saved by a restore")),
            Ran::default()
        );
        assert_eq!(*log.borrow(), vec!["monitors"], "the restore reads the shell");
        assert!(
            writes(&log).is_empty(),
            "no picture of ours is on show: nothing is written"
        );
        // The look at the stored off value starts no second restore, while the first runs and after it ended, and
        // the request that failed is not tried again.
        assert!(driver.follow(off.clone(), &saved).is_none());
        let next = driver.done(&finished(restore, Vec::new()), &saved);
        assert!(!next.turn_off && next.job.is_none());
        assert!(driver.follow(off.clone(), &saved).is_none());

        // The thumbnail of an earlier apply is on show on the first monitor when the Use of B fails: the restore
        // sets the saved picture on that monitor and on no other.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &saved), ("m-b", &other.to_string_lossy())]);
        let mut driver = Driver::new(true);
        let mut stored = String::new();
        let (generation, job) = driver.follow(wanted("A"), "").expect("an apply");
        let ran = run_job(&mut ops, &job, &mut |path| {
            stored = path.to_owned();
            Ok(())
        });
        assert_eq!(stored, saved, "the user's picture was saved at the first apply");
        assert_eq!(ops.pictures(), [thumbnail, other.clone()]);
        assert!(driver.done(&reported(generation, &ran), &stored).job.is_none());
        let (generation, job) = driver.follow(wanted("B"), &stored).expect("the Use of B");
        let ran = run_job(&mut ops, &job, &mut |_| panic!("nothing is saved"));
        assert!(ran.failed.is_some());
        assert_eq!(writes(&log), vec!["set m-a"], "the failed apply wrote nothing");
        let next = driver.done(&reported(generation, &ran), &stored);
        assert!(next.turn_off);
        let (restore, job) = next.job.expect("the restore after the failure");
        assert!(job.restore && job.apply.is_none());
        assert_eq!(
            run_job(&mut ops, &job, &mut |_| panic!("nothing is saved by a restore")),
            Ran::default()
        );
        assert_eq!(
            writes(&log),
            vec!["set m-a", "set m-a"],
            "one set, on the monitor of ours"
        );
        assert_eq!(ops.pictures(), [mine, other], "off: the user's own picture is back");
        assert!(driver.done(&finished(restore, Vec::new()), &stored).job.is_none());
        assert!(driver.follow(off, &stored).is_none(), "no second restore");

        let placed = vec![target(Some("m-a"), "A")];
        let failed = |generation| Finished {
            failed: Some("no thumbnail".to_owned()),
            ..finished(generation, Vec::new())
        };
        // A newer request waits: the failure of the older one changes nothing, and the job that starts is the one
        // that waited, not a restore.
        let mut driver = Driver::new(true);
        let (generation, _) = driver
            .follow(asking(true, false, placed.clone()), "")
            .expect("an apply");
        assert!(
            driver
                .follow(asking(true, false, vec![target(Some("m-a"), "B")]), "")
                .is_none()
        );
        let next = driver.done(&failed(generation), "");
        assert!(!next.turn_off, "a stale result does not turn the newer request off");
        let (_, job) = next.job.expect("the waiting job");
        assert!(job.apply.is_some() && !job.restore);
        // A result of a job that is not the running one is ignored.
        let mut driver = Driver::new(true);
        let (generation, _) = driver.follow(asking(true, false, placed), "").expect("an apply");
        let next = driver.done(&failed(generation + 7), "");
        assert!(!next.turn_off && next.job.is_none());
    }

    #[test]
    fn a_failed_apply_is_not_tried_again_while_the_same_is_asked() {
        let placed = vec![target(Some("m-a"), "A")];
        let failed = |generation| Finished {
            failed: Some("no thumbnail".to_owned()),
            ..finished(generation, Vec::new())
        };
        // The settings cannot be saved (no settings file): the failure cannot turn Background Image off, so the service
        // keeps asking for the same after every event.
        let mut settings = sucrose_config::model::Settings::default();
        settings.engine.background_image = true;
        let mut host = SettingsHost::unsaved(settings);
        let asked = |host: &SettingsHost, targets: &[PlanTarget]| {
            asking(host.settings().engine.background_image, false, targets.to_vec())
        };
        // The running job fails; the restore that follows the failure runs to its end.
        let fail = |driver: &mut Driver, generation: u64| {
            let next = driver.done(&failed(generation), "");
            assert!(next.turn_off);
            let (restore, job) = next.job.expect("the restore after the failure");
            assert!(job.restore && job.apply.is_none());
            assert!(driver.done(&finished(restore, Vec::new()), "").job.is_none());
        };
        let mut driver = Driver::new(true);
        let (generation, _) = driver.follow(asked(&host, &placed), "").expect("an apply");
        fail(&mut driver, generation);
        let events = background_failed(&mut host);
        assert_eq!(events.len(), 2, "the Portal is told once");
        assert!(
            host.settings().engine.background_image,
            "the off value could not be stored"
        );
        for look in ["the look after the failure", "the next event", "a third look"] {
            assert!(driver.follow(asked(&host, &placed), "").is_none(), "{look}");
        }
        // A real change tries once more: another theme on the monitor.
        let other = vec![target(Some("m-a"), "B")];
        let (generation, job) = driver
            .follow(asked(&host, &other), "")
            .expect("another theme is a new request");
        assert_eq!(job.apply.expect("an apply").targets, other);
        // That one fails too and is not tried again either; the first request is new again (the theme changed back).
        fail(&mut driver, generation);
        assert!(driver.follow(asked(&host, &other), "").is_none());
        assert!(driver.follow(asked(&host, &placed), "").is_some());

        // The off value was stored: the look at it starts no second restore, and off then on again tries once more.
        let mut driver = Driver::new(true);
        let (generation, _) = driver
            .follow(asking(true, false, placed.clone()), "")
            .expect("an apply");
        // Also while the restore of the failure still runs.
        let (restore, _) = driver
            .done(&failed(generation), "")
            .job
            .expect("the restore after the failure");
        assert!(driver.follow(asking(true, false, placed.clone()), "").is_none());
        assert!(driver.done(&finished(restore, Vec::new()), "").job.is_none());
        assert!(driver.follow(asking(true, false, placed.clone()), "").is_none());
        assert!(
            driver.follow(asking(false, false, placed.clone()), "kept").is_none(),
            "no second restore"
        );
        assert!(
            driver.follow(asking(false, false, placed.clone()), "kept").is_none(),
            "the same look"
        );
        let (_, job) = driver
            .follow(asking(true, false, placed), "kept")
            .expect("turned on again");
        assert!(job.apply.is_some() && !job.restore);
    }

    #[test]
    fn the_driver_remembers_an_earlier_library_and_the_files_that_were_set() {
        let mut driver = Driver::new(true);
        let in_library = |library: &str| Wanted {
            library: PathBuf::from(library),
            ..asking(true, false, vec![target(Some("m-a"), "A")])
        };
        let rule = |library: &str, earlier: &[&str], set: &[&str]| Ours {
            library: PathBuf::from(library),
            cache: PathBuf::from("cache"),
            earlier_libraries: earlier.iter().map(PathBuf::from).collect(),
            set: set.iter().map(PathBuf::from).collect(),
            desktop: PathBuf::new(),
        };
        // A service that just started remembers nothing: the library and the cache alone tell.
        let (first, job) = driver.follow(in_library("old"), "").expect("an apply");
        assert_eq!(job.ours, rule("old", &[], &[]));
        assert_eq!(job.apply.as_ref().map(|apply| &apply.ours), Some(&job.ours));
        // The library moves while that apply runs. The job that waits knows the old folder at once and, when the
        // first apply ends, the file it set.
        assert!(driver.follow(in_library("new"), "").is_none(), "waits");
        let (second, job) = driver
            .done(&finished(first, vec![PathBuf::from("old/A/thumb.png")]), "")
            .job
            .expect("the waiting job");
        assert_eq!(job.ours, rule("new", &["old"], &["old/A/thumb.png"]));
        // A later look carries both, and nothing is listed twice: the same file set again, the old folder left again.
        let set_again = vec![PathBuf::from("OLD/A/thumb.png"), PathBuf::from("new/A/thumb.png")];
        assert!(driver.done(&finished(second, set_again), "").job.is_none());
        let (third, job) = driver.follow(in_library("old"), "").expect("an apply");
        assert_eq!(
            job.ours,
            rule("old", &["old", "new"], &["old/A/thumb.png", "new/A/thumb.png"])
        );
        assert!(driver.done(&finished(third, Vec::new()), "").job.is_none());
        let (_, job) = driver.follow(in_library("new"), "").expect("an apply");
        assert_eq!(
            job.ours.earlier_libraries,
            rule("", &["old", "new"], &[]).earlier_libraries
        );
        // The result of a job that is not the running one changes no state, but what it set is ours all the same.
        driver.done(&finished(99, vec![PathBuf::from("late/thumb.png")]), "");
        assert!(driver.follow(in_library("old"), "").is_none(), "waits");
        let Some(waiting) = &driver.pending else {
            panic!("a job waits");
        };
        assert!(waiting.ours.holds(Path::new("late/thumb.png")));
    }

    #[test]
    fn background_image_turned_on_and_off_with_no_wallpaper_placed_writes_nothing() {
        let scratch = Scratch::new("on-off");
        // An older picture of the user's is stored; they show another one now.
        let stored = picture_file(&scratch.0.join("older.png"));
        let now = r"C:\Pictures\now.jpg";
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", now)]);
        let mut driver = Driver::new(true);
        let wanted = |background| Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(background, false, Vec::new())
        };
        assert!(
            driver.follow(wanted(true), &stored).is_none(),
            "nothing is placed: no apply"
        );

        let (_, job) = driver.follow(wanted(false), &stored).expect("the look at off");
        let ran = run_job(&mut ops, &job, &mut |_| panic!("nothing is saved"));

        assert!(job.restore);
        assert_eq!(ran, Ran::default());
        assert!(writes(&log).is_empty(), "{:?}", log.borrow());
        assert_eq!(ops.pictures(), [PathBuf::from(now)]);
    }

    #[test]
    fn the_users_picture_is_saved_at_the_apply_and_comes_back_when_background_image_goes_off() {
        let scratch = Scratch::new("round-trip");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let mine = scratch.0.join("mine.png");
        let other = PathBuf::from(r"C:\Pictures\other.jpg");
        let log = new_log();
        // Two monitors with pictures of the user's own; only the first plays.
        let mut ops = Fake::new(
            &log,
            &[("m-a", &picture_file(&mine)), ("m-b", &other.to_string_lossy())],
        );
        let mut driver = Driver::new(true);
        let wanted = |background| Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(background, false, vec![target(Some("m-a"), "A")])
        };
        let mut stored = String::new();

        let (generation, job) = driver.follow(wanted(true), "").expect("an apply");
        let ran = run_job(&mut ops, &job, &mut |path| {
            stored = path.to_owned();
            Ok(())
        });

        assert_eq!(ran.failed, None);
        assert_eq!(
            stored,
            mine.to_string_lossy(),
            "the picture of the monitor that is changed"
        );
        assert_eq!(ops.pictures(), [thumbnail, other.clone()]);
        assert!(driver.done(&finished(generation, ran.set), &stored).job.is_none());

        let (_, job) = driver.follow(wanted(false), &stored).expect("a restore");
        let ran = run_job(&mut ops, &job, &mut |_| panic!("nothing is saved by a restore"));

        assert_eq!(ran, Ran::default());
        assert_eq!(
            ops.pictures(),
            [mine, other],
            "the monitor that was changed shows the user's picture again; the other was never touched"
        );
        assert_eq!(writes(&log), vec!["set m-a", "set m-a"]);
    }

    #[test]
    fn a_wallpaper_that_stops_gets_the_users_picture_back_and_one_that_is_placed_again_is_applied_again() {
        let scratch = Scratch::new("stopped");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let mine = scratch.0.join("mine.png");
        let other = PathBuf::from(r"C:\Pictures\other.jpg");
        let log = new_log();
        // Two monitors with pictures of the user's own; only the first plays.
        let mut ops = Fake::new(
            &log,
            &[("m-a", &picture_file(&mine)), ("m-b", &other.to_string_lossy())],
        );
        let mut driver = Driver::new(true);
        // Background Image stays on from the first look to the last; Windows Slideshow is on too.
        let wanted = |targets: Vec<PlanTarget>| Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(true, true, targets)
        };
        let placed = || vec![target(Some("m-a"), "A")];
        let mut stored = String::new();

        let (generation, job) = driver.follow(wanted(placed()), "").expect("an apply");
        assert!(driver.busy());
        let ran = run_job(&mut ops, &job, &mut |path| {
            stored = path.to_owned();
            Ok(())
        });
        assert_eq!(ops.pictures(), [thumbnail.clone(), other.clone()]);
        assert!(driver.done(&reported(generation, &ran), &stored).job.is_none());
        assert!(!driver.busy());

        // The wallpaper stops: the tray Close, a rule that closed every wallpaper or the service closing leave no monitor
        // that plays. One restore and nothing else: the saved picture goes to the monitor that shows the thumbnail.
        let (generation, job) = driver.follow(wanted(Vec::new()), &stored).expect("a restore");
        assert!(job.restore && job.apply.is_none() && !job.live);
        let ran = run_job(&mut ops, &job, &mut |_| panic!("nothing is saved by a restore"));
        assert_eq!(ran, Ran::default());
        assert_eq!(
            writes(&log),
            vec!["set m-a", "set m-a"],
            "exactly one set after the apply's"
        );
        assert_eq!(ops.pictures(), [mine, other.clone()]);
        let next = driver.done(&reported(generation, &ran), &stored);
        assert!(!next.turn_off && next.job.is_none(), "Background Image stays on");
        assert!(driver.follow(wanted(Vec::new()), &stored).is_none(), "the same look");

        // Open Wallpaper, or the rule lets go: the wallpaper is placed again and applied again. The user's picture is
        // the one stored already, so nothing is saved a second time.
        let (generation, job) = driver.follow(wanted(placed()), &stored).expect("an apply");
        assert!(job.apply.is_some() && !job.restore && job.live);
        let ran = run_job(&mut ops, &job, &mut |_| panic!("the stored picture is not saved again"));
        assert_eq!(ops.pictures(), [thumbnail, other]);
        assert!(driver.done(&reported(generation, &ran), &stored).job.is_none());

        // Stopped again, then Background Image goes off: the look at off finds no picture of ours and writes nothing.
        let (generation, job) = driver.follow(wanted(Vec::new()), &stored).expect("a restore");
        let ran = run_job(&mut ops, &job, &mut |_| panic!("nothing is saved by a restore"));
        assert!(driver.done(&reported(generation, &ran), &stored).job.is_none());
        let written = writes(&log).len();
        let off = Wanted {
            background: false,
            ..wanted(Vec::new())
        };
        let (_, job) = driver.follow(off, &stored).expect("the look at off");
        assert_eq!(run_job(&mut ops, &job, &mut |_| Ok(())), Ran::default());
        assert_eq!(writes(&log).len(), written);

        // Background Image on with nothing placed, from the start: there is nothing to stop and nothing to put back.
        let mut driver = Driver::new(true);
        assert!(driver.follow(wanted(Vec::new()), &stored).is_none());
        // And a wallpaper whose apply failed is not "stopped" later: the restore of the failure ran already.
        let (generation, _) = driver.follow(wanted(placed()), &stored).expect("an apply");
        let failed = Finished {
            failed: Some("no thumbnail".to_owned()),
            ..finished(generation, Vec::new())
        };
        let (restore, _) = driver
            .done(&failed, &stored)
            .job
            .expect("the restore after the failure");
        assert!(driver.done(&finished(restore, Vec::new()), &stored).job.is_none());
        assert!(driver.follow(wanted(Vec::new()), &stored).is_none());
    }

    #[test]
    fn after_a_restart_the_thumbnail_of_the_last_session_is_ours_and_off_puts_the_picture_back() {
        let scratch = Scratch::new("restart");
        theme_folder(&scratch.library(), "A", "thumb.webp", Some(image::ImageFormat::WebP));
        let mine = scratch.0.join("mine.png");
        let stored = picture_file(&mine);
        // The last session left the converted thumbnail on both monitors and the user's picture in the settings; the
        // driver of the new session remembers nothing.
        let converted = scratch.cache().join(CACHE_FOLDER).join("A.png");
        let shown = converted.to_string_lossy();
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", &shown), ("m-b", &shown)]);
        let mut driver = Driver::new(true);
        let wanted = |background| Wanted {
            mode: DisplayScreenType::SameDuplicate,
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(background, false, vec![target(Some("m-a"), "A")])
        };

        let (generation, job) = driver.follow(wanted(true), &stored).expect("the apply of the start");
        let ran = run_job(&mut ops, &job, &mut |_| {
            panic!("a thumbnail is not saved as the user's picture")
        });
        assert_eq!(ran.set, [converted]);
        assert!(driver.done(&finished(generation, ran.set), &stored).job.is_none());
        let (_, job) = driver.follow(wanted(false), &stored).expect("a restore");
        assert_eq!(run_job(&mut ops, &job, &mut |_| Ok(())), Ran::default());

        assert_eq!(ops.pictures(), [mine.clone(), mine]);
        assert_eq!(writes(&log), vec!["set all", "set m-a", "set m-b"]);
    }

    #[test]
    fn windows_slideshow_turned_on_is_checked_with_the_os_only_while_a_wallpaper_is_applied_and_passes_once_approved() {
        let mut driver = Driver::new(true);
        let on = SettingChange::DisableSlideshowLive(true);
        assert_eq!(
            driver.hold_toggle(&SettingChange::DisableSlideshowLive(false), true),
            Hold::Pass
        );
        assert_eq!(
            driver.hold_toggle(&SettingChange::DisableSlideshow(true), true),
            Hold::Pass
        );
        assert_eq!(driver.hold_toggle(&on, false), Hold::Pass, "no wallpaper applied");
        assert_eq!(driver.hold_toggle(&on, true), Hold::Check);
        driver.approve_toggle();
        assert_eq!(
            driver.hold_toggle(&on, true),
            Hold::Pass,
            "the approved change passes once"
        );
        assert_eq!(
            driver.hold_toggle(&on, true),
            Hold::Check,
            "the next one is checked again"
        );
        assert_eq!(
            Driver::new(false).hold_toggle(&on, true),
            Hold::Pass,
            "an OS without the capability"
        );
    }

    /// The operations of macOS over the fake shell, with the copies beside the scratch library.
    fn spaced(scratch: &Scratch, log: &Log, monitors: &[(&str, &str)]) -> SpacedOps<Fake> {
        SpacedOps::new(Fake::new(log, monitors), scratch.desktop())
    }

    /// A job that applies `theme` to `monitors`, per display or as one picture for every monitor.
    fn apply_job(scratch: &Scratch, mode: DisplayScreenType, monitors: &[&str], theme: &str) -> Job {
        let targets = monitors.iter().map(|monitor| target(Some(monitor), theme)).collect();
        Job {
            restore: false,
            apply: Some(request(scratch, mode, targets)),
            live: false,
            saved: String::new(),
            ours: ours(scratch),
        }
    }

    /// A job that only puts back what was there.
    fn restore_job(scratch: &Scratch) -> Job {
        Job {
            restore: true,
            apply: None,
            live: false,
            saved: String::new(),
            ours: ours(scratch),
        }
    }

    /// Runs `job` and returns what it did with what it saved as the user's picture.
    fn run(ops: &mut dyn OsWallpaperOps, job: &Job) -> (Ran, Vec<String>) {
        let mut saves = Vec::new();
        let ran = run_job(ops, job, &mut |path| {
            saves.push(path.to_owned());
            Ok(())
        });
        (ran, saves)
    }

    /// The records, without since when they wait: that is a time of the run.
    fn records(scratch: &Scratch) -> Vec<PictureRecord> {
        let mut records = desktop_state::load(&scratch.desktop()).pictures;
        for record in &mut records {
            record.owed_since = None;
        }
        records
    }

    /// The copies in the folder, by name.
    fn copies(scratch: &Scratch) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(scratch.desktop())
            .expect("the folder of the copies")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("picture-"))
            .collect();
        names.sort();
        names
    }

    fn record(id: u64, display: &str, previous: &str) -> PictureRecord {
        PictureRecord {
            id,
            display: display.to_owned(),
            file: format!("picture-{id}.png"),
            previous: PathBuf::from(previous),
            layout: None,
            done: false,
            owed_since: None,
        }
    }

    /// The record of [record] once its Space was dealt with.
    fn done_record(id: u64, display: &str, previous: &str) -> PictureRecord {
        PictureRecord {
            done: true,
            ..record(id, display, previous)
        }
    }

    #[test]
    fn a_picture_is_a_copy_with_a_record_of_what_was_there() {
        let scratch = Scratch::new("copy");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let thumbnail = scratch.library().join("A").join("thumb.png");
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);

        let (ran, saves) = run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );

        assert_eq!(ran.failed, None);
        let copy = scratch.desktop().join("picture-0.png");
        assert_eq!(ops.inner.pictures(), std::slice::from_ref(&copy));
        assert_eq!(
            fs::read(&copy).expect("the copy"),
            fs::read(&thumbnail).expect("the thumbnail")
        );
        assert_eq!(records(&scratch), [record(0, "m-a", &mine)]);
        assert_eq!(saves, [mine], "the stored path is the user's picture, as on Windows");
        assert!(ran.owed_spaces && !ran.previous_unknown);
        assert_eq!(writes(&log), ["set m-a"]);
    }

    #[test]
    fn a_second_theme_on_the_same_space_keeps_the_first_previous_picture() {
        let scratch = Scratch::new("second");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);

        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        let (ran, saves) = run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "B"),
        );

        assert_eq!(ran.failed, None);
        assert_eq!(saves, Vec::<String>::new(), "a copy is never the user's picture");
        assert_eq!(
            records(&scratch),
            [done_record(0, "m-a", &mine), record(1, "m-a", &mine)]
        );
        assert_eq!(
            copies(&scratch),
            ["picture-0.png", "picture-1.png"],
            "another Space may show the copy of the first theme"
        );

        let (ran, _) = run(&mut ops, &restore_job(&scratch));
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
        assert_eq!(
            records(&scratch),
            [done_record(0, "m-a", &mine), done_record(1, "m-a", &mine)]
        );
        assert!(!ran.owed_spaces && !ran.previous_unknown);
    }

    #[test]
    fn a_set_that_is_not_seen_keeps_its_record_and_copy() {
        let scratch = Scratch::new("unseen");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        ops.inner.unconfirmed_sets = vec![0];

        let (ran, _) = run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );

        assert!(ran.failed.is_some(), "a picture that is not seen is a failure");
        assert_eq!(records(&scratch), [record(0, "m-a", &mine)]);
        assert_eq!(copies(&scratch), ["picture-0.png"], "the Space may show this file");
        assert!(ran.owed_spaces);
        // That Space is opened again and shows the copy: it gets its picture back.
        ops.inner.monitors[0].file = scratch.desktop().join("picture-0.png");
        let (ran, _) = run(&mut ops, &restore_job(&scratch));
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
        assert!(!ran.previous_unknown);
    }

    #[test]
    fn a_space_switched_right_after_a_set_is_no_failure() {
        let scratch = Scratch::new("switched-after");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let other = picture_file(&scratch.0.join("other.png"));
        let log = new_log();
        let apply = apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A");

        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        ops.inner.unconfirmed_sets = vec![0];
        ops.inner.shows_after_unseen = Some(PathBuf::from(&other));
        let (ran, _) = run(&mut ops, &apply);
        assert_eq!(ran.failed, None, "another Space is open");
        assert_eq!(records(&scratch), [record(0, "m-a", &mine)]);
        assert_eq!(copies(&scratch), ["picture-0.png"]);
        assert!(ran.owed_spaces);
        assert_eq!(writes(&log), ["set m-a"], "nothing is rolled back");

        // A picture that only came late is set too.
        let scratch = Scratch::new("came-late");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let mut ops = spaced(&scratch, &new_log(), &[("m-a", &mine)]);
        ops.inner.unconfirmed_sets = vec![0];
        ops.inner.shows_after_unseen = Some(scratch.desktop().join("picture-0.png"));
        let (ran, _) = run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        assert_eq!(ran.failed, None);
        assert_eq!(records(&scratch), [record(0, "m-a", &mine)]);
    }

    #[test]
    fn a_restore_that_is_not_seen_keeps_its_record() {
        let scratch = Scratch::new("unseen-back");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        ops.inner.unconfirmed_sets = vec![1];

        let (ran, _) = run(&mut ops, &restore_job(&scratch));

        assert_eq!(records(&scratch), [record(0, "m-a", &mine)]);
        assert_eq!(copies(&scratch), ["picture-0.png"]);
        assert!(ran.owed_spaces);
    }

    #[test]
    fn an_apply_over_a_space_that_changed_records_the_space_that_is_written() {
        let scratch = Scratch::new("switch-apply");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let other = picture_file(&scratch.0.join("other.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        // Another Space comes up between the look and the write.
        ops.inner.switches = vec![("m-a".to_owned(), PathBuf::from(&other))];

        let (ran, _) = run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );

        assert_eq!(ran.failed, None);
        assert_eq!(records(&scratch), [record(1, "m-a", &other)]);
        assert_eq!(copies(&scratch), ["picture-1.png"], "the unused copy is gone");
        assert_eq!(writes(&log), ["set m-a"]);

        // Spaces that never stay still: the apply fails and nothing is left behind.
        ops.inner.switches = [&mine, &other, &mine]
            .map(|picture| ("m-a".to_owned(), PathBuf::from(picture)))
            .to_vec();
        assert_eq!(ops.inner.switches.len(), SPACE_TRIES);
        let (ran, _) = run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        assert!(ran.failed.is_some());
        assert_eq!(records(&scratch), [record(1, "m-a", &other)]);
        assert_eq!(copies(&scratch), ["picture-1.png"]);
    }

    #[test]
    fn a_restore_over_a_space_that_changed_writes_nothing_and_keeps_the_record() {
        let scratch = Scratch::new("switch-restore");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let other = picture_file(&scratch.0.join("other.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        ops.inner.switches = vec![("m-a".to_owned(), PathBuf::from(&other))];
        log.borrow_mut().clear();

        let (ran, _) = run(&mut ops, &restore_job(&scratch));

        assert_eq!(writes(&log), Vec::<String>::new(), "the other Space keeps its picture");
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&other)]);
        assert_eq!(records(&scratch), [record(0, "m-a", &mine)]);
        assert_eq!(copies(&scratch), ["picture-0.png"]);
        assert!(ran.owed_spaces && !ran.previous_unknown);
    }

    #[test]
    fn a_copy_on_show_on_several_spaces_gives_each_its_picture_back() {
        let scratch = Scratch::new("several");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        let copy = ops.inner.monitors[0].file.clone();
        run(&mut ops, &restore_job(&scratch));
        assert_eq!(
            copies(&scratch),
            ["picture-0.png"],
            "the file stays for the other Spaces"
        );

        // Another Space took the same copy over, as a new one does.
        ops.inner.monitors[0].file = copy;
        let (ran, _) = run(&mut ops, &restore_job(&scratch));

        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
        assert!(!ran.owed_spaces && !ran.previous_unknown);
        assert!(!records_left(&scratch.0), "nothing is owed at the next start");
    }

    #[test]
    fn a_picture_comes_back_laid_as_it_was() {
        let scratch = Scratch::new("layout");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        // The user's own choice: not scaled, not cut, on a fill colour.
        let centred = PictureLayout {
            scaling: Some(2),
            clipping: Some(false),
            fill_color: Some([0, 0x8000, u16::MAX, u16::MAX]),
        };
        ops.inner.monitors[0].layout = Some(centred.clone());

        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        assert_eq!(
            ops.inner.monitors[0].layout, None,
            "a picture of ours fills the display"
        );
        // A second theme keeps what was recorded first, not the layout of our own picture.
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "B"),
        );
        assert_eq!(records(&scratch)[0].layout, Some(centred.clone()));
        let text = fs::read_to_string(scratch.desktop().join("State.json")).expect("the state");
        assert!(text.contains("fill_color"), "the layout is on disk: {text}");

        run(&mut ops, &restore_job(&scratch));

        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
        assert_eq!(ops.inner.monitors[0].layout, Some(centred));
    }

    #[test]
    fn a_restore_touches_only_the_displays_that_show_a_copy() {
        let scratch = Scratch::new("touch");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let one = picture_file(&scratch.0.join("one.png"));
        let two = picture_file(&scratch.0.join("two.png"));
        let chosen = picture_file(&scratch.0.join("chosen.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &one), ("m-b", &two)]);
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::SameDuplicate, &["m-a", "m-b"], "A"),
        );
        assert_eq!(copies(&scratch), ["picture-0.png", "picture-1.png"], "one copy each");
        // The user chooses another picture on the second display.
        ops.inner.monitors[1].file = PathBuf::from(&chosen);
        log.borrow_mut().clear();

        let (ran, _) = run(&mut ops, &restore_job(&scratch));

        assert_eq!(ops.inner.pictures(), [PathBuf::from(&one), PathBuf::from(&chosen)]);
        assert_eq!(writes(&log), ["set m-a"]);
        // The record of the second display waits: its Space may not be the open one.
        assert_eq!(records(&scratch), [done_record(0, "m-a", &one), record(1, "m-b", &two)]);
        assert_eq!(copies(&scratch), ["picture-0.png", "picture-1.png"]);
        assert!(ran.owed_spaces && !ran.previous_unknown);
    }

    #[test]
    fn a_previous_picture_that_is_gone_is_reported_and_left() {
        let scratch = Scratch::new("gone");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        // The second display showed a colour: there is no picture to keep.
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine), ("m-b", "")]);
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::SameDuplicate, &["m-a", "m-b"], "A"),
        );
        let shown = ops.inner.pictures();
        fs::remove_file(&mine).expect("the user removes the picture");
        log.borrow_mut().clear();

        let (ran, _) = run(&mut ops, &restore_job(&scratch));

        assert_eq!(ops.inner.pictures(), shown, "the copies stay on show");
        assert_eq!(writes(&log), Vec::<String>::new());
        assert!(ran.previous_unknown && !ran.owed_spaces);
        assert_eq!(records(&scratch), [record(0, "m-a", &mine), record(1, "m-b", "")]);
        assert_eq!(copies(&scratch), ["picture-0.png", "picture-1.png"]);

        // With the records lost, a copy that is on show is still not kept as the picture from before.
        fs::remove_file(scratch.desktop().join("State.json")).expect("the records go");
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        assert_eq!(records(&scratch)[0].previous, PathBuf::new());
    }

    #[test]
    fn theme_changes_never_lose_the_picture_of_the_user() {
        let scratch = Scratch::new("cycle");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let first = picture_file(&scratch.0.join("first.png"));
        let second = picture_file(&scratch.0.join("second.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &first)]);
        let apply = apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A");
        run(&mut ops, &apply);
        let first_space = ops.inner.monitors[0].file.clone();
        // Another Space is open now, and its theme changes far past the limit.
        ops.inner.monitors[0].file = PathBuf::from(&second);
        for _ in 0..2 * desktop_state::PICTURE_LIMIT {
            run(&mut ops, &apply);
        }
        assert_eq!(records(&scratch).len(), desktop_state::PICTURE_LIMIT);
        assert_eq!(
            records(&scratch)[0],
            record(0, "m-a", &first),
            "the only record of the first Space stays"
        );
        run(&mut ops, &restore_job(&scratch));
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&second)]);

        ops.inner.monitors[0].file = first_space;
        run(&mut ops, &restore_job(&scratch));
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&first)]);
    }

    #[test]
    fn a_copy_without_a_record_gets_the_picture_of_the_newest_record_of_its_display() {
        let scratch = Scratch::new("unrecorded");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        let apply = apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A");
        run(&mut ops, &apply);
        // A copy whose record went at the limit.
        let gone = scratch.desktop().join("picture-900.png");

        ops.inner.monitors[0].file = gone.clone();
        let (ran, _) = run(&mut ops, &restore_job(&scratch));
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
        assert!(!ran.previous_unknown && ran.copies_left);
        assert_eq!(
            records(&scratch),
            [record(0, "m-a", &mine)],
            "the other copy's record waits"
        );

        // A theme change over such a copy keeps the same way back.
        ops.inner.monitors[0].file = gone.clone();
        run(&mut ops, &apply);
        assert_eq!(records(&scratch)[1], record(1, "m-a", &mine));

        // No record of the display at all: it stays, and that is said.
        fs::remove_file(scratch.desktop().join("State.json")).expect("the records go");
        ops.inner.monitors[0].file = gone.clone();
        log.borrow_mut().clear();
        let (ran, _) = run(&mut ops, &restore_job(&scratch));
        assert!(ran.previous_unknown);
        assert_eq!(ops.inner.pictures(), [gone]);
        assert_eq!(writes(&log), Vec::<String>::new());
    }

    #[test]
    fn a_previous_picture_that_a_path_does_not_bring_back_is_reported_and_not_set() {
        let scratch = Scratch::new("refused");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        // What macOS answers when the person never chose a picture.
        let default = scratch.0.join("DefaultDesktop.heic");
        fs::write(&default, "a dynamic picture").expect("the system's picture");
        let default = default.to_string_lossy().into_owned();
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &default)]);
        let (ran, _) = run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        assert!(
            !ran.owed_spaces,
            "no Space is watched for a picture that cannot come back"
        );
        let shown = ops.inner.pictures();
        log.borrow_mut().clear();

        let (ran, _) = run(&mut ops, &restore_job(&scratch));

        assert_eq!(ops.inner.pictures(), shown, "the copy stays on show");
        assert_eq!(writes(&log), Vec::<String>::new());
        assert!(ran.previous_unknown && !ran.owed_spaces);
        assert_eq!(records(&scratch), [record(0, "m-a", &default)]);
    }

    #[test]
    fn a_picture_that_is_missed_for_thirty_days_is_owed_no_longer() {
        let scratch = Scratch::new("end");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let chosen = picture_file(&scratch.0.join("chosen.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        let copy = ops.inner.monitors[0].file.clone();
        // The person gave the Space another picture: its record is never met again.
        ops.inner.monitors[0].file = PathBuf::from(&chosen);
        let (ran, _) = run(&mut ops, &restore_job(&scratch));
        assert!(ran.owed_spaces);
        let since = || desktop_state::load(&scratch.desktop()).pictures[0].owed_since;
        assert!(since().is_some(), "the wait has started");
        let waited = |days: u64| {
            desktop_state::update(&scratch.desktop(), |state| {
                let now = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .expect("a clock after 1970");
                state.pictures[0].owed_since = Some(now.as_secs() - days * 24 * 60 * 60);
            })
            .expect("the state");
        };

        waited(29);
        let (ran, _) = run(&mut ops, &restore_job(&scratch));
        assert!(ran.owed_spaces && records_left(&scratch.0));

        waited(31);
        let (ran, _) = run(&mut ops, &restore_job(&scratch));
        assert!(!ran.owed_spaces && !ran.previous_unknown);
        assert!(!records_left(&scratch.0), "no later start restores or watches");
        assert_eq!(records(&scratch), [done_record(0, "m-a", &mine)]);
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&chosen)]);

        // The record and its copy are still there: a restore that does find the copy gives the picture back.
        ops.inner.monitors[0].file = copy;
        run(&mut ops, &restore_job(&scratch));
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
    }

    #[test]
    fn the_oldest_record_goes_at_the_thirty_third() {
        let scratch = Scratch::new("limit");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);

        for space in 0..=desktop_state::PICTURE_LIMIT {
            // Another Space is open each time: it shows the user's picture.
            ops.inner.monitors[0].file = PathBuf::from(&mine);
            let (ran, _) = run(
                &mut ops,
                &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
            );
            assert_eq!(ran.failed, None, "Space {space}");
        }

        let kept = records(&scratch);
        assert_eq!(kept.len(), 32);
        assert_eq!((kept[0].id, kept[31].id), (1, 32), "the oldest went");
        assert_eq!(copies(&scratch).len(), 32);
        assert!(
            !scratch.desktop().join("picture-0.png").exists(),
            "the oldest went with its copy"
        );
    }

    #[test]
    fn windows_operations_are_not_wrapped() {
        // Only macOS keeps a picture Space by Space: elsewhere a job runs on the platform's calls as before.
        let mut judged = Ours::default();
        SystemOps::wrapped().judge_by(&mut judged);
        assert_eq!(judged.desktop.as_os_str().is_empty(), !cfg!(target_os = "macos"));

        let log = new_log();
        let mut ops = Fake::new(&log, &[]);
        assert!(ops.restore_recorded().is_none());
        assert!(!ops.previous_unknown() && !ops.owed_spaces() && !ops.copies_left());
    }

    /// What the service wants of the picture in the scratch folders: the thumbnail of `theme` on the display, per display.
    fn playing(scratch: &Scratch, background: bool, theme: Option<&str>) -> Wanted {
        let targets = theme.map(|theme| target(Some("m-a"), theme)).into_iter().collect();
        Wanted {
            library: scratch.library(),
            cache: scratch.cache(),
            ..asking(background, false, targets)
        }
    }

    /// Runs the job the driver handed out and tells it the end; the job it starts next.
    fn settle(driver: &mut Driver, ops: &mut SpacedOps<Fake>, handed: Option<(u64, Job)>) -> Option<(u64, Job)> {
        let (generation, job) = handed.expect("a job");
        let (ran, _) = run(ops, &job);
        assert_eq!(ran.failed, None);
        driver.done(&reported(generation, &ran), "").job
    }

    /// Two Spaces of one display that both show a copy, the first one closed: returns what the first one shows.
    fn two_spaces(scratch: &Scratch, driver: &mut Driver, ops: &mut SpacedOps<Fake>) -> PathBuf {
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        theme_folder(&scratch.library(), "B", "thumb.png", Some(image::ImageFormat::Png));
        let second = picture_file(&scratch.0.join("second.png"));
        let handed = driver.follow(playing(scratch, true, Some("A")), "");
        assert!(settle(driver, ops, handed).is_none());
        let first_space = ops.inner.pictures().remove(0);
        // The second Space is open now, with its own picture, when the theme changes.
        ops.inner.monitors[0].file = PathBuf::from(second);
        let handed = driver.follow(playing(scratch, true, Some("B")), "");
        assert!(settle(driver, ops, handed).is_none());
        first_space
    }

    #[test]
    fn a_space_opened_later_gets_its_picture_back() {
        let scratch = Scratch::new("later");
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        let mut driver = Driver::new(true);
        let first_space = two_spaces(&scratch, &mut driver, &mut ops);

        let handed = driver.follow(playing(&scratch, false, Some("B")), "");
        assert!(settle(&mut driver, &mut ops, handed).is_none());
        assert_eq!(ops.inner.pictures(), [scratch.0.join("second.png")], "the open Space");
        assert!(driver.watches_spaces(), "the first Space is owed");

        // The first Space is opened again.
        ops.inner.monitors[0].file = first_space;
        let handed = driver.space_opened("", || true);
        assert!(
            handed
                .as_ref()
                .is_some_and(|(_, job)| job.restore && job.apply.is_none() && !job.live)
        );
        assert!(settle(&mut driver, &mut ops, handed).is_none());

        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
        assert!(records(&scratch).iter().all(|record| record.done));
        assert!(!driver.owes_spaces());
        // Another Space can still show one of the copies, so the watch goes on, and a Space without one costs no job.
        assert!(driver.watches_spaces());
        assert!(driver.space_opened("", || false).is_none());
    }

    #[test]
    fn records_that_remain_after_a_set_are_not_reported_as_a_picture_left_behind() {
        let set = Finished {
            owed_spaces: true,
            ..finished(1, Vec::new())
        };
        assert!(!set.not_back_everywhere(), "the normal state while a picture is set");
        assert!(
            Finished { restored: true, ..set }.not_back_everywhere(),
            "a Space still waits"
        );
        let done = Finished {
            restored: true,
            ..finished(2, Vec::new())
        };
        assert!(!done.not_back_everywhere());
        let lost = Finished {
            previous_unknown: true,
            ..finished(3, Vec::new())
        };
        assert!(lost.not_back_everywhere());
    }

    #[test]
    fn a_space_that_shows_no_copy_yet_is_looked_at_once_more() {
        let scratch = Scratch::new("looked-again");
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        let mut driver = Driver::new(true);
        two_spaces(&scratch, &mut driver, &mut ops);
        let handed = driver.follow(playing(&scratch, false, Some("B")), "");
        assert!(settle(&mut driver, &mut ops, handed).is_none());

        // macOS still answers for the Space being left: nothing starts, and one more look is asked for.
        assert!(matches!(driver.space_looked("", || false), (None, true)));
        // The later look sees the copy.
        let (handed, again) = driver.space_looked("", || true);
        assert!(handed.is_some() && !again);
        // A copy seen while that job runs waits for it, so there is nothing to look for again.
        assert!(matches!(driver.space_looked("", || true), (None, false)));

        // Where no Space is watched nothing is read.
        let mut idle = Driver::new(true);
        assert!(matches!(
            idle.space_looked("", || panic!("the pictures were read")),
            (None, false)
        ));
    }

    #[test]
    fn a_space_that_took_the_copy_over_is_still_watched_after_the_turn_off() {
        let scratch = Scratch::new("taken-over");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        let mut driver = Driver::new(true);
        let handed = driver.follow(playing(&scratch, true, Some("A")), "");
        assert!(settle(&mut driver, &mut ops, handed).is_none());
        let copy = ops.inner.monitors[0].file.clone();

        // A new Space takes the picture over, and the setting is turned off while that one is open.
        let handed = driver.follow(playing(&scratch, false, Some("A")), "");
        assert!(settle(&mut driver, &mut ops, handed).is_none());
        assert_eq!(records(&scratch), [done_record(0, "m-a", &mine)]);
        assert!(!driver.owes_spaces() && driver.watches_spaces());

        // The first Space is opened again: it still shows the copy.
        ops.inner.monitors[0].file = copy;
        let shown = ops.inner.monitors.clone();
        let handed = driver.space_opened("", || shows_a_copy(&scratch.0, &shown));
        assert!(settle(&mut driver, &mut ops, handed).is_none());
        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);

        // A Space with the user's picture is looked at, and nothing more.
        let shown = ops.inner.monitors.clone();
        assert!(driver.space_opened("", || shows_a_copy(&scratch.0, &shown)).is_none());
    }

    #[test]
    fn a_lost_picture_is_told_once_for_each_time_the_setting_goes_off() {
        let scratch = Scratch::new("told");
        let mut driver = Driver::new(true);
        // Ends the job the driver handed out, which may have lost a picture, and says what is told.
        let ends = |driver: &mut Driver, handed: Option<(u64, Job)>, lost: bool| {
            let (generation, _) = handed.expect("a job");
            let finished = Finished {
                previous_unknown: lost,
                owed_spaces: true,
                ..finished(generation, Vec::new())
            };
            let next = driver.done(&finished, "");
            assert!(next.job.is_none());
            next.tell_previous_unknown
        };
        let on = |theme: Option<&str>| playing(&scratch, true, theme);
        let off = || playing(&scratch, false, Some("A"));

        let handed = driver.follow(on(Some("A")), "");
        assert!(!ends(&mut driver, handed, false));
        // The wallpaper stops while the setting stays on: a restore, but nobody turned anything off.
        let handed = driver.follow(on(None), "");
        assert!(!ends(&mut driver, handed, true), "a stop says nothing");
        let handed = driver.follow(off(), "");
        assert!(ends(&mut driver, handed, true), "the turn off");
        let handed = driver.space_opened("", || true);
        assert!(!ends(&mut driver, handed, true), "said once");

        // On and off again: it is said again, this time by the Space that is opened after the turn off.
        let handed = driver.follow(on(Some("A")), "");
        assert!(!ends(&mut driver, handed, false));
        let handed = driver.follow(off(), "");
        assert!(!ends(&mut driver, handed, false), "nothing lost on the open Space");
        let handed = driver.space_opened("", || true);
        assert!(
            ends(&mut driver, handed, true),
            "the first restore that meets the lost picture"
        );

        // A start that finds the records with the setting off says nothing.
        let mut driver = Driver::new(true);
        driver.records_found();
        let handed = driver.follow(off(), "");
        assert!(!ends(&mut driver, handed, true), "a start");
    }

    #[test]
    fn spaces_are_watched_only_while_one_is_owed() {
        let scratch = Scratch::new("watched");
        let owed = |generation, owed_spaces| Finished {
            owed_spaces,
            ..finished(generation, Vec::new())
        };
        let mut driver = Driver::new(true);
        assert!(!driver.watches_spaces() && driver.space_opened("", || true).is_none());

        // While the thumbnails are on show nothing is watched, whatever is recorded.
        let (apply, _) = driver.follow(playing(&scratch, true, Some("A")), "").expect("an apply");
        driver.done(&owed(apply, true), "");
        assert!(!driver.watches_spaces());

        // Off: watched from the start of the restore on, and a Space opened while it runs is looked at after it.
        let (restore, _) = driver
            .follow(playing(&scratch, false, Some("A")), "")
            .expect("a restore");
        assert!(driver.watches_spaces());
        assert!(driver.space_opened("", || true).is_none(), "a job runs");
        let (again, job) = driver.done(&owed(restore, true), "").job.expect("the Space's restore");
        assert!(job.restore && job.apply.is_none() && !job.live);
        assert!(driver.done(&owed(again, false), "").job.is_none(), "once");
        assert!(!driver.watches_spaces() && driver.space_opened("", || true).is_none());

        // A wallpaper that stops while the setting is on is watched too.
        let (apply, _) = driver.follow(playing(&scratch, true, Some("A")), "").expect("an apply");
        driver.done(&owed(apply, true), "");
        let (stop, _) = driver.follow(playing(&scratch, true, None), "").expect("a restore");
        driver.done(&owed(stop, true), "");
        assert!(driver.watches_spaces());

        // A job that finished a record leaves its copy behind, so the Spaces stay watched for the rest of the run.
        let (apply, _) = driver.follow(playing(&scratch, true, Some("A")), "").expect("an apply");
        driver.done(&owed(apply, false), "");
        let (restore, _) = driver
            .follow(playing(&scratch, false, Some("A")), "")
            .expect("a restore");
        let finished = Finished {
            copies_left: true,
            ..owed(restore, false)
        };
        driver.done(&finished, "");
        assert!(!driver.owes_spaces() && driver.watches_spaces());

        // An OS that cannot set the picture watches nothing.
        let mut unable = Driver::new(false);
        unable.records_found();
        assert!(unable.follow(playing(&scratch, false, None), "").is_none());
        assert!(!unable.watches_spaces());
    }

    #[test]
    fn a_space_with_the_users_new_picture_is_left_alone() {
        let scratch = Scratch::new("new-picture");
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        let mut driver = Driver::new(true);
        two_spaces(&scratch, &mut driver, &mut ops);
        let handed = driver.follow(playing(&scratch, false, Some("B")), "");
        assert!(settle(&mut driver, &mut ops, handed).is_none());

        // Before Sucrose sees the first Space again, the user chose another picture there.
        let chosen = PathBuf::from(picture_file(&scratch.0.join("chosen.png")));
        ops.inner.monitors[0].file = chosen.clone();
        log.borrow_mut().clear();
        let handed = driver.space_opened("", || true);
        assert!(settle(&mut driver, &mut ops, handed).is_none());

        assert_eq!(ops.inner.pictures(), [chosen]);
        assert_eq!(writes(&log), Vec::<String>::new());
        assert!(
            records(&scratch).iter().any(|kept| *kept == record(0, "m-a", &mine)),
            "it waits"
        );
        assert!(driver.watches_spaces());
    }

    #[test]
    fn a_space_that_opens_while_the_setting_is_on_changes_nothing() {
        let scratch = Scratch::new("setting-on");
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        let mut driver = Driver::new(true);
        let first_space = two_spaces(&scratch, &mut driver, &mut ops);

        ops.inner.monitors[0].file = first_space.clone();
        log.borrow_mut().clear();

        assert!(driver.space_opened("", || true).is_none());
        assert!(!driver.watches_spaces());
        assert!(driver.follow(playing(&scratch, true, Some("B")), "").is_none());
        assert_eq!(ops.inner.pictures(), [first_space]);
        assert_eq!(writes(&log), Vec::<String>::new());
        assert_eq!(records(&scratch).len(), 2);
    }

    #[test]
    fn a_start_with_open_records_and_the_setting_off_restores() {
        let scratch = Scratch::new("start");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        let mine = picture_file(&scratch.0.join("mine.png"));
        let log = new_log();
        let mut ops = spaced(&scratch, &log, &[("m-a", &mine)]);
        assert!(!records_left(&scratch.0));
        // An earlier run set the picture and was killed; its copy is still on show.
        run(
            &mut ops,
            &apply_job(&scratch, DisplayScreenType::PerDisplay, &["m-a"], "A"),
        );
        assert!(records_left(&scratch.0));
        let off = || playing(&scratch, false, None);
        assert!(Driver::new(true).follow(off(), "").is_none(), "a start that found none");

        let mut driver = Driver::new(true);
        driver.records_found();
        let handed = driver.follow(off(), "");
        assert!(driver.watches_spaces());
        assert!(settle(&mut driver, &mut ops, handed).is_none());

        assert_eq!(ops.inner.pictures(), [PathBuf::from(&mine)]);
        assert!(!records_left(&scratch.0));
        assert!(!driver.owes_spaces() && driver.watches_spaces());
    }
}

//! The Windows desktop picture and slideshow rows (DESK-09, 05-12).
//!
//! The rules are pure and tested without a desktop: which monitor gets which file ([plan]), when the picture the user had
//! is saved ([should_save_previous]), how a thumbnail becomes a file the OS can set ([thumbnail_file], [wallpaper_file]),
//! and the order of an apply ([apply_background]), a restore ([restore_background]) and the slideshow rule
//! ([slideshow_rule], [slideshow_toggle]). They talk to the OS through [OsWallpaperOps], whose system implementation
//! calls the `Platform` methods; the tests use a fake that records the calls, because no test may write the
//! maintainer's desktop picture or slideshow.
//!
//! [Driver] is the service's side: it compares what the settings and the placed wallpapers ask for with what was started
//! last, runs one job at a time on a short-lived worker (COM and image decoding never run on the service loop, D-012) and
//! keeps a newer request from being overwritten by the result of an older one. Nothing is written while Background Image
//! is off and no slideshow is active.

use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Path, PathBuf},
    thread,
    time::SystemTime,
};

use sucrose_core::{settings::DisplayScreenType, theme};
use sucrose_ipc::portal::{PortalEvent, SettingChange};
use sucrose_platform::{OsWallpaper, Platform};

use crate::settings_host::SettingsHost;

/// The folder of the Cache the converted thumbnails go to (`Cache/Wallpaper/<theme folder>.png`): never the library.
pub const CACHE_FOLDER: &str = "Wallpaper";

/// The pictures the OS takes as they are; every other thumbnail type is converted to PNG first.
const NATIVE: [&str; 4] = ["png", "jpg", "jpeg", "bmp"];

/// The picture types a saved path may name when it is restored.
const IMAGE_TYPES: [&str; 8] = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"];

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
}

/// [OsWallpaperOps] over the platform of the running OS.
pub struct SystemOps(Box<dyn Platform>);

impl SystemOps {
    /// The operations of the running OS.
    pub fn new() -> Self {
        Self(sucrose_platform::current())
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

/// Whether the picture the OS shows now is the user's own and so is saved before Sucrose changes it: not when it is empty,
/// and not when it lies under the library or under Sucrose's cache, where it can only be a thumbnail Sucrose set (a second
/// Use never stores the first thumbnail as the user's picture, DESK-09).
pub fn should_save_previous(path: &Path, library: &Path, cache: &Path) -> bool {
    !path.as_os_str().is_empty() && !lies_under(path, library) && !lies_under(path, cache)
}

/// Whether the folder name is one name inside the library (no separator, no `..`).
fn single_name(folder: &str) -> bool {
    let mut parts = Path::new(folder).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) && !folder.contains(['/', '\\'])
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

/// The file the OS sets for `thumbnail`: a PNG, JPEG or bitmap as it is; anything else (a WebP, a GIF) decoded and
/// written as `<cache>/Wallpaper/<theme folder>.png`, so nothing is ever written into the library (05-RESEARCH
/// Pitfall 12). A converted file that is newer than its source is used again.
///
/// # Errors
/// When the picture cannot be decoded within the limits or the PNG cannot be written.
pub fn wallpaper_file(thumbnail: &Path, cache: &Path) -> Result<PathBuf, OsWallpaperError> {
    if has_extension(thumbnail, &NATIVE) {
        return Ok(thumbnail.to_path_buf());
    }
    let folder = thumbnail
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .ok_or_else(|| OsWallpaperError::new("the thumbnail has no theme folder"))?;
    let target_dir = cache.join(CACHE_FOLDER);
    let target = target_dir.join(format!("{folder}.png"));
    let modified = |path: &Path| fs::metadata(path).and_then(|meta| meta.modified()).ok();
    if let (Some(done), Some(source)) = (modified(&target), modified(thumbnail))
        && done >= source
        && done > SystemTime::UNIX_EPOCH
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
    let partial = target_dir.join(format!("{folder}.png.part"));
    decoded
        .save_with_format(&partial, image::ImageFormat::Png)
        .map_err(|_| OsWallpaperError::new("the converted picture cannot be written"))?;
    fs::rename(&partial, &target).map_err(|_| {
        let _ = fs::remove_file(&partial);
        OsWallpaperError::new("the converted picture cannot be written")
    })?;
    Ok(target)
}

/// What an apply needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundRequest {
    /// The library folder.
    pub library: PathBuf,
    /// Sucrose's cache folder.
    pub cache: PathBuf,
    /// The display mode.
    pub mode: DisplayScreenType,
    /// The monitors that play.
    pub targets: Vec<PlanTarget>,
    /// `Engine.DisableSlideshow`: the slideshow is turned off before the pictures are set.
    pub disable_slideshow: bool,
    /// `Engine.BackgroundImagePath` as stored now.
    pub saved: String,
}

/// Sets the Windows picture from the themes' thumbnails. In this order, and the first step that fails ends it: every
/// thumbnail is resolved and checked (the file exists, a WebP decodes and its PNG is written to the Cache) with no OS or
/// settings write; the shell's monitors and their pictures are read; the picture the user has is saved through `save`
/// once, when it is theirs; the slideshow is turned off when asked; then each planned monitor is set in the shell's index
/// order. A missing thumbnail therefore changes nothing, and neither does a shell that cannot be read: nothing is
/// written before the picture it would replace is known. Returns how many monitors (or the single "all monitors"
/// entry) were set.
///
/// # Errors
/// The reason the picture could not be set; it never names a path.
pub fn apply_background(
    ops: &mut dyn OsWallpaperOps,
    request: &BackgroundRequest,
    save: &mut dyn FnMut(&str) -> Result<(), OsWallpaperError>,
) -> Result<usize, OsWallpaperError> {
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for target in &request.targets {
        if files.contains_key(&target.theme) {
            continue;
        }
        let thumbnail = thumbnail_file(&request.library, &target.theme)?;
        files.insert(target.theme.clone(), wallpaper_file(&thumbnail, &request.cache)?);
    }
    let monitors = ops.monitors()?;
    let paths: Vec<String> = monitors.iter().map(|monitor| monitor.monitor_path.clone()).collect();
    let planned = plan(&Inputs {
        mode: request.mode,
        targets: &request.targets,
        os_monitors: &paths,
        files: &files,
    });
    if planned.is_empty() {
        tracing::info!("os wallpaper skipped reason=\"no monitor to set\"");
        return Ok(0);
    }
    if let Some(current) = monitors
        .iter()
        .map(|monitor| monitor.file.as_path())
        .find(|file| !file.as_os_str().is_empty())
        && should_save_previous(current, &request.library, &request.cache)
        && current.to_string_lossy() != request.saved
    {
        save(&current.to_string_lossy())?;
    }
    if request.disable_slideshow {
        ops.disable_slideshow()?;
    }
    for (index, (monitor, file)) in planned.iter().enumerate() {
        ops.set_wallpaper(monitor.as_deref(), file)?;
        match monitor {
            Some(_) => tracing::info!(monitor = index, "os wallpaper set"),
            None => tracing::info!(monitor = "all", "os wallpaper set"),
        }
    }
    Ok(planned.len())
}

/// Puts the picture saved in `Engine.BackgroundImagePath` back on every monitor (the legacy `ResetDefault`), only when it
/// names an existing image file; a saved path that is empty, missing or not an image sets nothing. Returns whether a
/// picture was restored.
///
/// # Errors
/// When the OS refuses the picture.
pub fn restore_background(ops: &mut dyn OsWallpaperOps, saved: &str) -> Result<bool, OsWallpaperError> {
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
    ops.set_wallpaper(None, path)?;
    tracing::info!("os wallpaper restored");
    Ok(true)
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

/// One run of the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Put the saved picture back (Background Image went off).
    pub restore: bool,
    /// Set the pictures (Background Image is on and a wallpaper is placed).
    pub apply: Option<BackgroundRequest>,
    /// Apply the slideshow rule (Windows Slideshow is on and a wallpaper is placed).
    pub live: bool,
    /// `Engine.BackgroundImagePath` as stored when the job starts.
    pub saved: String,
}

/// Runs a job: the restore first, then the apply, then the slideshow rule. Returns why the apply failed, if it did; a
/// restore or a slideshow failure is logged and changes no setting.
pub fn run_job(
    ops: &mut dyn OsWallpaperOps,
    job: &Job,
    save: &mut dyn FnMut(&str) -> Result<(), OsWallpaperError>,
) -> Option<OsWallpaperError> {
    if job.restore
        && let Err(error) = restore_background(ops, &job.saved)
    {
        tracing::warn!(%error, "os wallpaper restore failed");
    }
    let mut failure = None;
    if let Some(request) = &job.apply {
        let request = BackgroundRequest {
            saved: job.saved.clone(),
            ..request.clone()
        };
        if let Err(error) = apply_background(ops, &request, save) {
            tracing::warn!(%error, "os wallpaper failed");
            failure = Some(error);
        }
    }
    if job.live
        && let Err(error) = slideshow_rule(ops)
    {
        tracing::warn!(%error, "os slideshow disable failed");
    }
    failure
}

/// What the worker reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// The generation of the job that ended.
    pub generation: u64,
    /// Why the apply failed, if it did.
    pub failed: Option<String>,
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
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_job(&mut SystemOps::new(), &job, &mut save).map(|error| error.to_string())
        }))
        .unwrap_or_else(|_| {
            tracing::error!("the OS wallpaper worker panicked");
            job.apply.as_ref().map(|_| "the worker panicked".to_owned())
        });
        deliver(Finished { generation, failed });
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

/// What the service remembers between two looks at the OS picture.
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
}

/// What the end of a job leaves to do.
#[derive(Debug, PartialEq, Eq)]
pub struct Next {
    /// The job that waited and starts now.
    pub job: Option<(u64, Job)>,
    /// Background Image is to be turned off (the apply failed and nothing newer was asked).
    pub turn_off: bool,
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
        }
    }

    /// Looks at what is wanted now. Returns the job to start now: none when nothing changed since the last look, when
    /// nothing is asked (Background Image off with no earlier on, no slideshow rule), or when a job runs (the job
    /// waits, and a newer one replaces it). Background Image going off after it was on restores the saved picture.
    pub fn follow(&mut self, wanted: Wanted, saved: &str) -> Option<(u64, Job)> {
        if !self.capable || self.last.as_ref() == Some(&wanted) {
            return None;
        }
        let was_on = self.last.as_ref().is_some_and(|last| last.background);
        let placed = !wanted.targets.is_empty();
        let mut job = Job {
            restore: was_on && !wanted.background,
            apply: (wanted.background && placed).then(|| BackgroundRequest {
                library: wanted.library.clone(),
                cache: wanted.cache.clone(),
                mode: wanted.mode,
                targets: wanted.targets.clone(),
                disable_slideshow: wanted.disable_slideshow,
                saved: String::new(),
            }),
            live: wanted.live && placed,
            saved: saved.to_owned(),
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

    fn start(&mut self, job: Job) -> (u64, Job) {
        self.generation += 1;
        self.running = Some(self.generation);
        (self.generation, job)
    }

    /// A job ended. A failed apply turns Background Image off only when it still is what was asked: a result that comes
    /// after a newer request (a job waiting, or the setting changed meanwhile) changes nothing (05-08 review N-1). The
    /// job that waited starts now, with `saved` as stored now.
    pub fn done(&mut self, finished: &Finished, saved: &str) -> Next {
        if self.running != Some(finished.generation) {
            tracing::debug!(generation = finished.generation, "a result of an older job was ignored");
            return Next {
                job: None,
                turn_off: false,
            };
        }
        self.running = None;
        let waiting = self.pending.take();
        let still_asked =
            finished.failed.is_some() && waiting.is_none() && self.last.as_ref().is_some_and(|last| last.background);
        if still_asked && let Some(last) = self.last.as_mut() {
            // The setting goes off and nothing is put back: the failure must not rewrite the picture it left alone.
            last.background = false;
        } else if let Some(reason) = &finished.failed {
            tracing::info!(%reason, "a failed apply of an older request was ignored");
        }
        let job = waiting.map(|mut job| {
            job.saved = saved.to_owned();
            self.start(job)
        });
        Next {
            job,
            turn_off: still_asked,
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

    struct Fake {
        log: Log,
        monitors: Vec<OsWallpaper>,
        /// The shell cannot be read.
        unreadable: bool,
        slideshow: Option<bool>,
        disable: Result<bool, OsWallpaperError>,
        fail_set_at: Option<usize>,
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
                    })
                    .collect(),
                unreadable: false,
                slideshow: Some(false),
                disable: Ok(true),
                fail_set_at: None,
                sets: 0,
            }
        }
    }

    impl OsWallpaperOps for Fake {
        fn monitors(&mut self) -> Result<Vec<OsWallpaper>, OsWallpaperError> {
            self.log.borrow_mut().push("monitors".to_owned());
            if self.unreadable {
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

        fn set_wallpaper(&mut self, monitor: Option<&str>, _file: &Path) -> Result<(), OsWallpaperError> {
            let index = self.sets;
            self.sets += 1;
            self.log.borrow_mut().push(format!("set {}", monitor.unwrap_or("all")));
            if self.fail_set_at == Some(index) {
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

    fn request(scratch: &Scratch, mode: DisplayScreenType, targets: Vec<PlanTarget>) -> BackgroundRequest {
        BackgroundRequest {
            library: scratch.library(),
            cache: scratch.cache(),
            mode,
            targets,
            disable_slideshow: false,
            saved: String::new(),
        }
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
        let library = Path::new(r"H:\Sucrose");
        let cache = Path::new(r"C:\Users\x\AppData\Roaming\Sucrose\Cache");
        assert!(should_save_previous(Path::new(r"C:\Pictures\mine.jpg"), library, cache));
        assert!(!should_save_previous(Path::new(""), library, cache));
        assert!(!should_save_previous(
            Path::new(r"H:\Sucrose\Theme\thumb.png"),
            library,
            cache
        ));
        assert!(!should_save_previous(
            Path::new(r"h:/sucrose/Theme/thumb.png"),
            library,
            cache
        ));
        assert!(!should_save_previous(
            Path::new(r"C:\Users\x\AppData\Roaming\Sucrose\Cache\Wallpaper\Theme.png"),
            library,
            cache
        ));
        // A folder that only starts with the same letters is not under the library.
        assert!(should_save_previous(
            Path::new(r"H:\Sucrose-Pictures\a.png"),
            library,
            cache
        ));
        // An empty library or cache names nothing.
        assert!(should_save_previous(
            Path::new(r"C:\a.png"),
            Path::new(""),
            Path::new("")
        ));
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

        let file = wallpaper_file(&thumbnail, &scratch.cache()).expect("the converted picture");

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
            wallpaper_file(Path::new("a/b.PNG"), &scratch.cache()).expect("png"),
            PathBuf::from("a/b.PNG")
        );
        assert_eq!(
            wallpaper_file(Path::new("a/b.jpg"), &scratch.cache()).expect("jpg"),
            PathBuf::from("a/b.jpg")
        );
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

        assert_eq!(set, 2);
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
    fn a_shell_that_cannot_be_read_changes_nothing() {
        let scratch = Scratch::new("unreadable");
        theme_folder(&scratch.library(), "A", "thumb.png", Some(image::ImageFormat::Png));
        // Every monitor in Duplicate and Span, one monitor in Per display: the picture that would be replaced is not
        // known, so nothing is saved and nothing is written, and the apply fails (it is not "no monitor to set").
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

            assert!(result.is_err(), "{mode:?}");
            assert_eq!(*log.borrow(), vec!["monitors"], "{mode:?}");
            assert_eq!(saves, 0, "{mode:?}");
        }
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

        assert_eq!(set, 1);
        assert_eq!(*log.borrow(), vec!["monitors", "save", "set all"]);
    }

    #[test]
    fn a_missing_saved_picture_is_not_restored() {
        let scratch = Scratch::new("restore");
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", "x")]);
        // Nothing saved, a path that does not exist, a file that is not an image: no platform call.
        assert_eq!(restore_background(&mut ops, ""), Ok(false));
        assert_eq!(restore_background(&mut ops, "   "), Ok(false));
        assert_eq!(
            restore_background(&mut ops, &scratch.0.join("gone.png").to_string_lossy()),
            Ok(false)
        );
        let text = scratch.0.join("notes.txt");
        fs::write(&text, "x").expect("a text file");
        assert_eq!(restore_background(&mut ops, &text.to_string_lossy()), Ok(false));
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        // An existing image goes to every monitor.
        let picture = scratch.0.join("mine.png");
        image::RgbImage::new(1, 1).save(&picture).expect("a picture");
        assert_eq!(restore_background(&mut ops, &picture.to_string_lossy()), Ok(true));
        assert_eq!(*log.borrow(), vec!["set all"]);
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
        };

        let failure = run_job(&mut ops, &job, &mut |_| Ok(()));
        let events = background_failed(&mut host);

        assert!(failure.is_some());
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
        let picture = scratch.0.join("mine.png");
        image::RgbImage::new(1, 1).save(&picture).expect("a picture");
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", r"C:\Pictures\mine.jpg")]);
        ops.slideshow = Some(true);
        let job = Job {
            restore: true,
            apply: Some(request(
                &scratch,
                DisplayScreenType::SameDuplicate,
                vec![target(Some("m-a"), "A")],
            )),
            live: true,
            saved: picture.to_string_lossy().into_owned(),
        };

        assert!(run_job(&mut ops, &job, &mut |_| Ok(())).is_none());

        assert_eq!(
            *log.borrow(),
            vec![
                "set all",
                "monitors",
                "set all",
                "slideshow_active",
                "disable_slideshow"
            ]
        );
    }

    /// The settings and wallpapers of a service that asks for nothing: Background Image and Windows Slideshow off.
    fn quiet(targets: Vec<PlanTarget>) -> Wanted {
        Wanted {
            background: false,
            disable_slideshow: false,
            live: false,
            mode: DisplayScreenType::PerDisplay,
            targets,
            library: PathBuf::from("lib"),
            cache: PathBuf::from("cache"),
        }
    }

    #[test]
    fn a_service_on_default_settings_writes_nothing_to_the_windows_picture() {
        let mut driver = Driver::new(true);
        // Start, a wallpaper placed, a monitor change: with both rows off no job is ever handed out.
        assert!(driver.follow(quiet(Vec::new()), "").is_none());
        assert!(driver.follow(quiet(vec![target(Some("m-a"), "A")]), "").is_none());
        assert!(
            driver
                .follow(quiet(vec![target(Some("m-a"), "A"), target(Some("m-b"), "A")]), "")
                .is_none()
        );
        // And a job that has nothing asked runs no OS call.
        let log = new_log();
        let mut ops = Fake::new(&log, &[("m-a", "x")]);
        let nothing = Job {
            restore: false,
            apply: None,
            live: false,
            saved: String::new(),
        };
        assert!(run_job(&mut ops, &nothing, &mut |_| Ok(())).is_none());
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
        assert_eq!(
            driver
                .done(
                    &Finished {
                        generation: first,
                        failed: None
                    },
                    ""
                )
                .job,
            None
        );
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

        let next = driver.done(
            &Finished {
                generation: first,
                failed: None,
            },
            "saved",
        );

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
            .done(
                &Finished {
                    generation: first,
                    failed: None,
                },
                "kept",
            )
            .job
            .expect("the waiting job");

        assert!(job.restore, "the restore survived");
        assert!(job.live);
    }

    #[test]
    fn a_failed_apply_turns_the_setting_off_only_when_nothing_newer_was_asked_and_never_restores() {
        let placed = vec![target(Some("m-a"), "A")];
        let failed = |generation| Finished {
            generation,
            failed: Some("no thumbnail".to_owned()),
        };
        // Nothing newer: the setting goes off, and the next look at the stored off value starts no restore.
        let mut driver = Driver::new(true);
        let (generation, _) = driver
            .follow(asking(true, false, placed.clone()), "")
            .expect("an apply");
        let next = driver.done(&failed(generation), "");
        assert!(next.turn_off && next.job.is_none());
        assert!(
            driver.follow(asking(false, false, placed.clone()), "kept").is_none(),
            "no restore after a failure"
        );
        // A newer request waits: the failure of the older one changes nothing.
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
        assert!(next.job.is_some());
        // A result of a job that is not the running one is ignored.
        let mut driver = Driver::new(true);
        let (generation, _) = driver.follow(asking(true, false, placed), "").expect("an apply");
        let next = driver.done(&failed(generation + 7), "");
        assert!(!next.turn_off && next.job.is_none());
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
}

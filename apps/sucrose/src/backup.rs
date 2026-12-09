//! Back up, restore and reset the settings (SVC-08, D-28, D-29).
//!
//! A backup is one zip holding `Setting/Sucrose.json` as the file is and the `Properties` folder (the working copies of the theme
//! customizations); no web data and no library. A restore reads the Rust zip or a classic C# backup folder of `*.json` files. Reading
//! and checking ([`read_backup_zip`], [`read_classic_folder`]) runs on the system worker and changes nothing; applying
//! ([`apply_restore`], [`reset_into`]) runs on the service's main loop, the only settings writer (D-032), so no other change can
//! interleave with half of a restore. Restore and reset write only `Setting/Sucrose.json` (with its `.bak`) and the `Properties`
//! folder: they never register or remove a Windows startup entry and start no startup work (a restored `General.RunStartup` is
//! stored and shown until the person changes the Startup row), and they never kill or relaunch a process.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use sucrose_config::{
    migrate::migrate,
    model::{SETTINGS_VERSION, Settings},
    store::{LoadOutcome, SETTINGS_FILE},
};
use sucrose_core::archive::{ExtractCaps, ExtractError, extract_theme};
use sucrose_ipc::portal::SystemFailureView;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{privacy, settings_host::SettingsHost};

/// The name of the settings folder in the data folder and of its place in the backup.
const SETTING_FOLDER: &str = "Setting";

/// The name of the working copies folder in the data folder and of its place in the backup.
const PROPERTIES_FOLDER: &str = "Properties";

/// Where the `Properties` folder of a restore waits before it is swapped in.
const PROPERTIES_NEW: &str = "Properties.restore.tmp";

/// Where the old `Properties` folder waits during the swap, so a failed settings write can put it back.
const PROPERTIES_OLD: &str = "Properties.restore.old";

/// Why a backup was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupFailure {
    /// The destination cannot be written, or the settings file cannot be read.
    Access,
    /// The archive could not be built for another reason (there is no settings file to back up).
    Other,
}

/// Why a restore was refused or failed. A restore that is refused changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreFailure {
    /// The backup's settings file is from a newer build (05-RESEARCH Pitfall 14).
    Newer,
    /// The zip or the folder is not a usable backup: one short sentence for the log and the Portal.
    Unusable(&'static str),
    /// A file or folder of the data folder cannot be written.
    Access,
}

impl RestoreFailure {
    /// What the Portal is told.
    #[must_use]
    pub fn view(&self) -> SystemFailureView {
        match self {
            Self::Newer => SystemFailureView::Newer,
            Self::Unusable(text) => SystemFailureView::Unusable((*text).to_owned()),
            Self::Access => SystemFailureView::Access,
        }
    }

    /// The reason word for the log line `restore refused`; never a path.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::Newer => "newer version",
            Self::Unusable(text) => text,
            Self::Access => "access",
        }
    }
}

/// A backup that was read and checked and waits to be applied. Dropping it removes what it staged under the data folder's `Cache`.
#[derive(Debug)]
pub struct RestoreSet {
    /// The settings of the backup as they are in it (the installation ID is replaced when they are applied).
    settings: Settings,
    /// The staged `Properties` folder of a zip that has one.
    properties: Option<PathBuf>,
    /// The folder the zip was extracted into.
    staging: Option<PathBuf>,
    /// `zip` or `folder`, for the log.
    source: &'static str,
}

impl RestoreSet {
    /// The settings of the backup (tests).
    #[cfg(test)]
    const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Whether the backup carries a `Properties` folder.
    #[must_use]
    pub const fn has_properties(&self) -> bool {
        self.properties.is_some()
    }

    /// `zip` or `folder`: what the set was read from.
    #[must_use]
    pub const fn source(&self) -> &'static str {
        self.source
    }
}

impl Drop for RestoreSet {
    fn drop(&mut self) {
        if let Some(staging) = self.staging.take() {
            let _ = fs::remove_dir_all(staging);
        }
    }
}

/// The path `dest` with `.tmp` appended: where the zip is written before the rename.
fn temporary_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

/// The files of `dir` and of its folders as (path, name inside the backup), in name order. A link is never followed and a `.tmp`
/// file (a write on its way) is left out.
fn collect(dir: &Path, prefix: &str, out: &mut Vec<(PathBuf, String)>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for entry in read.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            folders.push(name);
        } else if kind.is_file() && !name.to_ascii_lowercase().ends_with(".tmp") {
            files.push(name);
        }
    }
    files.sort();
    folders.sort();
    for name in files {
        out.push((dir.join(&name), format!("{prefix}{name}")));
    }
    for name in folders {
        collect(&dir.join(&name), &format!("{prefix}{name}/"), out);
    }
}

fn zip_failure(error: &zip::result::ZipError) -> BackupFailure {
    match error {
        zip::result::ZipError::Io(_) => BackupFailure::Access,
        _ => BackupFailure::Other,
    }
}

/// Writes the zip at `tmp`.
fn build(data_dir: &Path, tmp: &Path) -> Result<(), BackupFailure> {
    let settings_path = data_dir.join(SETTING_FOLDER).join(SETTINGS_FILE);
    let settings = fs::read(&settings_path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            BackupFailure::Other
        } else {
            BackupFailure::Access
        }
    })?;
    let mut entries = Vec::new();
    collect(
        &data_dir.join(PROPERTIES_FOLDER),
        &format!("{PROPERTIES_FOLDER}/"),
        &mut entries,
    );
    let file = File::create(tmp).map_err(|_| BackupFailure::Access)?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer
        .start_file(format!("{SETTING_FOLDER}/{SETTINGS_FILE}"), options)
        .map_err(|error| zip_failure(&error))?;
    io::Write::write_all(&mut writer, &settings).map_err(|_| BackupFailure::Access)?;
    for (path, name) in entries {
        // A file that cannot be opened now (it vanished, or another program holds it) is left out, not a failure.
        let Ok(mut source) = File::open(&path) else {
            tracing::info!(reason = "cannot open", "settings backup skipped a file");
            continue;
        };
        let length = source.metadata().map_or(0, |meta| meta.len());
        let options = options.large_file(length >= u64::from(u32::MAX));
        writer.start_file(name, options).map_err(|error| zip_failure(&error))?;
        io::copy(&mut (&mut source).take(length), &mut writer).map_err(|_| BackupFailure::Access)?;
    }
    let file = writer.finish().map_err(|error| zip_failure(&error))?;
    file.sync_all().map_err(|_| BackupFailure::Access)
}

/// Writes the backup of the data folder `data_dir` at `dest` through `<dest>.tmp` and a rename, so `dest` never holds half a zip and
/// a failure leaves nothing behind. Returns the size of the zip. Logs `settings backed up` or `settings backup failed`, never the path.
///
/// # Errors
///
/// [`BackupFailure`] when the settings file is missing or the destination cannot be written.
pub fn write_backup(data_dir: &Path, dest: &Path) -> Result<u64, BackupFailure> {
    let tmp = temporary_path(dest);
    let result = build(data_dir, &tmp).and_then(|()| fs::rename(&tmp, dest).map_err(|_| BackupFailure::Access));
    match result {
        Ok(()) => {
            let bytes = fs::metadata(dest).map_or(0, |meta| meta.len());
            tracing::info!(bytes, "settings backed up");
            Ok(bytes)
        }
        Err(failure) => {
            let _ = fs::remove_file(&tmp);
            tracing::warn!(?failure, "settings backup failed");
            Err(failure)
        }
    }
}

/// A folder name under `<data_dir>/Cache` that no other run uses.
fn staging_path(data_dir: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    data_dir
        .join("Cache")
        .join(format!("restore-{}-{nanos}", std::process::id()))
}

/// Reads and checks the backup zip `archive`: extracted with the safe-extraction rules of themes (no `..`, drive or rooted names, no
/// links, at most 20,000 entries, 4 GiB and a 1000:1 ratio) into a staging folder under `<data_dir>/Cache`, it must hold a readable
/// `Setting/Sucrose.json` whose `Version` is not newer than [`SETTINGS_VERSION`]. Nothing of the data folder changes.
///
/// # Errors
///
/// [`RestoreFailure`] for anything that is not a usable backup.
pub fn read_backup_zip(archive: &Path, data_dir: &Path) -> Result<RestoreSet, RestoreFailure> {
    let cache = data_dir.join("Cache");
    fs::create_dir_all(&cache).map_err(|_| RestoreFailure::Access)?;
    let staging = staging_path(data_dir);
    match extract_theme(archive, &staging, &ExtractCaps::DEFAULT) {
        Ok(_) => {}
        Err(ExtractError::Refused(_)) => {
            return Err(RestoreFailure::Unusable("The backup has an entry that is not allowed."));
        }
        Err(ExtractError::Archive) => return Err(RestoreFailure::Unusable("The file is not a readable zip.")),
        Err(_) => return Err(RestoreFailure::Access),
    }
    // From here on the set owns the staging folder and removes it when it is dropped, whatever the check says.
    let mut set = RestoreSet {
        settings: Settings::default(),
        properties: None,
        staging: Some(staging.clone()),
        source: "zip",
    };
    let bytes = fs::read(staging.join(SETTING_FOLDER).join(SETTINGS_FILE))
        .map_err(|_| RestoreFailure::Unusable("The backup has no settings file."))?;
    let settings = Settings::from_slice(&bytes)
        .map_err(|_| RestoreFailure::Unusable("The settings file of the backup cannot be read."))?;
    if settings.version > SETTINGS_VERSION {
        return Err(RestoreFailure::Newer);
    }
    set.settings = settings;
    let properties = staging.join(PROPERTIES_FOLDER);
    set.properties = properties.is_dir().then_some(properties);
    Ok(set)
}

/// Reads a classic C# backup folder of `*.json` files: at least one is needed, and `sucrose_config::migrate::migrate` converts them
/// with the data folder `data_dir` as the legacy root, so a classic `Library.json` without a `Location` keeps the current default
/// library and no library location is derived from the backup folder.
///
/// # Errors
///
/// [`RestoreFailure::Unusable`] for a folder that is missing or holds no `*.json` file.
pub fn read_classic_folder(folder: &Path, data_dir: &Path) -> Result<RestoreSet, RestoreFailure> {
    let Ok(read) = fs::read_dir(folder) else {
        return Err(RestoreFailure::Unusable("The folder cannot be read."));
    };
    let has_json = read.flatten().any(|entry| {
        entry.file_type().is_ok_and(|kind| kind.is_file())
            && Path::new(&entry.file_name())
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    });
    if !has_json {
        return Err(RestoreFailure::Unusable("The folder has no settings files."));
    }
    Ok(RestoreSet {
        settings: migrate(folder, data_dir),
        properties: None,
        staging: None,
        source: "folder",
    })
}

/// The settings a restore stores: the backup's, with the installation ID of `current` kept (planner proposal P3) and the backup's
/// consent answer taken (a classic folder has none, so the answer is open and the consent window asks again). An ID that is missing
/// is made.
#[must_use]
pub fn restored_settings(mut restored: Settings, current: &Settings) -> Settings {
    restored
        .general
        .installation_id
        .clone_from(&current.general.installation_id);
    // Loaded, never Migrated: a classic restore stays unanswered.
    privacy::settle_at_start(&mut restored, LoadOutcome::Loaded);
    restored
}

/// The settings a reset stores: the legacy defaults, the installation ID of `current` kept and the consent answer cleared.
#[must_use]
pub fn reset_settings(current: &Settings) -> Settings {
    restored_settings(Settings::default(), current)
}

/// A folder swap that can be put back.
struct Swap {
    live: PathBuf,
    old: PathBuf,
    /// Whether the folder that was live was moved to `old`.
    moved_old: bool,
}

impl Swap {
    /// Puts `staged` in place of the `Properties` folder of `data_dir`; the old folder waits as `Properties.restore.old`.
    fn begin(data_dir: &Path, staged: &Path) -> io::Result<Self> {
        let live = data_dir.join(PROPERTIES_FOLDER);
        let old = data_dir.join(PROPERTIES_OLD);
        let new = data_dir.join(PROPERTIES_NEW);
        // What an earlier restore that was killed left behind.
        let _ = fs::remove_dir_all(&new);
        let _ = fs::remove_dir_all(&old);
        fs::rename(staged, &new)?;
        let moved_old = if live.exists() {
            if let Err(error) = fs::rename(&live, &old) {
                let _ = fs::remove_dir_all(&new);
                return Err(error);
            }
            true
        } else {
            false
        };
        if let Err(error) = fs::rename(&new, &live) {
            if moved_old {
                let _ = fs::rename(&old, &live);
            }
            let _ = fs::remove_dir_all(&new);
            return Err(error);
        }
        Ok(Self { live, old, moved_old })
    }

    /// The settings were stored: the old folder is not needed any more.
    fn finish(self) {
        let _ = fs::remove_dir_all(&self.old);
    }

    /// The settings could not be stored: the old folder is back.
    fn roll_back(self) {
        let _ = fs::remove_dir_all(&self.live);
        if self.moved_old {
            let _ = fs::rename(&self.old, &self.live);
        }
    }
}

/// Applies `set`: the `Properties` folder of the backup (when it has one) replaces the current one, then `write` stores the settings of
/// the backup; when `write` fails the old folder is put back, so a failure leaves both as they were. A backup without a `Properties`
/// folder leaves the current one as it is.
///
/// # Errors
///
/// [`RestoreFailure::Access`] when the folder cannot be swapped or the settings cannot be stored.
pub fn apply_restore(
    mut set: RestoreSet,
    data_dir: &Path,
    write: impl FnOnce(Settings) -> Result<(), String>,
) -> Result<(), RestoreFailure> {
    let swap = match set.properties.take() {
        Some(staged) => Some(Swap::begin(data_dir, &staged).map_err(|_| RestoreFailure::Access)?),
        None => None,
    };
    match write(set.settings.clone()) {
        Ok(()) => {
            if let Some(swap) = swap {
                swap.finish();
            }
            Ok(())
        }
        Err(_) => {
            if let Some(swap) = swap {
                swap.roll_back();
            }
            Err(RestoreFailure::Access)
        }
    }
}

/// Applies `set` through the settings host: the settings are replaced (the previous file stays as `Sucrose.json.bak`), the current
/// installation ID is kept and the backup's consent answer is taken.
///
/// # Errors
///
/// See [`apply_restore`].
pub fn restore_into(host: &mut SettingsHost, set: RestoreSet, data_dir: &Path) -> Result<(), RestoreFailure> {
    apply_restore(set, data_dir, |backup| {
        host.update(move |current| {
            let next = restored_settings(backup, current);
            *current = next;
        })
    })
}

/// Resets the settings through the settings host: the legacy defaults, the installation ID kept, the consent answer cleared, the
/// previous file kept as `Sucrose.json.bak`. Both files exist afterwards, so the store never migrates the C# settings again (D-29).
///
/// # Errors
///
/// The sentence of the failed save.
pub fn reset_into(host: &mut SettingsHost) -> Result<(), String> {
    host.update(|current| {
        let next = reset_settings(current);
        *current = next;
    })
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write as _,
        sync::atomic::{AtomicU32, Ordering},
    };

    use sucrose_config::store::BACKUP_FILE;

    use super::*;

    /// A per-process scratch data folder that is removed when it is dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "sucrose-backup-{}-{}-{name}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("a scratch folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A data folder whose settings file holds `settings` and whose `Properties` folder holds `properties` (name, text).
    fn data_folder(scratch: &Scratch, settings: &Settings, properties: &[(&str, &str)]) -> PathBuf {
        let data = scratch.path().join("data");
        fs::create_dir_all(data.join(SETTING_FOLDER)).expect("a folder");
        fs::write(
            data.join(SETTING_FOLDER).join(SETTINGS_FILE),
            settings.to_bytes().expect("encode"),
        )
        .expect("the settings file");
        if !properties.is_empty() {
            fs::create_dir_all(data.join(PROPERTIES_FOLDER)).expect("a folder");
        }
        for (name, text) in properties {
            fs::write(data.join(PROPERTIES_FOLDER).join(name), text).expect("a property file");
        }
        data
    }

    fn id(text: &str) -> String {
        text.to_owned()
    }

    fn settings_with(id_text: &str, answered: bool, culture: &str) -> Settings {
        let mut settings = Settings::default();
        settings.general.installation_id = id(id_text);
        settings.general.consent_answered = answered;
        settings.general.culture = Some(culture.to_owned());
        settings
    }

    const ID_A: &str = "11111111-1111-4111-8111-111111111111";
    const ID_B: &str = "22222222-2222-4222-8222-222222222222";

    fn zip_of(path: &Path, entries: &[(&str, &[u8])]) {
        let mut writer = ZipWriter::new(File::create(path).expect("a zip file"));
        for (name, bytes) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("an entry");
            writer.write_all(bytes).expect("entry bytes");
        }
        writer.finish().expect("the zip ends");
    }

    fn names_of(zip_path: &Path) -> Vec<String> {
        let archive = zip::ZipArchive::new(File::open(zip_path).expect("the zip opens")).expect("a zip");
        archive
            .file_names()
            .filter_map(Result::ok)
            .map(|name| name.into_owned())
            .collect()
    }

    #[test]
    fn a_backup_holds_sucrose_json_and_the_properties_folder() {
        let scratch = Scratch::new("holds");
        let settings = settings_with(ID_A, true, "de");
        let data = data_folder(&scratch, &settings, &[("ThemeA", "{}"), ("pending.tmp", "x")]);
        fs::create_dir_all(data.join("Library").join("x")).expect("a library folder");
        fs::create_dir_all(data.join("Web")).expect("a web folder");
        fs::write(data.join("Library").join("x").join("a.txt"), "a").expect("a library file");
        let dest = scratch.path().join("backup.zip");

        let bytes = write_backup(&data, &dest).expect("the backup is written");

        assert_eq!(bytes, fs::metadata(&dest).expect("the zip exists").len());
        let mut names = names_of(&dest);
        names.sort();
        assert_eq!(names, ["Properties/ThemeA", "Setting/Sucrose.json"]);
        assert!(!temporary_path(&dest).exists());
        // The settings file is in the zip as it is on disk.
        let mut archive = zip::ZipArchive::new(File::open(&dest).expect("opens")).expect("a zip");
        let mut text = Vec::new();
        archive
            .by_name("Setting/Sucrose.json")
            .expect("the entry")
            .read_to_end(&mut text)
            .expect("read");
        assert_eq!(
            text,
            fs::read(data.join(SETTING_FOLDER).join(SETTINGS_FILE)).expect("the file")
        );
    }

    #[test]
    fn a_backup_zip_with_a_newer_version_is_refused() {
        let scratch = Scratch::new("newer");
        let data = scratch.path().join("data");
        let zip = scratch.path().join("newer.zip");
        let newer = format!("{{\"Version\": {}}}", SETTINGS_VERSION + 1);
        zip_of(&zip, &[("Setting/Sucrose.json", newer.as_bytes())]);

        let refused = read_backup_zip(&zip, &data).expect_err("a newer backup is refused");

        assert_eq!(refused, RestoreFailure::Newer);
        assert_eq!(refused.view(), SystemFailureView::Newer);
        let left: Vec<_> = fs::read_dir(data.join("Cache")).expect("the cache").flatten().collect();
        assert!(left.is_empty(), "nothing stays staged");
    }

    #[test]
    fn a_zip_without_sucrose_json_or_with_unsafe_entries_is_refused() {
        let scratch = Scratch::new("unsafe");
        let data = scratch.path().join("data");
        type Entries<'a> = Vec<(&'a str, &'a [u8])>;
        let cases: [(&str, Entries<'_>); 4] = [
            ("empty.zip", vec![("Properties/A", b"{}")]),
            ("garbage.zip", vec![("Setting/Sucrose.json", b"not json")]),
            ("dots.zip", vec![("../evil.txt", b"x"), ("Setting/Sucrose.json", b"{}")]),
            ("rooted.zip", vec![("/evil.txt", b"x"), ("Setting/Sucrose.json", b"{}")]),
        ];
        for (name, entries) in &cases {
            let zip = scratch.path().join(name);
            zip_of(&zip, entries);

            let refused = read_backup_zip(&zip, &data).expect_err(name);

            assert!(matches!(refused, RestoreFailure::Unusable(_)), "{name}: {refused:?}");
        }
        let plain = scratch.path().join("plain.txt");
        fs::write(&plain, "not a zip").expect("a file");
        assert!(matches!(
            read_backup_zip(&plain, &data),
            Err(RestoreFailure::Unusable(_))
        ));
        assert!(!scratch.path().join("evil.txt").exists());
        let left: Vec<_> = fs::read_dir(data.join("Cache")).expect("the cache").flatten().collect();
        assert!(left.is_empty(), "nothing stays staged");
    }

    #[test]
    fn a_classic_folder_is_converted_by_the_migration() {
        let scratch = Scratch::new("classic");
        let folder = scratch.path().join("Classic");
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(
            folder.join("General.json"),
            "{\"Properties\": {\"Culture\": \"fr\", \"TelemetryData\": false}}",
        )
        .expect("a file");
        fs::write(
            folder.join("Portal.json"),
            "{\"Properties\": {\"LibraryPagination\": 12}}",
        )
        .expect("a file");
        let data = scratch.path().join("data");

        let set = read_classic_folder(&folder, &data).expect("a classic folder");

        assert_eq!(set.source(), "folder");
        assert!(!set.has_properties());
        assert_eq!(set.settings().general.culture.as_deref(), Some("fr"));
        assert!(!set.settings().general.telemetry_data);
        assert_eq!(set.settings().portal.library_pagination, 12);
        assert!(
            !set.settings().general.consent_answered,
            "a classic folder has no answer"
        );
    }

    #[test]
    fn a_classic_folder_without_json_files_is_refused() {
        let scratch = Scratch::new("nojson");
        let folder = scratch.path().join("Empty");
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(folder.join("notes.txt"), "x").expect("a file");
        let data = scratch.path().join("data");

        assert!(matches!(
            read_classic_folder(&folder, &data),
            Err(RestoreFailure::Unusable(_))
        ));
        assert!(matches!(
            read_classic_folder(&scratch.path().join("missing"), &data),
            Err(RestoreFailure::Unusable(_))
        ));
    }

    #[test]
    fn restore_keeps_the_installation_id_and_takes_the_backups_answer() {
        let current = settings_with(ID_A, false, "en");
        let backup = settings_with(ID_B, true, "de");

        let stored = restored_settings(backup.clone(), &current);

        assert_eq!(stored.general.installation_id, ID_A, "the current ID stays");
        assert!(stored.general.consent_answered, "the backup's answer is taken");
        assert_eq!(stored.general.culture.as_deref(), Some("de"));
        // A classic folder has no answer: it stays open.
        let classic = restored_settings(Settings::default(), &settings_with(ID_A, true, "en"));
        assert!(!classic.general.consent_answered);
        assert_eq!(classic.general.installation_id, ID_A);
        // A current file without an ID gets a new one.
        let fresh = restored_settings(backup, &Settings::default());
        assert!(!fresh.general.installation_id.is_empty());
    }

    #[test]
    fn reset_writes_the_defaults_keeps_the_id_and_the_bak_and_never_migrates_again() {
        let scratch = Scratch::new("reset");
        let setting_dir = scratch.path().join("Setting");
        // C# files that a migration would bring back.
        let classic = scratch.path().join("classic");
        fs::create_dir_all(&classic).expect("a folder");
        fs::write(classic.join("General.json"), "{\"Properties\": {\"Culture\": \"fr\"}}").expect("a file");
        let (mut host, _) = SettingsHost::open(&setting_dir, None);
        host.update(|settings| {
            settings.general.installation_id = id(ID_A);
            settings.general.consent_answered = true;
            settings.general.culture = Some("de".to_owned());
        })
        .expect("saved");

        reset_into(&mut host).expect("the reset is saved");

        let mut expected = Settings::default();
        expected.general.installation_id = id(ID_A);
        assert_eq!(host.settings(), &expected);
        assert!(!host.settings().general.consent_answered, "the answer is cleared");
        assert!(
            setting_dir.join(BACKUP_FILE).exists(),
            "the previous file stays as .bak"
        );
        let kept = Settings::from_slice(&fs::read(setting_dir.join(BACKUP_FILE)).expect("bak")).expect("bak parses");
        assert_eq!(kept.general.culture.as_deref(), Some("de"));
        // Both files exist, so a start does not migrate the C# settings.
        let (store, outcome) =
            sucrose_config::store::Store::open(&setting_dir, Some((&classic, scratch.path()))).expect("opens");
        assert_eq!(outcome, LoadOutcome::Loaded);
        assert_eq!(store.settings().general.culture, None);
        // A second reset leaves the same defaults and a .bak of the first reset.
        reset_into(&mut host).expect("the second reset");
        assert_eq!(host.settings(), &expected);
        let kept = Settings::from_slice(&fs::read(setting_dir.join(BACKUP_FILE)).expect("bak")).expect("bak parses");
        assert_eq!(kept, expected, "the .bak is the first reset");
    }

    #[test]
    fn restoring_the_same_backup_twice_gives_the_same_settings() {
        let scratch = Scratch::new("twice");
        let backup_settings = settings_with(ID_B, true, "de");
        let source = data_folder(&scratch, &backup_settings, &[("ThemeA", "{\"a\":1}")]);
        let zip = scratch.path().join("b.zip");
        write_backup(&source, &zip).expect("the backup");
        let data = scratch.path().join("target-data");
        fs::create_dir_all(&data).expect("a folder");
        let (mut host, _) = SettingsHost::open(&data.join(SETTING_FOLDER), None);
        host.update(|settings| settings.general.installation_id = id(ID_A))
            .expect("saved");

        restore_into(&mut host, read_backup_zip(&zip, &data).expect("read"), &data).expect("first restore");
        let first = host.settings().clone();
        let first_file = fs::read(data.join(PROPERTIES_FOLDER).join("ThemeA")).expect("restored property");
        restore_into(&mut host, read_backup_zip(&zip, &data).expect("read"), &data).expect("second restore");

        assert_eq!(host.settings(), &first);
        assert_eq!(first.general.installation_id, ID_A);
        assert_eq!(first.general.culture.as_deref(), Some("de"));
        assert_eq!(
            fs::read(data.join(PROPERTIES_FOLDER).join("ThemeA")).expect("restored property"),
            first_file
        );
        assert!(!data.join(PROPERTIES_OLD).exists());
        assert!(!data.join(PROPERTIES_NEW).exists());
    }

    #[test]
    fn a_backup_without_properties_restores_the_settings_only() {
        let scratch = Scratch::new("noprops");
        let source = data_folder(&scratch, &settings_with(ID_B, false, "de"), &[]);
        let zip = scratch.path().join("b.zip");
        write_backup(&source, &zip).expect("the backup");
        assert_eq!(names_of(&zip), ["Setting/Sucrose.json"]);
        let data = scratch.path().join("target-data");
        fs::create_dir_all(data.join(PROPERTIES_FOLDER)).expect("a folder");
        fs::write(data.join(PROPERTIES_FOLDER).join("Mine"), "keep").expect("a file");
        let (mut host, _) = SettingsHost::open(&data.join(SETTING_FOLDER), None);

        let set = read_backup_zip(&zip, &data).expect("read");
        assert!(!set.has_properties());
        restore_into(&mut host, set, &data).expect("restored");

        assert_eq!(host.settings().general.culture.as_deref(), Some("de"));
        assert_eq!(
            fs::read_to_string(data.join(PROPERTIES_FOLDER).join("Mine")).expect("kept"),
            "keep",
            "the current Properties folder stays"
        );
    }

    #[test]
    fn a_failed_settings_write_puts_the_old_properties_folder_back() {
        let scratch = Scratch::new("rollback");
        let source = data_folder(&scratch, &settings_with(ID_B, false, "de"), &[("New", "n")]);
        let zip = scratch.path().join("b.zip");
        write_backup(&source, &zip).expect("the backup");
        let data = scratch.path().join("target-data");
        fs::create_dir_all(data.join(PROPERTIES_FOLDER)).expect("a folder");
        fs::write(data.join(PROPERTIES_FOLDER).join("Old"), "old").expect("a file");

        let set = read_backup_zip(&zip, &data).expect("read");
        let failed = apply_restore(set, &data, |_| Err("no".to_owned()));

        assert_eq!(failed, Err(RestoreFailure::Access));
        assert_eq!(
            fs::read_to_string(data.join(PROPERTIES_FOLDER).join("Old")).expect("the old folder is back"),
            "old"
        );
        assert!(!data.join(PROPERTIES_FOLDER).join("New").exists());
        assert!(!data.join(PROPERTIES_OLD).exists());
        assert!(!data.join(PROPERTIES_NEW).exists());
    }

    #[test]
    fn a_classic_folder_without_a_library_location_keeps_the_current_default_library() {
        let scratch = Scratch::new("library");
        let folder = scratch.path().join("Classic");
        fs::create_dir_all(&folder).expect("a folder");
        // No Location at all, and a Library.json that names a selected theme only.
        fs::write(
            folder.join("Library.json"),
            "{\"Properties\": {\"Selected\": \"Some Theme\"}}",
        )
        .expect("a file");
        let data = scratch.path().join("data");

        let set = read_classic_folder(&folder, &data).expect("a classic folder");

        assert_eq!(
            set.settings().library.location,
            "",
            "no library location is derived from the backup folder"
        );
        assert_eq!(
            set.settings().library_location(&data),
            data.join("Library"),
            "the default library of the current data folder"
        );
        assert_eq!(set.settings().library.selected, "Some Theme");
        // Not derived from the backup folder either.
        assert!(!set.settings().library_location(&data).starts_with(&folder));
    }

    #[test]
    fn restore_and_reset_start_no_startup_change() {
        // A restored RunStartup is stored as it is: it is shown with its note until the person changes the Startup row.
        let mut backup = Settings::default();
        backup.general.run_startup = 3;
        let restored = restored_settings(backup, &Settings::default());
        assert_eq!(restored.general.run_startup, 3);
        assert_eq!(
            reset_settings(&restored).general.run_startup,
            Settings::default().general.run_startup
        );
        // The production code of this module never reaches the startup module.
        let source = include_str!("backup.rs");
        let production = source.split("#[cfg(test)]").next().expect("the production part");
        for forbidden in [
            "crate::startup",
            "StartupWork",
            "SystemStartup",
            "StartupRequests",
            "Command::new",
        ] {
            assert!(!production.contains(forbidden), "backup.rs must not use {forbidden}");
        }
    }
}

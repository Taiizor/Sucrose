//! The install engine on temp roots with a fake OS (SVC-04, D-08): no test starts or stops a process, and none touches the real
//! install folder. Every root lives below Cargo's per-target scratch folder, named with the process id and removed on drop.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs::{self, File},
    io::Cursor,
    path::{Path, PathBuf},
    time::Duration,
};

use sucrose_platform::{
    ElevateError,
    install::{InstallFolders, UninstallValues, is_under},
};
use sucrose_setup::{
    install::{InstallError, InstallOs, InstallReport, Stage, run_install},
    layout::{CLASSIC_FOLDERS, Installed, Layout, REQUIRED_FILES, detect},
    payload,
};
use sucrose_update::package::{
    Package, PackageError, PackageManifest, append_payload, open_payload, read_trailer, write_payload,
    write_payload_with,
};

/// A scratch folder of this test process that starts empty and is removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("86-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a scratch folder");
        Self(dir)
    }

    /// The install root, which does not exist yet.
    fn root(&self) -> PathBuf {
        self.0.join("Sucrose")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Files = Vec<(String, Vec<u8>)>;
type MemoryPackage = Package<Cursor<Vec<u8>>>;

/// The four programs and one file in a folder, their bytes naming `tag`.
fn files(tag: &str) -> Files {
    let mut list: Files = REQUIRED_FILES
        .iter()
        .map(|name| ((*name).to_owned(), format!("{name} of {tag}").into_bytes()))
        .collect();
    list.push(("Data/readme.txt".to_owned(), format!("readme of {tag}").into_bytes()));
    list
}

fn borrowed(files: &Files) -> Vec<(&str, &[u8])> {
    files
        .iter()
        .map(|(path, data)| (path.as_str(), data.as_slice()))
        .collect()
}

fn open_image(image: Vec<u8>) -> Result<MemoryPackage, PackageError> {
    let mut cursor = Cursor::new(image);
    let trailer = read_trailer(&mut cursor)?;
    open_payload(cursor, &trailer)
}

fn package(version: &str, files: &Files) -> MemoryPackage {
    let payload = write_payload(version, "x64", &borrowed(files)).expect("a payload");
    open_image(append_payload(b"stub", &payload)).expect("the payload opens")
}

/// A package whose file list says the file `changed` has another content than it has.
fn lying_package(version: &str, files: &Files, changed: &str) -> MemoryPackage {
    let mut manifest = PackageManifest::describe(version, "x64", &borrowed(files));
    for entry in &mut manifest.files {
        if entry.path == changed {
            entry.sha256 = "0".repeat(64);
        }
    }
    let payload = write_payload_with(&manifest, &borrowed(files)).expect("a payload");
    open_image(append_payload(b"stub", &payload)).expect("the list names every file, so the payload opens")
}

/// What the engine asked of the OS.
#[derive(Default)]
struct FakeOs {
    root: PathBuf,
    processes: Vec<(u32, PathBuf)>,
    dies: bool,
    fail_first_start: Cell<bool>,
    asked: RefCell<Vec<PathBuf>>,
    stopped: RefCell<Vec<u32>>,
    /// The program file and its bytes at the moment each start was asked for.
    started: RefCell<Vec<(PathBuf, Vec<u8>)>>,
    old_while_watching: RefCell<Vec<bool>>,
}

impl FakeOs {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            ..Self::default()
        }
    }
}

fn leftovers(root: &Path) -> Vec<String> {
    fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("App.new-") || name.starts_with("App.old-"))
                .collect()
        })
        .unwrap_or_default()
}

impl InstallOs for FakeOs {
    fn processes_under(&self, folder: &Path) -> Result<Vec<u32>, String> {
        self.asked.borrow_mut().push(folder.to_path_buf());
        let folder = folder.to_string_lossy();
        Ok(self
            .processes
            .iter()
            .filter(|(_, image)| is_under(&image.to_string_lossy(), &folder))
            .map(|(pid, _)| *pid)
            .collect())
    }

    fn stop(&self, pids: &[u32]) -> Result<(), String> {
        self.stopped.borrow_mut().extend_from_slice(pids);
        Ok(())
    }

    fn start_service(&self, exe: &Path) -> Result<u32, String> {
        if self.fail_first_start.take() {
            return Err("the program cannot start".to_owned());
        }
        let bytes = fs::read(exe).map_err(|error| error.to_string())?;
        self.started.borrow_mut().push((exe.to_path_buf(), bytes));
        Ok(100 + u32::try_from(self.started.borrow().len()).unwrap_or(0))
    }

    fn alive_after(&self, _pid: u32, _window: Duration) -> bool {
        self.old_while_watching
            .borrow_mut()
            .push(fs::read_dir(&self.root).is_ok_and(|entries| {
                entries
                    .filter_map(Result::ok)
                    .any(|entry| entry.file_name().to_string_lossy().starts_with("App.old-"))
            }));
        !self.dies
    }

    // Round E's migration calls: this fake has no C# install, so every read says "no entry" and no write has any effect.
    fn legacy_priority_exists(&self, _launcher: &Path) -> Result<bool, String> {
        Ok(false)
    }

    fn legacy_task_exists(&self) -> Result<bool, String> {
        Ok(false)
    }

    fn legacy_run_value_exists(&self) -> Result<bool, String> {
        Ok(false)
    }

    fn remove_legacy_run_value(&self) -> Result<(), String> {
        Ok(())
    }

    fn remove_legacy_task(&self) -> Result<(), String> {
        Ok(())
    }

    fn enable_run_value(&self, _exe: &Path) -> Result<(), String> {
        Ok(())
    }

    fn enable_task(&self, _exe: &Path) -> Result<(), String> {
        Ok(())
    }

    fn replace_legacy_priority(&self, _helper: &Path) -> Result<(), ElevateError> {
        Ok(())
    }

    fn remove_gpu_values_under(&self, _folder: &Path) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    fn shell_folders(&self) -> Result<InstallFolders, String> {
        Ok(InstallFolders {
            local_app_data: self.root.clone(),
            desktop: self.root.clone(),
            programs: self.root.clone(),
        })
    }

    fn create_shortcut(&self, _link: &Path, _target: &Path, _icon: &Path) -> Result<(), String> {
        Ok(())
    }

    fn write_uninstall_entry(&self, _values: &UninstallValues) -> Result<(), String> {
        Ok(())
    }
}

/// Every file below `root` with its bytes, except the lock file.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else if entry.file_name() != "Setup.lock" {
                let name = path
                    .strip_prefix(base)
                    .expect("below the root")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(name, fs::read(&path).expect("a file"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn install(layout: &Layout, package: &mut MemoryPackage, os: &FakeOs) -> Result<InstallReport, InstallError> {
    run_install(layout, package, os, &mut |_| {})
}

fn installed_v1(scratch: &Scratch) -> Layout {
    let layout = Layout::new(scratch.root());
    let os = FakeOs::new(layout.root());
    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the first install");
    layout
}

#[test]
fn the_built_setup_with_an_appended_payload_finds_its_payload() {
    let scratch = Scratch::new("stub");
    let built = fs::read(env!("CARGO_BIN_EXE_sucrose-setup")).expect("the built setup");
    let payload = write_payload("26.12.15.1", "x64", &borrowed(&files("stub"))).expect("a payload");
    let copy = scratch.0.join("copy-of-setup.bin");
    fs::write(&copy, append_payload(&built, &payload)).expect("the copy is written");
    // The copy is only read: it is never started.
    let mut opened = payload::open_path(&copy).expect("the payload of the copy is found and verified");
    assert_eq!(opened.manifest().version, "26.12.15.1");
    assert_eq!(opened.manifest().files.len(), REQUIRED_FILES.len() + 1);
    let mut sink = Vec::new();
    opened.copy_file("sucrose.exe", &mut sink).expect("a file");
    assert_eq!(sink, b"sucrose.exe of stub");
    // The built file without an overlay holds no payload.
    let bare = scratch.0.join("bare.bin");
    fs::write(&bare, &built).expect("the bare copy");
    assert!(payload::open_path(&bare).is_err());
    drop(File::open(&bare));
}

#[test]
fn a_fresh_root_gets_app_from_the_payload() {
    let scratch = Scratch::new("fresh");
    let layout = Layout::new(scratch.root());
    let os = FakeOs::new(layout.root());
    let wanted = files("fresh");
    let mut package = package("26.12.15.1", &wanted);
    let mut stages = Vec::new();
    let report = run_install(&layout, &mut package, &os, &mut |stage| stages.push(stage)).expect("installs");
    assert_eq!(report.version, "26.12.15.1");
    assert!(!report.replaced_previous);
    assert_eq!(
        stages,
        [
            Stage::Unpacking,
            Stage::Checking,
            Stage::Closing,
            Stage::Finishing,
            Stage::Shortcuts
        ],
        "a root with no C# install reports neither ReplacingClassic nor MovingStartup (05-87)"
    );
    assert!(report.warnings.is_empty());
    for (name, data) in &wanted {
        assert_eq!(&fs::read(layout.app().join(name)).expect(name), data, "{name}");
    }
    let listed =
        PackageManifest::from_json(&fs::read(layout.manifest_path()).expect("App\\files.json")).expect("a list");
    assert_eq!(&listed, package.manifest());
    assert_eq!(
        detect(layout.root()),
        Installed::Rust {
            version: "26.12.15.1".to_owned()
        }
    );
    assert!(layout.lock_path().is_file(), "Setup.lock stays after an install");
    assert!(leftovers(layout.root()).is_empty());
    assert_eq!(os.started.borrow().len(), 1);
    assert_eq!(os.started.borrow()[0].0, layout.service_exe());
    assert!(
        os.asked.borrow().is_empty(),
        "a fresh root has no program files to close"
    );
}

#[test]
fn a_payload_with_an_extra_or_changed_file_touches_nothing() {
    let scratch = Scratch::new("tamper");
    let layout = installed_v1(&scratch);
    let before = tree(layout.root());
    let os = FakeOs::new(layout.root());

    // A file the list does not name: the payload does not even open.
    let mut extra = files("v2");
    let manifest = PackageManifest::describe("2.0.0.1", "x64", &borrowed(&extra));
    extra.push(("extra.dll".to_owned(), b"planted".to_vec()));
    let payload = write_payload_with(&manifest, &borrowed(&extra)).expect("a payload");
    assert!(matches!(
        open_image(append_payload(b"stub", &payload)),
        Err(PackageError::Unlisted(name)) if name == "extra.dll"
    ));
    assert_eq!(tree(layout.root()), before);

    // A changed file: the engine refuses while it stages, and the previous install is as it was.
    for changed in ["sucrose.exe", "Data/readme.txt"] {
        let result = install(&layout, &mut lying_package("2.0.0.1", &files("v2"), changed), &os);
        assert!(
            matches!(result, Err(InstallError::Package(PackageError::FileDigest(_)))),
            "{changed}: {result:?}"
        );
        assert_eq!(tree(layout.root()), before, "{changed}");
        assert!(leftovers(layout.root()).is_empty(), "{changed}");
    }
    assert!(os.started.borrow().is_empty(), "nothing was started");
    assert!(os.stopped.borrow().is_empty(), "nothing was stopped");
}

#[test]
fn a_payload_without_the_four_exes_is_refused() {
    for missing in REQUIRED_FILES {
        let scratch = Scratch::new("required");
        let layout = Layout::new(scratch.root());
        let os = FakeOs::new(layout.root());
        let mut list = files("v1");
        list.retain(|(name, _)| name != missing);
        let result = install(&layout, &mut package("1.0.0.1", &list), &os);
        assert!(
            matches!(result, Err(InstallError::MissingRequired(name)) if name == missing),
            "{missing}: {result:?}"
        );
        assert!(
            !layout.root().exists(),
            "nothing was created for a package without {missing}"
        );
        assert!(os.started.borrow().is_empty());
    }
}

#[test]
fn an_update_keeps_the_old_app_until_the_new_one_runs_then_removes_it() {
    let scratch = Scratch::new("update");
    let layout = installed_v1(&scratch);
    let os = FakeOs::new(layout.root());
    let report = install(&layout, &mut package("2.0.0.1", &files("v2")), &os).expect("the update");
    assert!(report.replaced_previous);
    assert_eq!(
        *os.old_while_watching.borrow(),
        [true],
        "the previous files were still there while the new service ran"
    );
    assert!(
        leftovers(layout.root()).is_empty(),
        "the previous files are deleted afterwards"
    );
    for (name, data) in files("v2") {
        assert_eq!(fs::read(layout.app().join(&name)).expect(&name), data, "{name}");
    }
    assert_eq!(os.started.borrow().len(), 1);
    assert_eq!(
        os.started.borrow()[0].1,
        b"sucrose.exe of v2",
        "the new service was started"
    );
    assert_eq!(
        detect(layout.root()),
        Installed::Rust {
            version: "2.0.0.1".to_owned()
        }
    );
}

#[test]
fn a_new_app_that_does_not_start_is_rolled_back() {
    // The new service ends within the window.
    let scratch = Scratch::new("rollback-exit");
    let layout = installed_v1(&scratch);
    let before = tree(layout.root());
    let mut os = FakeOs::new(layout.root());
    os.dies = true;
    let result = install(&layout, &mut package("2.0.0.1", &files("v2")), &os);
    assert!(matches!(result, Err(InstallError::RolledBack(_))), "{result:?}");
    assert_eq!(tree(layout.root()), before, "the previous install is back");
    assert!(leftovers(layout.root()).is_empty());
    let started = os.started.borrow();
    assert_eq!(started.len(), 2, "the new service, then the old one again");
    assert_eq!(started[0].1, b"sucrose.exe of v2");
    assert_eq!(started[1].1, b"sucrose.exe of v1");
    drop(started);

    // The new service cannot be started at all.
    let scratch = Scratch::new("rollback-start");
    let layout = installed_v1(&scratch);
    let before = tree(layout.root());
    let os = FakeOs::new(layout.root());
    os.fail_first_start.set(true);
    let result = install(&layout, &mut package("2.0.0.1", &files("v2")), &os);
    assert!(matches!(result, Err(InstallError::RolledBack(_))), "{result:?}");
    assert_eq!(tree(layout.root()), before);
    assert!(leftovers(layout.root()).is_empty());
    assert_eq!(os.started.borrow().len(), 1);
    assert_eq!(os.started.borrow()[0].1, b"sucrose.exe of v1");
}

#[test]
fn only_processes_under_the_app_folder_are_stopped() {
    let scratch = Scratch::new("stop");
    let layout = installed_v1(&scratch);
    let root = layout.root();
    let mut os = FakeOs::new(root);
    os.processes = vec![
        (11, layout.app().join("sucrose.exe")),
        (12, root.join("Sucrose.Live.Aurora").join("Sucrose.Live.Aurora.exe")),
        (13, root.join("App.other").join("sucrose.exe")),
        (14, scratch.0.join("Elsewhere").join("sucrose.exe")),
        (15, layout.app().join("Data").join("helper.exe")),
    ];
    install(&layout, &mut package("2.0.0.1", &files("v2")), &os).expect("the update");
    assert_eq!(*os.stopped.borrow(), [11, 15], "only the two programs inside App");
    assert!(
        os.asked.borrow().iter().all(|folder| folder == &layout.app()),
        "{:?}",
        os.asked
    );
}

#[test]
fn the_staging_folder_is_removed_after_any_failure() {
    // A fresh root: a changed file leaves nothing, not even the root or its lock.
    let scratch = Scratch::new("cleanup-hash");
    let layout = Layout::new(scratch.root());
    let os = FakeOs::new(layout.root());
    let result = install(
        &layout,
        &mut lying_package("1.0.0.1", &files("v1"), "Data/readme.txt"),
        &os,
    );
    assert!(matches!(result, Err(InstallError::Package(_))), "{result:?}");
    assert!(!layout.root().exists(), "the root held nothing before and is gone");

    // A fresh root: a new service that ends takes App, the lock and the root with it.
    let scratch = Scratch::new("cleanup-run");
    let layout = Layout::new(scratch.root());
    let mut os = FakeOs::new(layout.root());
    os.dies = true;
    let result = install(&layout, &mut package("1.0.0.1", &files("v1")), &os);
    assert!(matches!(result, Err(InstallError::RolledBack(_))), "{result:?}");
    assert!(
        !layout.root().exists(),
        "App, Setup.lock and the root are removed again"
    );

    // A root that held something: its content stays, no staging folder does.
    let scratch = Scratch::new("cleanup-kept");
    let layout = installed_v1(&scratch);
    fs::write(layout.root().join("Other.txt"), b"keep").expect("a file");
    let before = tree(layout.root());
    let os = FakeOs::new(layout.root());
    let result = install(
        &layout,
        &mut lying_package("2.0.0.1", &files("v2"), "sucrose-portal.exe"),
        &os,
    );
    assert!(result.is_err());
    assert_eq!(tree(layout.root()), before);
    assert!(leftovers(layout.root()).is_empty());
}

#[test]
fn the_leftovers_of_a_setup_that_was_cut_off_are_cleaned_or_put_back() {
    let scratch = Scratch::new("leftovers");
    let layout = Layout::new(scratch.root());
    let root = layout.root().to_path_buf();
    // A setup died between the two renames: no App, the previous files beside it, and a half-written staging folder.
    fs::create_dir_all(root.join("App.old-1-a")).expect("old");
    fs::write(root.join("App.old-1-a").join("sucrose.exe"), b"previous").expect("file");
    fs::create_dir_all(root.join("App.new-1-b")).expect("new");
    fs::write(root.join("App.new-1-b").join("half.bin"), b"half").expect("file");
    let os = FakeOs::new(&root);

    // A failing install still puts the previous program files back.
    let result = install(&layout, &mut lying_package("2.0.0.1", &files("v2"), "sucrose.exe"), &os);
    assert!(result.is_err());
    assert_eq!(
        fs::read(layout.app().join("sucrose.exe")).expect("restored"),
        b"previous"
    );
    assert!(leftovers(&root).is_empty());

    // A succeeding one replaces them.
    install(&layout, &mut package("2.0.0.1", &files("v2")), &os).expect("installs");
    assert_eq!(
        fs::read(layout.app().join("sucrose.exe")).expect("new"),
        b"sucrose.exe of v2"
    );
    assert!(leftovers(&root).is_empty());
}

#[test]
fn a_second_setup_on_the_same_root_ends_at_once() {
    let scratch = Scratch::new("lock");
    let layout = Layout::new(scratch.root());
    fs::create_dir_all(layout.root()).expect("the root");
    let held = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(layout.lock_path())
        .expect("the lock file");
    held.try_lock().expect("the first setup holds the lock");
    let os = FakeOs::new(layout.root());
    let result = install(&layout, &mut package("1.0.0.1", &files("v1")), &os);
    assert!(matches!(result, Err(InstallError::AlreadyRunning)), "{result:?}");
    assert!(tree(layout.root()).is_empty(), "nothing was written");
    assert!(layout.lock_path().is_file(), "the other setup's lock is not removed");
    assert!(os.started.borrow().is_empty() && os.stopped.borrow().is_empty());
    drop(held);
    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("a setup that finds the lock free installs");
}

#[test]
fn detect_names_none_rust_classic_and_both() {
    assert_eq!(CLASSIC_FOLDERS.len(), 18);
    let expected = [
        "Sucrose.Backgroundog",
        "Sucrose.Commandog",
        "Sucrose.Launcher",
        "Sucrose.Live.Aurora",
        "Sucrose.Live.CefSharp",
        "Sucrose.Live.MpvPlayer",
        "Sucrose.Live.Nebula",
        "Sucrose.Live.Vexana",
        "Sucrose.Live.VlcPlayer",
        "Sucrose.Live.WebView",
        "Sucrose.Live.Xavier",
        "Sucrose.Portal",
        "Sucrose.Property",
        "Sucrose.Reportdog",
        "Sucrose.Runtime",
        "Sucrose.Undo",
        "Sucrose.Update",
        "Sucrose.Watchdog",
    ];
    assert_eq!(CLASSIC_FOLDERS, expected);

    let scratch = Scratch::new("detect");
    let root = scratch.root();
    assert_eq!(detect(&root), Installed::None, "no root");
    fs::create_dir_all(&root).expect("root");
    assert_eq!(detect(&root), Installed::None, "an empty root");

    // A file of a classic name is not a program folder.
    fs::write(root.join("Sucrose.Portal"), b"file").expect("file");
    assert_eq!(detect(&root), Installed::None);
    fs::remove_file(root.join("Sucrose.Portal")).expect("removed");

    for name in CLASSIC_FOLDERS {
        fs::create_dir_all(root.join(name)).expect("folder");
        assert_eq!(detect(&root), Installed::Classic, "{name}");
        fs::remove_dir(root.join(name)).expect("removed");
    }
    assert_eq!(detect(&root), Installed::None);

    let layout = Layout::new(&root);
    fs::create_dir_all(layout.app()).expect("App");
    assert_eq!(detect(&root), Installed::None, "App without files.json is no install");
    let manifest = PackageManifest::describe("26.12.15.1", "x64", &borrowed(&files("detect")));
    fs::write(layout.manifest_path(), manifest.to_json().expect("text")).expect("files.json");
    assert_eq!(
        detect(&root),
        Installed::Rust {
            version: "26.12.15.1".to_owned()
        }
    );

    fs::create_dir_all(root.join("Sucrose.Live.VlcPlayer")).expect("folder");
    assert_eq!(detect(&root), Installed::Both);

    fs::write(layout.manifest_path(), b"not a list").expect("broken");
    assert_eq!(
        detect(&root),
        Installed::Classic,
        "an unreadable list is no Rust install"
    );
}

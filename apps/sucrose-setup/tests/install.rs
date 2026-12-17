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

use sucrose_ipc::{
    Listener,
    portal::{Launch, LaunchReply},
    protocol::ToService,
};
use sucrose_platform::{
    Arch, ElevateError, VcRedist,
    install::{InstallFolders, UninstallValues, is_under},
};
use sucrose_setup::{
    install::{InstallError, InstallOs, InstallReport, Stage, ask_service_to_close, run_install},
    layout::{CLASSIC_FOLDERS, Installed, Layout, REQUIRED_FILES, detect},
    payload,
    prereq::{RunError, RuntimeCheck},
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
    /// The close requests and the stops in the order they were made (`close`, then `stop <pids>`).
    events: RefCell<Vec<String>>,
    /// Whether the close request is answered with an error.
    close_fails: bool,
    /// The program file and its bytes at the moment each start was asked for.
    started: RefCell<Vec<(PathBuf, Vec<u8>)>>,
    old_while_watching: RefCell<Vec<bool>>,
    /// The runtime layer; `None` is an OS layer that offers none, so the stage is skipped (every older test).
    runtime: Option<FakeRuntime>,
    /// Whether the lock screen provider is registered, and the digest of the DLL installed in the fake Program Files.
    lock_registered: bool,
    lock_installed: Option<String>,
    /// How the lock refresh is answered (`None` is done) and what it was asked: the helper and whether it existed at the time.
    lock_answer: Option<ElevateError>,
    lock_asked: RefCell<Vec<(PathBuf, bool)>>,
}

/// What the runtime stage asked of the machine, with scripted answers; nothing is downloaded and no installer runs.
struct FakeRuntime {
    root: PathBuf,
    /// What the OS lists before the installer ran, and after it.
    before: Option<VcRedist>,
    after: Option<VcRedist>,
    verify: Result<(), String>,
    run: Result<i32, RunError>,
    ran: Cell<bool>,
    calls: RefCell<Vec<String>>,
    /// Whether the downloaded file existed at the verify and at the run.
    file_seen: RefCell<Vec<bool>>,
    /// The bytes of `App\sucrose.exe` when the installer ran.
    app_at_run: RefCell<Option<Vec<u8>>>,
}

fn listed(version: &str) -> Option<VcRedist> {
    Some(VcRedist {
        installed: true,
        version: version.to_owned(),
    })
}

fn not_listed() -> Option<VcRedist> {
    Some(VcRedist {
        installed: false,
        version: String::new(),
    })
}

impl FakeRuntime {
    /// A PC without the runtime that has it once the installer ran.
    fn missing(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            before: not_listed(),
            after: listed("14.44.35211.0"),
            verify: Ok(()),
            run: Ok(0),
            ran: Cell::new(false),
            calls: RefCell::new(Vec::new()),
            file_seen: RefCell::new(Vec::new()),
            app_at_run: RefCell::new(None),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl RuntimeCheck for FakeRuntime {
    fn installed(&self, arch: Arch) -> Option<VcRedist> {
        assert_eq!(arch, Arch::X64, "the package says x64");
        if self.ran.get() {
            self.after.clone()
        } else {
            self.before.clone()
        }
    }

    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        self.calls.borrow_mut().push(format!("download {url}"));
        fs::write(dest, b"the runtime installer").map_err(|error| error.to_string())
    }

    fn verify(&self, path: &Path) -> Result<(), String> {
        self.calls.borrow_mut().push("verify".to_owned());
        self.file_seen.borrow_mut().push(path.is_file());
        self.verify.clone()
    }

    fn run(&self, path: &Path, args: &str) -> Result<i32, RunError> {
        self.calls.borrow_mut().push(format!("run {args}"));
        self.file_seen.borrow_mut().push(path.is_file());
        *self.app_at_run.borrow_mut() = fs::read(self.root.join("App").join("sucrose.exe")).ok();
        self.ran.set(true);
        self.run.clone()
    }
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

    fn ask_sucrose_to_close(&self) -> Result<(), String> {
        self.events.borrow_mut().push("close".to_owned());
        if self.close_fails {
            Err("refused".to_owned())
        } else {
            Ok(())
        }
    }

    fn stop(&self, pids: &[u32]) -> Result<(), String> {
        self.events.borrow_mut().push(format!("stop {pids:?}"));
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

    fn runtime(&self) -> Option<&dyn RuntimeCheck> {
        self.runtime.as_ref().map(|runtime| runtime as &dyn RuntimeCheck)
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

    fn lock_screen_registered(&self) -> bool {
        self.lock_registered
    }

    fn installed_lock_dll_sha256(&self) -> Option<String> {
        self.lock_installed.clone()
    }

    fn refresh_lock_screen(&self, helper: &Path) -> Result<(), ElevateError> {
        self.lock_asked
            .borrow_mut()
            .push((helper.to_path_buf(), helper.is_file()));
        self.lock_answer.clone().map_or(Ok(()), Err)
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
fn closing_asks_sucrose_to_close_before_it_stops_the_app_processes() {
    let scratch = Scratch::new("close-order");
    let layout = installed_v1(&scratch);
    let mut os = FakeOs::new(layout.root());
    os.processes = vec![
        (11, layout.app().join("sucrose.exe")),
        (12, layout.root().join("Elsewhere").join("x.exe")),
    ];
    install(&layout, &mut package("2.0.0.1", &files("v2")), &os).expect("the update");
    assert_eq!(
        *os.events.borrow(),
        ["close", "stop [11]"],
        "the request first, then the stop of the pids found before it"
    );

    // No process inside App: no request and no stop.
    let scratch = Scratch::new("close-none");
    let layout = installed_v1(&scratch);
    let os = FakeOs::new(layout.root());
    install(&layout, &mut package("2.0.0.1", &files("v2")), &os).expect("the update");
    assert!(os.events.borrow().is_empty(), "{:?}", os.events);
}

#[test]
fn a_close_request_that_fails_still_stops_the_app_processes() {
    let scratch = Scratch::new("close-fails");
    let layout = installed_v1(&scratch);
    let mut os = FakeOs::new(layout.root());
    os.processes = vec![(11, layout.app().join("sucrose.exe"))];
    os.close_fails = true;
    install(&layout, &mut package("2.0.0.1", &files("v2")), &os).expect("the update finishes");
    assert_eq!(*os.events.borrow(), ["close", "stop [11]"]);
    assert_eq!(*os.stopped.borrow(), [11]);
}

/// A pipe name of this test process only, so no test meets the real service endpoint or another test.
fn scratch_endpoint(tag: &str) -> String {
    format!("Sucrose.Setup.Test.{tag}.{}", std::process::id())
}

/// A service that accepts one connection, checks the first message and answers `reply` (or nothing) before it ends the connection.
fn serve_once(
    endpoint: &str,
    reply: Option<LaunchReply>,
    release: std::sync::mpsc::Receiver<()>,
) -> std::thread::JoinHandle<ToService> {
    let listener = Listener::bind(endpoint, None).expect("a scratch endpoint");
    std::thread::spawn(move || {
        let mut connection = listener.accept().expect("the setup connects");
        let first = connection.recv::<ToService>().expect("the first message");
        if let Some(reply) = reply {
            connection.send(&reply).expect("the answer");
        }
        // A service that does not answer keeps the connection until the test lets go.
        let _ = release.recv_timeout(Duration::from_secs(10));
        first
    })
}

#[test]
fn the_close_request_is_sent_on_the_wire_and_closing_is_ok() {
    let endpoint = scratch_endpoint("closing");
    let (keep, release) = std::sync::mpsc::channel();
    let service = serve_once(&endpoint, Some(LaunchReply::Closing), release);
    let result = ask_service_to_close(&endpoint, Duration::from_secs(5));
    let _ = keep.send(());
    assert_eq!(result, Ok(()));
    assert_eq!(
        service.join().expect("the service thread"),
        ToService::Launch(Launch::CloseForUpdate)
    );
}

#[test]
fn a_refusal_carries_its_reason_and_another_answer_is_an_error() {
    let endpoint = scratch_endpoint("refused");
    let (keep, release) = std::sync::mpsc::channel();
    let service = serve_once(
        &endpoint,
        Some(LaunchReply::Refused {
            reason: "a library move".to_owned(),
        }),
        release,
    );
    let result = ask_service_to_close(&endpoint, Duration::from_secs(5));
    let _ = keep.send(());
    service.join().expect("the service thread");
    assert_eq!(result, Err("a library move".to_owned()));

    let endpoint = scratch_endpoint("other");
    let (keep, release) = std::sync::mpsc::channel();
    let service = serve_once(&endpoint, Some(LaunchReply::Opened), release);
    let result = ask_service_to_close(&endpoint, Duration::from_secs(5));
    let _ = keep.send(());
    service.join().expect("the service thread");
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn a_service_that_does_not_answer_ends_the_wait_and_a_missing_one_is_an_error() {
    let endpoint = scratch_endpoint("silent");
    let (keep, release) = std::sync::mpsc::channel();
    let service = serve_once(&endpoint, None, release);
    let started = std::time::Instant::now();
    let result = ask_service_to_close(&endpoint, Duration::from_millis(300));
    let waited = started.elapsed();
    let _ = keep.send(());
    service.join().expect("the service thread");
    assert_eq!(result, Err("the service did not answer in time".to_owned()));
    assert!(waited < Duration::from_secs(5), "{waited:?}");

    // No service listens on this name: the request fails at once instead of hanging.
    let result = ask_service_to_close(&scratch_endpoint("nobody"), Duration::from_secs(5));
    assert!(result.is_err(), "{result:?}");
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
    let mut stages = Vec::new();
    let result = run_install(&layout, &mut package("1.0.0.1", &files("v1")), &os, &mut |stage| {
        stages.push(stage)
    });
    assert!(matches!(result, Err(InstallError::AlreadyRunning)), "{result:?}");
    assert!(
        stages.is_empty(),
        "a setup that finds the lock held reports no stage (the setup window reads a first stage as holding the lock): {stages:?}"
    );
    assert!(tree(layout.root()).is_empty(), "nothing was written");
    assert!(layout.lock_path().is_file(), "the other setup's lock is not removed");
    assert!(os.started.borrow().is_empty() && os.stopped.borrow().is_empty());
    drop(held);
    let mut stages = Vec::new();
    run_install(&layout, &mut package("1.0.0.1", &files("v1")), &os, &mut |stage| {
        stages.push(stage)
    })
    .expect("a setup that finds the lock free installs");
    assert_eq!(
        stages.first(),
        Some(&Stage::Unpacking),
        "the first stage means this setup holds the lock"
    );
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

/// The names directly in the install root.
fn root_names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .expect("the root")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_missing_runtime_is_installed_before_the_swap() {
    let scratch = Scratch::new("runtime-ok");
    let layout = installed_v1(&scratch);
    let mut os = FakeOs::new(layout.root());
    os.processes = vec![(7, layout.app().join("sucrose.exe"))];
    os.runtime = Some(FakeRuntime::missing(layout.root()));
    let mut stages = Vec::new();
    let report = run_install(&layout, &mut package("2.0.0.1", &files("v2")), &os, &mut |stage| {
        stages.push(stage)
    })
    .expect("the update with the runtime stage");
    assert_eq!(report.version, "2.0.0.1");
    assert_eq!(
        stages,
        [
            Stage::Unpacking,
            Stage::Checking,
            Stage::InstallingRuntime,
            Stage::Closing,
            Stage::Finishing,
            Stage::Shortcuts
        ],
        "the runtime comes after the files are checked and before anything is closed or swapped"
    );
    let runtime = os.runtime.as_ref().expect("the fake");
    assert_eq!(
        runtime.calls(),
        [
            "download https://aka.ms/vc14/vc_redist.x64.exe",
            "verify",
            "run /install /passive /norestart"
        ],
        "download, Microsoft signature, then the installer with the service's arguments"
    );
    assert_eq!(
        *runtime.file_seen.borrow(),
        [true, true],
        "the file was there for both steps"
    );
    assert_eq!(
        runtime.app_at_run.borrow().as_deref(),
        Some(b"sucrose.exe of v1".as_slice()),
        "the previous program files were still in place while the installer ran"
    );
    assert_eq!(
        root_names(layout.root()),
        ["App", "Setup.lock"],
        "the downloaded installer and its folder are gone"
    );
    assert_eq!(
        fs::read(layout.app().join("sucrose.exe")).expect("the new exe"),
        b"sucrose.exe of v2"
    );
}

#[test]
fn a_refused_runtime_prompt_stops_before_the_swap() {
    let scratch = Scratch::new("runtime-refused");
    let layout = installed_v1(&scratch);
    let before = tree(layout.root());
    let mut os = FakeOs::new(layout.root());
    os.processes = vec![(7, layout.app().join("sucrose.exe"))];
    let mut runtime = FakeRuntime::missing(layout.root());
    runtime.run = Err(RunError::Refused);
    os.runtime = Some(runtime);
    let mut stages = Vec::new();
    let result = run_install(&layout, &mut package("2.0.0.1", &files("v2")), &os, &mut |stage| {
        stages.push(stage)
    });
    assert!(matches!(result, Err(InstallError::RuntimeRefused)), "{result:?}");
    assert_eq!(
        stages.last(),
        Some(&Stage::InstallingRuntime),
        "it stopped in the runtime stage"
    );
    assert_eq!(tree(layout.root()), before, "the previous install is as it was");
    assert_eq!(root_names(layout.root()), ["App", "Setup.lock"]);
    assert!(os.stopped.borrow().is_empty(), "nothing was closed");
    assert!(os.started.borrow().is_empty(), "nothing was started");
}

#[test]
fn a_runtime_with_a_bad_signature_is_never_run() {
    let scratch = Scratch::new("runtime-signature");
    let layout = installed_v1(&scratch);
    let before = tree(layout.root());
    let mut os = FakeOs::new(layout.root());
    let mut runtime = FakeRuntime::missing(layout.root());
    runtime.verify = Err("the signer is not Microsoft Corporation".to_owned());
    os.runtime = Some(runtime);
    let result = install(&layout, &mut package("2.0.0.1", &files("v2")), &os);
    let Err(InstallError::RuntimeFailed(reason)) = result else {
        panic!("a bad signature is a failed runtime install, got {result:?}");
    };
    assert!(reason.contains("not Microsoft Corporation"), "{reason}");
    let runtime = os.runtime.as_ref().expect("the fake");
    assert_eq!(
        runtime.calls(),
        ["download https://aka.ms/vc14/vc_redist.x64.exe", "verify"],
        "the installer was never run"
    );
    assert_eq!(tree(layout.root()), before);
    assert_eq!(root_names(layout.root()), ["App", "Setup.lock"], "the file was deleted");
    assert!(os.stopped.borrow().is_empty() && os.started.borrow().is_empty());
}

#[test]
fn a_present_runtime_skips_the_stage() {
    let scratch = Scratch::new("runtime-present");
    let layout = Layout::new(scratch.root());
    for found in [listed("14.40.33816.0"), listed("v14.44.35211.0"), None] {
        let mut os = FakeOs::new(layout.root());
        let mut runtime = FakeRuntime::missing(layout.root());
        runtime.before = found.clone();
        os.runtime = Some(runtime);
        let mut stages = Vec::new();
        run_install(&layout, &mut package("1.0.0.1", &files("v1")), &os, &mut |stage| {
            stages.push(stage)
        })
        .expect("installs");
        assert!(!stages.contains(&Stage::InstallingRuntime), "{found:?}: {stages:?}");
        assert!(
            os.runtime.as_ref().expect("the fake").calls().is_empty(),
            "{found:?}: nothing is downloaded"
        );
    }
    // Too old counts as missing.
    let mut os = FakeOs::new(layout.root());
    let mut runtime = FakeRuntime::missing(layout.root());
    runtime.before = listed("14.38.33135.0");
    os.runtime = Some(runtime);
    let mut stages = Vec::new();
    run_install(&layout, &mut package("1.0.0.2", &files("v1")), &os, &mut |stage| {
        stages.push(stage)
    })
    .expect("installs");
    assert!(
        stages.contains(&Stage::InstallingRuntime),
        "an old runtime is installed over"
    );
}

#[test]
fn the_runtime_exit_codes_and_a_runtime_that_stays_missing_are_judged_by_looking_again() {
    let scratch = Scratch::new("runtime-codes");
    let layout = Layout::new(scratch.root());
    // 1638 and 3010 are accepted when the runtime is there afterwards.
    for code in [0, 1638, 3010] {
        let mut os = FakeOs::new(layout.root());
        let mut runtime = FakeRuntime::missing(layout.root());
        runtime.run = Ok(code);
        os.runtime = Some(runtime);
        install(&layout, &mut package("1.0.0.1", &files("v1")), &os).unwrap_or_else(|error| panic!("{code}: {error}"));
    }
    // Any other code fails.
    let mut os = FakeOs::new(layout.root());
    let mut runtime = FakeRuntime::missing(layout.root());
    runtime.run = Ok(1603);
    os.runtime = Some(runtime);
    let result = install(&layout, &mut package("1.0.0.1", &files("v1")), &os);
    assert!(
        matches!(&result, Err(InstallError::RuntimeFailed(reason)) if reason.contains("1603")),
        "{result:?}"
    );
    // An accepted code with the runtime still missing fails too.
    let mut os = FakeOs::new(layout.root());
    let mut runtime = FakeRuntime::missing(layout.root());
    runtime.after = not_listed();
    os.runtime = Some(runtime);
    let result = install(&layout, &mut package("1.0.0.1", &files("v1")), &os);
    assert!(matches!(result, Err(InstallError::RuntimeFailed(_))), "{result:?}");
}

/// The files of a package that carries the lock screen DLL.
fn files_with_dll(tag: &str) -> Files {
    let mut list = files(tag);
    list.push((
        "sucrose_lockscreen.dll".to_owned(),
        format!("dll of {tag}").into_bytes(),
    ));
    list
}

/// The SHA-256 the package lists for the DLL of `tag`.
fn dll_digest(tag: &str) -> String {
    let manifest = PackageManifest::describe("1.0.0.1", "x64", &borrowed(&files_with_dll(tag)));
    manifest
        .files
        .into_iter()
        .find(|entry| entry.path == "sucrose_lockscreen.dll")
        .expect("the DLL is listed")
        .sha256
}

#[test]
fn an_update_with_the_lock_screen_on_asks_for_one_refresh_after_the_swap() {
    let scratch = Scratch::new("lock-refresh");
    let layout = Layout::new(scratch.root());
    let first = FakeOs::new(layout.root());
    install(&layout, &mut package("1.0.0.1", &files_with_dll("v1")), &first).expect("the first install");
    assert!(first.lock_asked.borrow().is_empty(), "the lock screen was off");

    let mut os = FakeOs::new(layout.root());
    os.lock_registered = true;
    os.lock_installed = Some(dll_digest("v1"));
    let report = install(&layout, &mut package("2.0.0.1", &files_with_dll("v2")), &os).expect("the update");
    assert!(report.replaced_previous);
    assert_eq!(
        *os.lock_asked.borrow(),
        [(layout.app().join("sucrose-elevate.exe"), true)],
        "one prompt, through the helper of the new App, which existed already"
    );

    // The same DLL again asks nothing.
    let mut same = FakeOs::new(layout.root());
    same.lock_registered = true;
    same.lock_installed = Some(dll_digest("v3"));
    install(&layout, &mut package("3.0.0.1", &files_with_dll("v3")), &same).expect("the next update");
    assert!(same.lock_asked.borrow().is_empty());
}

#[test]
fn a_refused_or_failed_lock_refresh_leaves_the_installed_update_in_place() {
    for (tag, answer) in [
        ("lock-refused", ElevateError::UacRefused),
        ("lock-failed", ElevateError::Failed("a file step failed".to_owned())),
    ] {
        let scratch = Scratch::new(tag);
        let layout = installed_v1(&scratch);
        let mut os = FakeOs::new(layout.root());
        os.lock_registered = true;
        os.lock_installed = Some("0".repeat(64));
        os.lock_answer = Some(answer);
        let report = install(&layout, &mut package("2.0.0.1", &files_with_dll("v2")), &os)
            .expect("the update stays installed whatever the refresh answers");
        assert_eq!(report.version, "2.0.0.1");
        assert_eq!(os.lock_asked.borrow().len(), 1, "{tag}: asked once, never repeated");
        for (name, data) in files_with_dll("v2") {
            assert_eq!(fs::read(layout.app().join(&name)).expect(&name), data, "{tag}: {name}");
        }
        assert!(leftovers(layout.root()).is_empty(), "{tag}");
    }
}

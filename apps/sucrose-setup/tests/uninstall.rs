//! The uninstall engine on temp roots with a fake OS (SVC-04, D-10, D-08): no test touches the real install folder, the
//! registry, the shortcuts, the data folder or a process. Every root lives below Cargo's per-target scratch folder under a name of
//! its own (the test's tag and the process id) and is removed on drop.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

use sucrose_platform::{
    ElevateError,
    install::{InstallFolders, MachineEntries, SHORTCUT_NAME, is_under},
};
use sucrose_setup::{
    layout::{Layout, REQUIRED_FILES},
    uninstall::{
        Choice, Held, LockError, TEMP_COPY_PREFIX, UninstallOs, UninstallOutcome, delete_copy_after_exit,
        relaunch_from_temp, run_uninstall,
    },
};

/// A scratch folder of this test process that starts empty and is removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("90-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a scratch folder");
        Self(dir)
    }

    fn root(&self) -> PathBuf {
        self.0.join("Local").join("Sucrose")
    }

    fn data(&self) -> PathBuf {
        self.0.join("Roaming").join("Sucrose")
    }

    fn desktop(&self) -> PathBuf {
        self.0.join("Desktop")
    }

    fn programs(&self) -> PathBuf {
        self.0.join("Programs")
    }

    fn temp(&self) -> PathBuf {
        self.0.join("Temp")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes a Rust install below the scratch root: the four programs, the file list and the lock file; and a data folder.
fn rust_install(scratch: &Scratch) -> Layout {
    let layout = Layout::new(scratch.root());
    fs::create_dir_all(layout.app()).expect("the App folder");
    for name in REQUIRED_FILES {
        fs::write(layout.app().join(name), format!("{name} of the scratch install")).expect("a program");
    }
    fs::write(layout.manifest_path(), b"{}").expect("the file list");
    fs::write(layout.lock_path(), b"").expect("the lock file");
    fs::create_dir_all(scratch.data().join("Library")).expect("a data folder");
    fs::write(scratch.data().join("Sucrose.json"), b"{}").expect("a settings file");
    fs::write(scratch.data().join("Library").join("theme.txt"), b"a theme").expect("a library file");
    for folder in [scratch.desktop(), scratch.programs(), scratch.temp()] {
        fs::create_dir_all(folder).expect("a scratch folder");
    }
    layout
}

/// Every file below `root` with its bytes.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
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

/// The lock a fake hands out: when it drops it records that, and whether the install root still existed at that moment.
struct Guard {
    calls: Rc<RefCell<Vec<String>>>,
    root: PathBuf,
    root_at_release: Rc<Cell<Option<bool>>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.calls.borrow_mut().push("unlock".to_owned());
        self.root_at_release.set(Some(self.root.exists()));
    }
}

/// What the engine asked of the OS, with scripted answers.
struct FakeOs {
    root: PathBuf,
    scratch: PathBuf,
    calls: Rc<RefCell<Vec<String>>>,
    lock_held: bool,
    processes: Vec<u32>,
    icons_hidden: bool,
    machine: MachineEntries,
    userinit: Option<String>,
    prompt: RefCell<Result<(), ElevateError>>,
    /// The names the registry holds under the GPU-preference key.
    gpu_names: Vec<String>,
    /// The shortcut files and where each points.
    shortcuts: RefCell<BTreeMap<PathBuf, PathBuf>>,
    /// The GPU-preference names the engine had removed.
    gpu_removed: RefCell<Vec<String>>,
    data: Option<PathBuf>,
    /// A call that fails, as it is named in the log of calls.
    fail: Option<&'static str>,
    /// A path whose removal is refused (a scanner holds a file in it): the engine's removal of it fails and leaves it.
    refuse_removal: RefCell<Option<PathBuf>>,
    root_at_release: Rc<Cell<Option<bool>>>,
    helper_at_prompt: Cell<Option<bool>>,
}

impl FakeOs {
    fn new(scratch: &Scratch) -> Self {
        Self {
            root: scratch.root(),
            scratch: scratch.0.clone(),
            calls: Rc::new(RefCell::new(Vec::new())),
            lock_held: false,
            processes: Vec::new(),
            icons_hidden: false,
            machine: MachineEntries::default(),
            userinit: None,
            prompt: RefCell::new(Ok(())),
            gpu_names: Vec::new(),
            shortcuts: RefCell::new(BTreeMap::new()),
            gpu_removed: RefCell::new(Vec::new()),
            data: Some(scratch.data()),
            fail: None,
            refuse_removal: RefCell::new(None),
            root_at_release: Rc::new(Cell::new(None)),
            helper_at_prompt: Cell::new(None),
        }
    }

    fn note(&self, call: impl Into<String>) {
        self.calls.borrow_mut().push(call.into());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    fn step(&self, call: &'static str) -> Result<(), String> {
        self.note(call);
        if self.fail == Some(call) {
            Err(format!("{call} failed"))
        } else {
            Ok(())
        }
    }
}

impl UninstallOs for FakeOs {
    fn manifest_exists(&self, manifest: &Path) -> bool {
        self.note("manifest");
        manifest.is_file()
    }

    fn lock(&self, _path: &Path) -> Result<Held, LockError> {
        self.note("lock");
        if self.lock_held {
            return Err(LockError::Held);
        }
        Ok(Box::new(Guard {
            calls: Rc::clone(&self.calls),
            root: self.root.clone(),
            root_at_release: Rc::clone(&self.root_at_release),
        }))
    }

    fn processes_under(&self, folder: &Path) -> Result<Vec<u32>, String> {
        self.note("processes");
        assert_eq!(folder, self.root, "the processes are listed by the install root");
        Ok(self.processes.clone())
    }

    fn stop(&self, pids: &[u32]) -> Result<(), String> {
        self.note(format!("stop {pids:?}"));
        Ok(())
    }

    fn desktop_icons_hidden(&self) -> bool {
        self.icons_hidden
    }

    fn show_desktop_icons(&self) -> Result<(), String> {
        self.step("icons-show")
    }

    fn disable_run_value(&self) -> Result<(), String> {
        self.step("run-value")
    }

    fn disable_task(&self) -> Result<(), String> {
        self.step("task")
    }

    fn machine_entries(&self, service_exe: &Path) -> Result<MachineEntries, String> {
        self.note("machine-entries");
        assert_eq!(service_exe, self.root.join("App").join("sucrose.exe"));
        Ok(self.machine)
    }

    fn userinit_value(&self) -> Option<String> {
        self.userinit.clone()
    }

    fn uninstall_machine(&self, helper: &Path) -> Result<(), ElevateError> {
        self.note("prompt");
        self.helper_at_prompt.set(Some(helper.is_file()));
        assert_eq!(helper, self.root.join("App").join("sucrose-elevate.exe"));
        self.prompt.borrow().clone()
    }

    fn remove_gpu_values_under(&self, folder: &Path) -> Result<Vec<String>, String> {
        self.note(format!("gpu {}", folder.display()));
        if self.fail == Some("gpu") {
            return Err("gpu failed".to_owned());
        }
        let prefix = folder.to_string_lossy();
        let removed: Vec<String> = self
            .gpu_names
            .iter()
            .filter(|name| is_under(name, &prefix))
            .cloned()
            .collect();
        self.gpu_removed.borrow_mut().clone_from(&removed);
        Ok(removed)
    }

    fn shell_folders(&self) -> Result<InstallFolders, String> {
        self.note("folders");
        Ok(InstallFolders {
            local_app_data: self.scratch.join("Local"),
            desktop: self.scratch.join("Desktop"),
            programs: self.scratch.join("Programs"),
        })
    }

    fn shortcut_target(&self, link: &Path) -> Option<PathBuf> {
        self.shortcuts.borrow().get(link).cloned()
    }

    fn remove_shortcut(&self, link: &Path) -> Result<(), String> {
        self.note(format!(
            "shortcut-remove {}",
            link.file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned())
        ));
        self.shortcuts.borrow_mut().remove(link);
        Ok(())
    }

    fn remove_uninstall_entry(&self) -> Result<(), String> {
        self.step("uninstall-entry")
    }

    fn data_dir(&self) -> Option<PathBuf> {
        self.data.clone()
    }

    fn start_detached(&self, exe: &Path, args: &[String]) -> Result<(), String> {
        self.note(format!("start {} {}", exe.display(), args.join(" ")));
        Ok(())
    }

    fn delete_after_exit(&self, file: &Path) -> Result<(), String> {
        self.note(format!("delete {}", file.display()));
        Ok(())
    }

    fn remove_path(&self, path: &Path) -> Result<(), String> {
        if self.refuse_removal.borrow().as_deref() == Some(path) {
            return Err(format!("{}: held by another program", path.display()));
        }
        // As the real one: a missing path is success.
        let removed = if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        match removed {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        }
    }
}

/// Collects every event logged on the thread that runs [`lines_during`], one `message field=value` line each.
#[derive(Default)]
struct Collector(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for Collector {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        use std::fmt::Write as _;
        let mut line = String::new();
        event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
            if field.name() == "message" {
                let _ = write!(line, "{value:?} ");
            } else {
                let _ = write!(line, "{}={value:?} ", field.name());
            }
        });
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.trim_end().to_owned());
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Runs `run` and returns its value with the events it logged on this thread.
fn lines_during<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
    let collector = Collector::default();
    let lines = Arc::clone(&collector.0);
    let value = tracing::subscriber::with_default(collector, run);
    let lines = lines.lock().unwrap_or_else(PoisonError::into_inner).clone();
    (value, lines)
}

fn logged(lines: &[String], start: &str) -> bool {
    lines.iter().any(|line| line.starts_with(start))
}

fn uninstall(layout: &Layout, choice: Choice, quiet: bool, os: &FakeOs) -> (UninstallOutcome, Vec<String>) {
    lines_during(|| run_uninstall(layout, choice, quiet, os))
}

#[test]
fn a_held_setup_lock_stops_the_uninstall_before_any_change() {
    let scratch = Scratch::new("held");
    let layout = rust_install(&scratch);
    let before = (tree(layout.root()), tree(&scratch.data()));
    let mut os = FakeOs::new(&scratch);
    os.lock_held = true;
    os.processes = vec![10];
    os.icons_hidden = true;
    os.machine = MachineEntries {
        userinit_token: true,
        ..MachineEntries::default()
    };

    let (outcome, lines) = uninstall(&layout, Choice::DeleteSettings, false, &os);

    assert!(matches!(outcome, UninstallOutcome::Failed(_)), "{outcome:?}");
    assert_eq!(
        os.calls(),
        ["manifest", "lock"],
        "no process list, machine_entries, prompt or write follows a held lock"
    );
    assert!(logged(&lines, "setup already running"), "{lines:?}");
    assert_eq!((tree(layout.root()), tree(&scratch.data())), before);
}

#[test]
fn a_quiet_uninstall_keeps_the_data_and_removes_everything_else() {
    let scratch = Scratch::new("quiet");
    let layout = rust_install(&scratch);
    let data_before = tree(&scratch.data());
    let mut os = FakeOs::new(&scratch);
    os.processes = vec![10, 11];
    os.icons_hidden = true;
    os.machine = MachineEntries {
        userinit_token: true,
        power_overrides: true,
        userinit_backup: true,
        lock_screen: true,
    };

    let (outcome, lines) = uninstall(&layout, Choice::KeepSettings, true, &os);

    assert_eq!(outcome, UninstallOutcome::Removed);
    let root = scratch.root();
    assert_eq!(
        os.calls(),
        [
            "manifest".to_owned(),
            "lock".to_owned(),
            "processes".to_owned(),
            "stop [10, 11]".to_owned(),
            "icons-show".to_owned(),
            "run-value".to_owned(),
            "task".to_owned(),
            "machine-entries".to_owned(),
            "prompt".to_owned(),
            format!("gpu {}", root.display()),
            "folders".to_owned(),
            "uninstall-entry".to_owned(),
            "unlock".to_owned(),
        ],
        "the order of D-10"
    );
    assert_eq!(
        os.helper_at_prompt.get(),
        Some(true),
        "the elevated step runs before App is deleted"
    );
    assert_eq!(
        os.root_at_release.get(),
        Some(true),
        "the lock is released just before the root is deleted"
    );
    assert!(!root.exists(), "the root, Setup.lock included, is gone");
    assert_eq!(
        tree(&scratch.data()),
        data_before,
        "Keep Settings leaves the data folder"
    );
    assert!(logged(&lines, "uninstall started choice=keep-settings"), "{lines:?}");
    assert!(logged(&lines, "uninstall done"), "{lines:?}");
}

#[test]
fn delete_settings_also_removes_the_data_folder() {
    let scratch = Scratch::new("delete");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);

    let (outcome, lines) = uninstall(&layout, Choice::DeleteSettings, false, &os);

    assert_eq!(outcome, UninstallOutcome::Removed);
    assert!(!scratch.root().exists());
    assert!(
        !scratch.data().exists(),
        "the data folder is removed with Delete Settings"
    );
    assert!(scratch.0.join("Roaming").exists(), "and only that folder");
    assert!(logged(&lines, "uninstall started choice=delete-settings"), "{lines:?}");
}

#[test]
fn delete_settings_never_removes_a_folder_that_is_no_data_folder() {
    let scratch = Scratch::new("data-guard");
    let layout = rust_install(&scratch);
    let mut os = FakeOs::new(&scratch);
    // A data folder that is the root of the install, a relative path or a drive root is refused, never removed.
    for bad in [
        Some(scratch.root()),
        Some(PathBuf::from("Sucrose")),
        Some(PathBuf::from("/")),
        None,
    ] {
        os.data = bad;
        let again = rust_install(&scratch);
        let (outcome, _) = uninstall(&again, Choice::DeleteSettings, false, &os);
        assert!(
            matches!(outcome, UninstallOutcome::Failed(_)) || os.data.is_none(),
            "{outcome:?}"
        );
        assert!(
            scratch.data().exists(),
            "the real data folder of the scratch is untouched"
        );
        let _ = &layout;
    }
}

#[test]
fn no_rust_install_means_nothing_is_removed() {
    let scratch = Scratch::new("nothing");
    // A C# install: program folders and no App\files.json.
    let root = scratch.root();
    fs::create_dir_all(root.join("Sucrose.Launcher")).expect("a classic folder");
    fs::write(root.join("Sucrose.Launcher").join("Sucrose.Launcher.exe"), b"classic").expect("a classic program");
    fs::create_dir_all(scratch.data()).expect("a data folder");
    fs::write(scratch.data().join("Sucrose.json"), b"{}").expect("a settings file");
    let before = (tree(&root), tree(&scratch.data()));
    let mut os = FakeOs::new(&scratch);
    os.machine = MachineEntries {
        userinit_token: true,
        ..MachineEntries::default()
    };
    os.icons_hidden = true;

    for choice in [Choice::KeepSettings, Choice::DeleteSettings] {
        os.calls.borrow_mut().clear();
        let (outcome, lines) = uninstall(&Layout::new(&root), choice, true, &os);

        assert_eq!(outcome, UninstallOutcome::NotInstalled);
        assert_eq!(
            os.calls(),
            ["manifest"],
            "the existence check is the only call: no lock, process list, machine_entries, prompt or write"
        );
        assert!(logged(&lines, "uninstall not installed"), "{lines:?}");
        assert!(!logged(&lines, "uninstall started"), "{lines:?}");
        assert_eq!((tree(&root), tree(&scratch.data())), before);
    }
    // A root that does not exist at all is the same answer.
    os.calls.borrow_mut().clear();
    let (outcome, _) = uninstall(
        &Layout::new(scratch.0.join("Nowhere")),
        Choice::DeleteSettings,
        true,
        &os,
    );
    assert_eq!(outcome, UninstallOutcome::NotInstalled);
    assert_eq!(os.calls(), ["manifest"]);
}

#[test]
fn a_refused_prompt_continues_and_names_the_entry_left() {
    let scratch = Scratch::new("refused");
    let layout = rust_install(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.machine = MachineEntries {
        userinit_token: true,
        userinit_backup: true,
        ..MachineEntries::default()
    };
    os.userinit = Some(r"C:\WINDOWS\system32\userinit.exe,C:\Somewhere\App\sucrose.exe,".to_owned());
    *os.prompt.borrow_mut() = Err(ElevateError::UacRefused);

    let (outcome, lines) = uninstall(&layout, Choice::KeepSettings, false, &os);

    let UninstallOutcome::EntryLeft(details) = outcome else {
        panic!("a refused prompt leaves an entry: {outcome:?}");
    };
    assert!(details.contains("Userinit"), "the setting is named: {details}");
    assert!(
        details.contains(r"C:\WINDOWS\system32\userinit.exe,C:\Somewhere\App\sucrose.exe,"),
        "and its value: {details}"
    );
    assert!(
        details.contains("UserinitBackup"),
        "every entry left is named: {details}"
    );
    let calls = os.calls();
    for later in ["gpu", "folders", "uninstall-entry"] {
        assert!(
            calls.iter().any(|call| call.starts_with(later)),
            "{later} still runs after a refused prompt: {calls:?}"
        );
    }
    assert!(!scratch.root().exists(), "the root is removed anyway");
    assert!(logged(&lines, "uninstall entry left="), "{lines:?}");
    assert!(!logged(&lines, "uninstall done") || logged(&lines, "uninstall entry left="));
}

#[test]
fn no_prompt_is_asked_when_no_machine_entry_exists() {
    let scratch = Scratch::new("no-prompt");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);

    let (outcome, _) = uninstall(&layout, Choice::KeepSettings, true, &os);

    assert_eq!(outcome, UninstallOutcome::Removed);
    let calls = os.calls();
    assert!(calls.contains(&"machine-entries".to_owned()));
    assert!(!calls.contains(&"prompt".to_owned()), "no entry, no prompt: {calls:?}");
}

#[test]
fn gpu_values_under_the_root_are_removed_including_the_service_value() {
    let scratch = Scratch::new("gpu");
    let layout = rust_install(&scratch);
    let root = scratch.root();
    let mut os = FakeOs::new(&scratch);
    os.gpu_names = vec![
        root.join("App").join("sucrose.exe").to_string_lossy().into_owned(),
        root.join("App")
            .join("sucrose-portal.exe")
            .to_string_lossy()
            .into_owned(),
        scratch
            .0
            .join("Other")
            .join("sucrose.exe")
            .to_string_lossy()
            .into_owned(),
    ];

    let (outcome, _) = uninstall(&layout, Choice::KeepSettings, true, &os);

    assert_eq!(outcome, UninstallOutcome::Removed);
    assert!(
        os.calls().contains(&format!("gpu {}", root.display())),
        "the values are chosen by the install root, which holds the DESK-12 value of App\\sucrose.exe: {:?}",
        os.calls()
    );
    assert_eq!(
        *os.gpu_removed.borrow(),
        [
            root.join("App").join("sucrose.exe").to_string_lossy().into_owned(),
            root.join("App")
                .join("sucrose-portal.exe")
                .to_string_lossy()
                .into_owned(),
        ],
        "the service value and the Portal value go, the value of another folder stays"
    );
}

#[test]
fn shortcuts_that_point_elsewhere_are_kept() {
    let scratch = Scratch::new("shortcuts");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);
    let ours = scratch.desktop().join(SHORTCUT_NAME);
    let elsewhere = scratch.programs().join(SHORTCUT_NAME);
    os.shortcuts
        .borrow_mut()
        .insert(ours.clone(), scratch.root().join("App").join("sucrose.exe"));
    os.shortcuts
        .borrow_mut()
        .insert(elsewhere.clone(), scratch.0.join("Other").join("Sucrose.exe"));

    let (outcome, _) = uninstall(&layout, Choice::KeepSettings, true, &os);

    assert_eq!(outcome, UninstallOutcome::Removed);
    let removed: Vec<String> = os
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("shortcut-remove"))
        .collect();
    assert_eq!(
        removed,
        [format!("shortcut-remove {SHORTCUT_NAME}")],
        "only the one that points under the root"
    );
    assert!(!os.shortcuts.borrow().contains_key(&ours));
    assert!(os.shortcuts.borrow().contains_key(&elsewhere), "the other one stays");
}

#[test]
fn hidden_desktop_icons_are_shown_again() {
    let scratch = Scratch::new("icons");
    let layout = rust_install(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.icons_hidden = true;
    let _ = uninstall(&layout, Choice::KeepSettings, true, &os);
    assert!(os.calls().contains(&"icons-show".to_owned()), "{:?}", os.calls());

    let scratch = Scratch::new("icons-shown");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);
    let _ = uninstall(&layout, Choice::KeepSettings, true, &os);
    assert!(
        !os.calls().contains(&"icons-show".to_owned()),
        "icons that are shown are not touched"
    );
}

#[test]
fn a_failed_step_keeps_the_install_so_a_second_try_can_finish() {
    let scratch = Scratch::new("failed");
    let layout = rust_install(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.fail = Some("task");

    let (outcome, _) = uninstall(&layout, Choice::DeleteSettings, false, &os);

    assert!(matches!(outcome, UninstallOutcome::Failed(_)), "{outcome:?}");
    assert!(
        layout.manifest_path().is_file(),
        "the file list stays, so the install is still found"
    );
    assert!(scratch.data().exists(), "the data folder stays too");
    os.fail = None;
    let (again, _) = uninstall(&layout, Choice::DeleteSettings, false, &os);
    assert_eq!(again, UninstallOutcome::Removed);
}

#[test]
fn a_failed_removal_of_the_install_folder_keeps_the_file_list_and_the_entry() {
    let scratch = Scratch::new("root-held");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);
    let held = layout.app().join("sucrose-portal.exe");
    *os.refuse_removal.borrow_mut() = Some(held.clone());

    let (outcome, _) = uninstall(&layout, Choice::DeleteSettings, false, &os);

    assert!(matches!(outcome, UninstallOutcome::Failed(_)), "{outcome:?}");
    assert!(
        layout.manifest_path().is_file(),
        "the file list stays, so the install is found again"
    );
    assert!(held.is_file(), "the held file stays");
    let remaining = tree(layout.root());
    assert_eq!(
        remaining.keys().map(String::as_str).collect::<Vec<_>>(),
        ["App/files.json", "App/sucrose-portal.exe", "Setup.lock"],
        "everything else is gone, the file list and the lock are kept to the end"
    );
    let calls = os.calls();
    for later in ["folders", "uninstall-entry"] {
        assert!(
            !calls.iter().any(|call| call.starts_with(later)),
            "{later} must wait until the folders are gone: {calls:?}"
        );
    }
    assert!(
        !scratch.data().exists(),
        "Delete Settings removed the data folder first"
    );

    // The held file is free again: Try Again finds the install and finishes it.
    *os.refuse_removal.borrow_mut() = None;
    let (again, _) = uninstall(&layout, Choice::DeleteSettings, false, &os);
    assert_eq!(again, UninstallOutcome::Removed);
    assert!(!layout.root().exists());
    assert!(os.calls().contains(&"uninstall-entry".to_owned()));
}

#[test]
fn a_failed_removal_of_the_data_folder_keeps_the_whole_install() {
    let scratch = Scratch::new("data-held");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);
    *os.refuse_removal.borrow_mut() = Some(scratch.data());
    let before = tree(layout.root());

    let (outcome, _) = uninstall(&layout, Choice::DeleteSettings, false, &os);

    assert!(matches!(outcome, UninstallOutcome::Failed(_)), "{outcome:?}");
    assert_eq!(
        tree(layout.root()),
        before,
        "the data folder is tried first: the root is untouched"
    );
    assert!(!os.calls().contains(&"uninstall-entry".to_owned()));

    *os.refuse_removal.borrow_mut() = None;
    let (again, _) = uninstall(&layout, Choice::DeleteSettings, false, &os);
    assert_eq!(again, UninstallOutcome::Removed);
    assert!(!layout.root().exists());
    assert!(!scratch.data().exists(), "the data folder is offered again and removed");
}

#[test]
fn a_failed_uninstall_entry_keeps_the_file_list_so_a_second_try_can_finish() {
    let scratch = Scratch::new("entry-failed");
    let layout = rust_install(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.fail = Some("uninstall-entry");

    let (outcome, _) = uninstall(&layout, Choice::KeepSettings, false, &os);

    assert!(matches!(outcome, UninstallOutcome::Failed(_)), "{outcome:?}");
    assert!(
        layout.manifest_path().is_file(),
        "the file list stays, so the install is still found"
    );
    os.fail = None;
    let (again, _) = uninstall(&layout, Choice::KeepSettings, false, &os);
    assert_eq!(again, UninstallOutcome::Removed);
    assert!(!layout.root().exists());
}

#[test]
fn started_inside_the_root_it_relaunches_from_a_temporary_copy() {
    let scratch = Scratch::new("relaunch");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);
    let exe = layout.app().join("sucrose-setup.exe");
    let args = vec!["--uninstall".to_owned(), "--no-focus".to_owned()];

    let relaunched = relaunch_from_temp(&layout, &exe, &args, &scratch.temp(), &os).expect("the copy is made");

    assert!(relaunched);
    let copies: Vec<PathBuf> = fs::read_dir(scratch.temp())
        .expect("the temp folder")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    let name = copies[0].file_name().expect("a name").to_string_lossy().into_owned();
    assert!(name.starts_with(TEMP_COPY_PREFIX) && name.ends_with(".exe"), "{name}");
    assert_eq!(
        fs::read(&copies[0]).expect("the copy"),
        fs::read(&exe).expect("the original"),
        "the copy is the same file"
    );
    assert_eq!(
        os.calls(),
        [format!(
            "start {} --uninstall --no-focus --relaunched",
            copies[0].display()
        )],
        "the copy gets the same arguments plus --relaunched, and the first run takes no lock"
    );

    // A copy that was relaunched, or a setup that lies outside the root, starts nothing.
    let os = FakeOs::new(&scratch);
    let again = vec!["--uninstall".to_owned(), "--relaunched".to_owned()];
    assert!(!relaunch_from_temp(&layout, &exe, &again, &scratch.temp(), &os).expect("no copy"));
    let outside = scratch.temp().join("sucrose-setup.exe");
    fs::write(&outside, b"setup").expect("a setup outside");
    assert!(!relaunch_from_temp(&layout, &outside, &args, &scratch.temp(), &os).expect("no copy"));
    assert!(os.calls().is_empty(), "{:?}", os.calls());
}

#[test]
fn the_temporary_copy_is_deleted_after_exit() {
    let scratch = Scratch::new("copy-delete");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);
    let copy = scratch.temp().join(format!("{TEMP_COPY_PREFIX}1234.exe"));
    fs::write(&copy, b"copy").expect("a copy");

    assert!(delete_copy_after_exit(&layout, &copy, &os));
    assert_eq!(os.calls(), [format!("delete {}", copy.display())]);

    // Only a file named like a copy and outside the root is ever handed to the delete.
    let os = FakeOs::new(&scratch);
    for refused in [
        layout.app().join("sucrose-setup.exe"),
        layout.root().join(format!("{TEMP_COPY_PREFIX}1.exe")),
        scratch.temp().join("sucrose-setup.exe"),
    ] {
        assert!(!delete_copy_after_exit(&layout, &refused, &os), "{refused:?}");
    }
    assert!(os.calls().is_empty(), "{:?}", os.calls());
}

#[test]
fn a_second_uninstall_changes_nothing() {
    let scratch = Scratch::new("second");
    let layout = rust_install(&scratch);
    let os = FakeOs::new(&scratch);
    let (first, _) = uninstall(&layout, Choice::KeepSettings, true, &os);
    assert_eq!(first, UninstallOutcome::Removed);
    let data = tree(&scratch.data());
    os.calls.borrow_mut().clear();

    let (second, lines) = uninstall(&layout, Choice::DeleteSettings, true, &os);

    assert_eq!(second, UninstallOutcome::NotInstalled);
    assert_eq!(os.calls(), ["manifest"]);
    assert!(logged(&lines, "uninstall not installed"), "{lines:?}");
    assert_eq!(
        tree(&scratch.data()),
        data,
        "not even Delete Settings removes anything the second time"
    );
}

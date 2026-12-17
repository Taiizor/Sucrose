//! Installing over a C# install (SVC-04, D-04, D-05, D-09) on temp roots with a fake OS (D-08): the fake records every call and
//! no test touches a real process, startup entry, shortcut, registry value or elevation prompt. Every root lives below Cargo's
//! per-target scratch folder, named with the process id and removed on drop.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::Duration,
};

use sucrose_platform::{
    ElevateError,
    install::{InstallFolders, SHORTCUT_NAME, UninstallValue, UninstallValues, is_under},
};
use sucrose_setup::{
    install::{InstallError, InstallOs, InstallReport, Stage, run_install},
    layout::{CLASSIC_FOLDERS, Layout, REQUIRED_FILES},
};
use sucrose_update::package::{
    Package, PackageError, PackageManifest, append_payload, open_payload, read_trailer, write_payload,
    write_payload_with,
};

/// A scratch folder of this test process that starts empty and is removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("87-{tag}-{}", std::process::id()));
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

/// Which C# startup entries exist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Entries {
    priority: bool,
    task: bool,
    run: bool,
}

/// What the fake saw at the moment of the elevation prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AtPrompt {
    helper_exists: bool,
    classic_old_folders: usize,
    service_bytes: Vec<u8>,
}

/// What the engine asked of the OS; nothing here reaches a real process, entry, shortcut or prompt.
#[derive(Default)]
struct FakeOs {
    root: PathBuf,
    processes: Vec<(u32, PathBuf)>,
    entries: Cell<Entries>,
    /// The entry whose read cannot tell: "priority", "task" or "run".
    unreadable: Option<&'static str>,
    refuse_prompt: bool,
    /// The classic entry whose removal fails: "task" or "run".
    fail_remove: Option<&'static str>,
    /// True when writing the Rust task or Run value fails.
    fail_enable: bool,
    dies: bool,
    desktop: PathBuf,
    programs: PathBuf,
    asked: RefCell<Vec<PathBuf>>,
    stopped: RefCell<Vec<u32>>,
    calls: RefCell<Vec<String>>,
    shortcuts: RefCell<Vec<(PathBuf, PathBuf, PathBuf)>>,
    uninstall: RefCell<Vec<UninstallValues>>,
    gpu: RefCell<Vec<PathBuf>>,
    at_prompt: RefCell<Vec<AtPrompt>>,
    old_while_watching: RefCell<Vec<usize>>,
}

impl FakeOs {
    fn new(scratch: &Scratch) -> Self {
        Self {
            root: scratch.root(),
            desktop: scratch.0.join("Desktop"),
            programs: scratch.0.join("Programs"),
            ..Self::default()
        }
    }

    fn call(&self, text: String) {
        self.calls.borrow_mut().push(text);
    }

    fn called(&self, prefix: &str) -> usize {
        self.calls
            .borrow()
            .iter()
            .filter(|call| call.starts_with(prefix))
            .count()
    }

    fn read(&self, entry: &'static str, present: bool) -> Result<bool, String> {
        self.call(format!("read {entry}"));
        if self.unreadable == Some(entry) {
            Err("cannot tell".to_owned())
        } else {
            Ok(present)
        }
    }
}

/// How many folders of `root` are a classic folder renamed for a swap.
fn classic_old_folders(root: &Path) -> usize {
    fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.starts_with("Sucrose.") && name.contains(".old-")
                })
                .count()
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
        Ok(())
    }

    fn stop(&self, pids: &[u32]) -> Result<(), String> {
        self.stopped.borrow_mut().extend_from_slice(pids);
        Ok(())
    }

    fn start_service(&self, exe: &Path) -> Result<u32, String> {
        self.call(format!("start {}", exe.display()));
        fs::metadata(exe).map_err(|error| error.to_string())?;
        Ok(100 + u32::try_from(self.called("start")).unwrap_or(0))
    }

    fn alive_after(&self, _pid: u32, _window: Duration) -> bool {
        self.old_while_watching
            .borrow_mut()
            .push(classic_old_folders(&self.root));
        !self.dies
    }

    fn legacy_priority_exists(&self, launcher: &Path) -> Result<bool, String> {
        assert_eq!(
            launcher,
            self.root.join("Sucrose.Launcher").join("Sucrose.Launcher.exe"),
            "the Priority token is the Launcher of the root"
        );
        self.read("priority", self.entries.get().priority)
    }

    fn legacy_task_exists(&self) -> Result<bool, String> {
        self.read("task", self.entries.get().task)
    }

    fn legacy_run_value_exists(&self) -> Result<bool, String> {
        self.read("run", self.entries.get().run)
    }

    fn remove_legacy_run_value(&self) -> Result<(), String> {
        self.call("remove run".to_owned());
        if self.fail_remove == Some("run") {
            return Err("the registry refused".to_owned());
        }
        self.entries.set(Entries {
            run: false,
            ..self.entries.get()
        });
        Ok(())
    }

    fn remove_legacy_task(&self) -> Result<(), String> {
        self.call("remove task".to_owned());
        if self.fail_remove == Some("task") {
            return Err("the Task Scheduler refused".to_owned());
        }
        self.entries.set(Entries {
            task: false,
            ..self.entries.get()
        });
        Ok(())
    }

    fn enable_run_value(&self, exe: &Path) -> Result<(), String> {
        self.call(format!("enable run {}", exe.display()));
        if self.fail_enable {
            return Err("the registry refused".to_owned());
        }
        Ok(())
    }

    fn enable_task(&self, exe: &Path) -> Result<(), String> {
        self.call(format!("enable task {}", exe.display()));
        if self.fail_enable {
            return Err("the Task Scheduler refused".to_owned());
        }
        Ok(())
    }

    // The lock screen is off in every migration test: nothing is registered, so no refresh is ever asked.
    fn lock_screen_registered(&self) -> bool {
        false
    }

    fn installed_lock_dll_sha256(&self) -> Option<String> {
        None
    }

    fn refresh_lock_screen(&self, _helper: &Path) -> Result<(), ElevateError> {
        unreachable!("the lock screen is off, so no refresh is asked")
    }

    fn replace_legacy_priority(&self, helper: &Path) -> Result<(), ElevateError> {
        self.call(format!("prompt {}", helper.display()));
        self.at_prompt.borrow_mut().push(AtPrompt {
            helper_exists: helper.is_file(),
            classic_old_folders: classic_old_folders(&self.root),
            service_bytes: fs::read(self.root.join("App").join("sucrose.exe")).unwrap_or_default(),
        });
        if self.refuse_prompt {
            return Err(ElevateError::UacRefused);
        }
        self.entries.set(Entries {
            priority: false,
            ..self.entries.get()
        });
        Ok(())
    }

    fn remove_gpu_values_under(&self, folder: &Path) -> Result<Vec<String>, String> {
        self.gpu.borrow_mut().push(folder.to_path_buf());
        Ok(Vec::new())
    }

    fn shell_folders(&self) -> Result<InstallFolders, String> {
        Ok(InstallFolders {
            local_app_data: self.root.parent().expect("a parent").to_path_buf(),
            desktop: self.desktop.clone(),
            programs: self.programs.clone(),
        })
    }

    fn create_shortcut(&self, link: &Path, target: &Path, icon: &Path) -> Result<(), String> {
        self.shortcuts
            .borrow_mut()
            .push((link.to_path_buf(), target.to_path_buf(), icon.to_path_buf()));
        Ok(())
    }

    fn write_uninstall_entry(&self, values: &UninstallValues) -> Result<(), String> {
        self.uninstall.borrow_mut().push(values.clone());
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

fn leftovers(root: &Path) -> Vec<String> {
    fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.contains(".new-") || name.contains(".old-"))
                .collect()
        })
        .unwrap_or_default()
}

fn install(layout: &Layout, package: &mut MemoryPackage, os: &FakeOs) -> Result<InstallReport, InstallError> {
    run_install(layout, package, os, &mut |_| {})
}

/// A root with the 18 C# program folders (a program file in each) and one folder that is none of them.
fn classic_root(scratch: &Scratch) -> Layout {
    let layout = Layout::new(scratch.root());
    for name in CLASSIC_FOLDERS {
        let dir = layout.root().join(name);
        fs::create_dir_all(&dir).expect("a classic folder");
        fs::write(dir.join(format!("{name}.exe")), format!("classic {name}")).expect("a classic program");
    }
    let other = layout.root().join("Sucrose.Custom");
    fs::create_dir_all(&other).expect("a folder of the user");
    fs::write(other.join("keep.txt"), b"kept").expect("a file of the user");
    layout
}

fn classic_processes(root: &Path) -> Vec<(u32, PathBuf)> {
    vec![
        (11, root.join("Sucrose.Launcher").join("Sucrose.Launcher.exe")),
        (12, root.join("Sucrose.Update").join("Sucrose.Update.exe")),
        (13, root.join("Sucrose.Launcher2").join("other.exe")),
        (14, root.parent().expect("a parent").join("Elsewhere").join("x.exe")),
    ]
}

fn service(root: &Path) -> String {
    root.join("App").join("sucrose.exe").display().to_string()
}

#[test]
fn a_classic_install_with_a_task_becomes_app_with_the_rust_task() {
    let scratch = Scratch::new("task");
    let layout = classic_root(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.processes = classic_processes(layout.root());
    os.entries.set(Entries {
        task: true,
        ..Entries::default()
    });

    let report = install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the install");

    assert!(!report.replaced_previous, "there was no App before");
    let mut stopped = os.stopped.borrow().clone();
    stopped.sort_unstable();
    assert_eq!(stopped, [11, 12], "only processes inside the C# folders");
    assert_eq!(os.entries.get(), Entries::default(), "the C# task is gone");
    assert_eq!(os.called("remove task"), 1);
    assert_eq!(os.called(&format!("enable task {}", service(layout.root()))), 1);
    assert_eq!(os.called("enable run"), 0);
    assert_eq!(os.called("prompt"), 0, "no prompt for a task");
    let shortcuts = os.shortcuts.borrow();
    let links: Vec<PathBuf> = shortcuts.iter().map(|(link, _, _)| link.clone()).collect();
    assert_eq!(
        links,
        [os.desktop.join(SHORTCUT_NAME), os.programs.join(SHORTCUT_NAME)],
        "Desktop and Programs"
    );
    for (_, target, icon) in shortcuts.iter() {
        assert_eq!(target, &layout.service_exe());
        assert_eq!(icon, &layout.service_exe());
    }
    assert_eq!(os.uninstall.borrow().len(), 1);
    for name in CLASSIC_FOLDERS {
        assert!(!layout.root().join(name).exists(), "{name} is gone");
    }
    assert!(
        layout.root().join("Sucrose.Custom").join("keep.txt").is_file(),
        "a folder that is none of the 18 stays"
    );
    assert!(layout.service_exe().is_file());
    assert!(leftovers(layout.root()).is_empty(), "{:?}", leftovers(layout.root()));
    assert!(
        os.old_while_watching
            .borrow()
            .iter()
            .all(|count| *count == CLASSIC_FOLDERS.len()),
        "the C# folders are kept until the new service ran: {:?}",
        os.old_while_watching.borrow()
    );
}

#[test]
fn a_classic_install_reports_the_new_stages_in_run_order() {
    let scratch = Scratch::new("stages");
    let layout = classic_root(&scratch);
    let os = FakeOs::new(&scratch);
    os.entries.set(Entries {
        run: true,
        ..Entries::default()
    });
    let mut stages = Vec::new();

    run_install(&layout, &mut package("1.0.0.1", &files("v1")), &os, &mut |stage| {
        stages.push(stage)
    })
    .expect("the install");

    assert_eq!(
        stages,
        [
            Stage::Unpacking,
            Stage::Checking,
            Stage::Closing,
            Stage::ReplacingClassic,
            Stage::Finishing,
            Stage::MovingStartup,
            Stage::Shortcuts
        ]
    );
}

#[test]
fn a_classic_run_value_becomes_the_rust_run_value() {
    let scratch = Scratch::new("run");
    let layout = classic_root(&scratch);
    let os = FakeOs::new(&scratch);
    os.entries.set(Entries {
        run: true,
        ..Entries::default()
    });

    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the install");

    assert_eq!(os.entries.get(), Entries::default());
    assert_eq!(os.called("remove run"), 1);
    assert_eq!(os.called(&format!("enable run {}", service(layout.root()))), 1);
    assert_eq!(os.called("remove task"), 0);
    assert_eq!(os.called("enable task"), 0);
    assert_eq!(os.called("prompt"), 0, "no prompt for a Run value");
}

#[test]
fn a_classic_priority_token_is_replaced_through_one_prompt() {
    let scratch = Scratch::new("priority");
    let layout = classic_root(&scratch);
    let os = FakeOs::new(&scratch);
    os.entries.set(Entries {
        priority: true,
        ..Entries::default()
    });

    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the install");

    let helper = layout.app().join("sucrose-elevate.exe");
    assert_eq!(os.called("prompt"), 1, "one prompt");
    assert_eq!(
        os.called(&format!("prompt {}", helper.display())),
        1,
        "the helper of the swapped App"
    );
    assert_eq!(
        os.at_prompt.borrow().as_slice(),
        [AtPrompt {
            helper_exists: true,
            classic_old_folders: CLASSIC_FOLDERS.len(),
            service_bytes: b"sucrose.exe of v1".to_vec(),
        }],
        "after the swap and before the C# folders are deleted"
    );
    assert_eq!(os.entries.get(), Entries::default());
    assert_eq!(os.called("remove"), 0, "no other entry to remove");
    assert_eq!(os.called("enable"), 0, "the helper writes the Priority token itself");
    for name in CLASSIC_FOLDERS {
        assert!(!layout.root().join(name).exists(), "{name} is gone");
    }
}

#[test]
fn a_refused_prompt_rolls_the_whole_install_back() {
    let scratch = Scratch::new("refused");
    let layout = classic_root(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.refuse_prompt = true;
    os.entries.set(Entries {
        priority: true,
        ..Entries::default()
    });
    let before = tree(layout.root());

    let error = install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect_err("the prompt was refused");

    assert!(matches!(error, InstallError::PermissionRefused), "{error:?}");
    assert_eq!(
        tree(layout.root()),
        before,
        "the C# folders are as before and App is gone"
    );
    assert!(layout.root().join("Sucrose.Launcher").is_dir());
    assert!(!layout.app().exists());
    assert!(leftovers(layout.root()).is_empty(), "{:?}", leftovers(layout.root()));
    assert!(os.entries.get().priority, "the C# token is still there");
    assert_eq!(os.called("prompt"), 1);
    assert!(os.shortcuts.borrow().is_empty() && os.uninstall.borrow().is_empty() && os.gpu.borrow().is_empty());
}

#[test]
fn a_classic_entry_that_cannot_be_removed_after_the_token_was_replaced_does_not_roll_the_install_back() {
    // Priority and Scheduler: the token is replaced in one write that has no reverse, so a later failure must not leave "rolled back"
    // with the Rust token pointing at a removed App.
    let scratch = Scratch::new("priority-task-stays");
    let layout = classic_root(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.fail_remove = Some("task");
    os.entries.set(Entries {
        priority: true,
        task: true,
        ..Entries::default()
    });

    let report = install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the install stands");

    assert_eq!(report.version, "1.0.0.1");
    assert!(
        layout.app().join("sucrose.exe").is_file(),
        "App stays, the token points at it"
    );
    assert_eq!(os.called("prompt"), 1);
    assert_eq!(os.called("remove task"), 1, "the removal was tried");
    assert_eq!(
        os.entries.get(),
        Entries {
            priority: false,
            task: true,
            run: false
        },
        "the token is the Rust one, the classic task stays and starts nothing"
    );
    assert!(leftovers(layout.root()).is_empty(), "{:?}", leftovers(layout.root()));
}

#[test]
fn both_classic_removals_are_tried_and_a_failed_one_does_not_roll_the_install_back() {
    let scratch = Scratch::new("normal-run-stays");
    let layout = classic_root(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.fail_remove = Some("task");
    os.entries.set(Entries {
        task: true,
        run: true,
        ..Entries::default()
    });

    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the install stands");

    assert_eq!(os.called("enable task"), 1, "the mode is Scheduler");
    assert_eq!(os.called("remove task"), 1);
    assert_eq!(
        os.called("remove run"),
        1,
        "the Run value is removed although the task was not"
    );
    assert_eq!(
        os.entries.get(),
        Entries {
            priority: false,
            task: true,
            run: false
        }
    );
    assert!(layout.app().join("sucrose.exe").is_file());
}

#[test]
fn a_rust_entry_that_cannot_be_written_rolls_the_install_back_with_every_entry_as_before() {
    let scratch = Scratch::new("enable-fails");
    let layout = classic_root(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.fail_enable = true;
    os.entries.set(Entries {
        task: true,
        run: true,
        ..Entries::default()
    });
    let before = tree(layout.root());

    let error = install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect_err("the entry was refused");

    assert!(matches!(error, InstallError::RolledBack(_)), "{error:?}");
    assert_eq!(tree(layout.root()), before);
    assert_eq!(
        os.entries.get(),
        Entries {
            priority: false,
            task: true,
            run: true
        },
        "no classic entry was removed before the Rust one was written"
    );
    assert_eq!(os.called("remove"), 0);
}

#[test]
fn a_new_service_that_does_not_start_puts_the_classic_folders_back() {
    let scratch = Scratch::new("dies");
    let layout = classic_root(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.dies = true;
    os.entries.set(Entries {
        task: true,
        ..Entries::default()
    });
    let before = tree(layout.root());

    let error = install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect_err("the service ended");

    assert!(matches!(error, InstallError::RolledBack(_)), "{error:?}");
    assert_eq!(tree(layout.root()), before);
    assert!(leftovers(layout.root()).is_empty());
    assert!(os.entries.get().task, "the C# task is untouched");
    assert_eq!(os.called("remove") + os.called("enable") + os.called("prompt"), 0);
    assert!(os.shortcuts.borrow().is_empty() && os.uninstall.borrow().is_empty() && os.gpu.borrow().is_empty());
}

#[test]
fn the_uninstall_entry_has_the_legacy_values_and_the_quiet_flag() {
    let scratch = Scratch::new("uninstall");
    let layout = classic_root(&scratch);
    let os = FakeOs::new(&scratch);

    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the install");

    assert!(
        layout.app().join("sucrose-setup.exe").is_file(),
        "the uninstall string names a file that exists"
    );
    let values = os.uninstall.borrow();
    assert_eq!(values.len(), 1);
    let setup = layout.app().join("sucrose-setup.exe");
    let entries = values[0].entries();
    let text = |name: &str| {
        entries
            .iter()
            .find_map(|(key, value)| match value {
                UninstallValue::Text(text) if *key == name => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name} is a text value"))
    };
    assert_eq!(text("UninstallString"), format!("\"{}\" --uninstall", setup.display()));
    assert_eq!(
        text("QuietUninstallString"),
        format!("\"{}\" --uninstall -s", setup.display())
    );
    assert_eq!(text("DisplayVersion"), "1.0.0.1");
    assert_eq!(text("BundleVersion"), "1.0.0.1");
    assert_eq!(text("InstallLocation"), layout.root().display().to_string());
    assert_eq!(text("DisplayIcon"), layout.service_exe().display().to_string());
    assert_eq!(text("Publisher"), "Taiizor");
    assert_eq!(text("Contact"), "taiizor@vegalya.com");
    assert!(values[0].estimated_size_kb >= 1, "the size of the App folder in KB");
}

#[test]
fn a_second_run_over_a_migrated_install_converts_nothing() {
    let scratch = Scratch::new("twice");
    let layout = classic_root(&scratch);
    let os = FakeOs::new(&scratch);
    os.entries.set(Entries {
        task: true,
        ..Entries::default()
    });
    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the first install");
    let first = os.uninstall.borrow()[0].clone();
    os.calls.borrow_mut().clear();
    let mut stages = Vec::new();

    let report = run_install(&layout, &mut package("1.0.0.1", &files("v2")), &os, &mut |stage| {
        stages.push(stage)
    })
    .expect("the second install");

    assert!(report.replaced_previous, "App is swapped again");
    assert_eq!(
        fs::read(layout.service_exe()).expect("the service"),
        b"sucrose.exe of v2"
    );
    assert_eq!(
        os.called("remove") + os.called("enable") + os.called("prompt"),
        0,
        "{:?}",
        os.calls.borrow()
    );
    assert_eq!(os.called("read"), 3, "the three entries are read and none is there");
    assert!(
        !stages.contains(&Stage::ReplacingClassic) && !stages.contains(&Stage::MovingStartup),
        "{stages:?}"
    );
    assert_eq!(os.shortcuts.borrow().len(), 4, "the shortcuts are written again");
    let second = os.uninstall.borrow()[1].clone();
    assert_eq!(second, first, "the same values");
    assert_eq!(
        os.gpu.borrow().len(),
        CLASSIC_FOLDERS.len(),
        "no GPU value is looked for the second time"
    );
}

#[test]
fn the_gpu_values_under_the_classic_folders_are_removed_and_no_others() {
    let scratch = Scratch::new("gpu");
    let layout = classic_root(&scratch);
    // Only some of the 18 are on disk: the others are not asked for.
    for name in &CLASSIC_FOLDERS[3..] {
        fs::remove_dir_all(layout.root().join(name)).expect("a folder less");
    }
    let os = FakeOs::new(&scratch);

    install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect("the install");

    let asked: Vec<PathBuf> = os.gpu.borrow().clone();
    let expected: Vec<PathBuf> = CLASSIC_FOLDERS[..3]
        .iter()
        .map(|name| layout.root().join(name))
        .collect();
    assert_eq!(asked, expected);
    assert!(
        !asked.iter().any(|path| path == layout.root() || path == &layout.app()),
        "never the root or App"
    );
}

#[test]
fn an_unreadable_csharp_entry_stops_the_install_before_any_change() {
    let scratch = Scratch::new("unreadable");
    let layout = classic_root(&scratch);
    let mut os = FakeOs::new(&scratch);
    os.processes = classic_processes(layout.root());
    os.unreadable = Some("task");
    os.entries.set(Entries {
        run: true,
        ..Entries::default()
    });
    let before = tree(layout.root());

    let error = install(&layout, &mut package("1.0.0.1", &files("v1")), &os).expect_err("the task cannot be read");

    assert!(matches!(error, InstallError::StartupUnreadable("task")), "{error:?}");
    assert_eq!(tree(layout.root()), before, "nothing was renamed or written");
    assert!(leftovers(layout.root()).is_empty());
    assert!(
        os.stopped.borrow().is_empty() && os.asked.borrow().is_empty(),
        "no process was looked at or stopped"
    );
    assert_eq!(os.called("read"), 2, "priority, then the task: the read order of D-05");
    assert_eq!(
        os.calls
            .borrow()
            .iter()
            .filter(|call| !call.starts_with("read"))
            .count(),
        0
    );
    assert!(os.shortcuts.borrow().is_empty() && os.uninstall.borrow().is_empty() && os.gpu.borrow().is_empty());
    assert!(os.entries.get().run, "the C# Run value is untouched");
}

#[test]
fn the_classic_leftovers_of_a_setup_that_was_cut_off_are_put_back() {
    let scratch = Scratch::new("cutoff");
    let layout = Layout::new(scratch.root());
    let os = FakeOs::new(&scratch);
    // A cut-off swap: the Launcher folder was renamed, the Portal folder was renamed and made again by the user.
    let root = layout.root();
    fs::create_dir_all(root.join("Sucrose.Launcher.old-1-2-3")).expect("a renamed folder");
    fs::write(
        root.join("Sucrose.Launcher.old-1-2-3").join("Sucrose.Launcher.exe"),
        b"classic launcher",
    )
    .expect("a program");
    fs::create_dir_all(root.join("Sucrose.Portal.old-1-2-3")).expect("a stale folder");
    fs::create_dir_all(root.join("Sucrose.Portal")).expect("the folder that took its place");
    fs::write(
        root.join("Sucrose.Portal").join("Sucrose.Portal.exe"),
        b"classic portal",
    )
    .expect("a program");

    // The package does not match its list, so the run ends after the leftovers were dealt with.
    let error =
        install(&layout, &mut lying_package("1.0.0.1", &files("v1"), "sucrose.exe"), &os).expect_err("a lying package");

    assert!(matches!(error, InstallError::Package(_)), "{error:?}");
    assert_eq!(
        fs::read(root.join("Sucrose.Launcher").join("Sucrose.Launcher.exe")).expect("put back"),
        b"classic launcher"
    );
    assert_eq!(
        fs::read(root.join("Sucrose.Portal").join("Sucrose.Portal.exe")).expect("kept"),
        b"classic portal"
    );
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));
}

/// Every Rust source file below `dir`.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a source folder").filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn the_legacy_entries_are_touched_only_by_the_setup() {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for app in ["sucrose", "sucrose-portal"] {
        sources(&apps.join(app).join("src"), &mut files);
    }
    assert!(
        files.len() > 10,
        "the service and the Portal sources were found: {}",
        files.len()
    );
    for file in files {
        let text = fs::read_to_string(&file).expect("a source file");
        for name in [
            "remove_legacy_run_value",
            "remove_legacy_scheduler_task",
            "UserinitReplaceLegacy",
        ] {
            assert!(
                !text.contains(name),
                "{} names {name}: only the setup may touch the C# entries",
                file.display()
            );
        }
    }
}

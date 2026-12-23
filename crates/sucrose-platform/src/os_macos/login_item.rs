//! Start at login (D-07, D-50): the login item inside `Sucrose.app` (SMAppService) and, when macOS does not accept it
//! or the program runs outside a bundle, Sucrose's own file in `~/Library/LaunchAgents`. What to do is decided in
//! `login_mac.rs`. Entries of the C# app are never looked for.
//!
//! SMAppService asks a system daemon and a call can take long, so every function here runs on the service's startup
//! workers (`startup-change` for a change, `startup-legacy` for a read and the repair), never on its loop thread.
//! SMAppService is not a main-thread class. SMAppService answers for the bundle of the running process, which is why
//! the `exe` a caller passes is the service's own.

use std::{
    ffi::CString,
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSString, NSURL};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::{
    PlatformError,
    autostart::{self, AutostartState, BUNDLED_AGENT_FILE, EntryKind},
    login_mac::{self, ItemStatus, Keep, Named, Repair},
};

/// A registration since the last look started the item: see [`take_new_login_item`].
static NEW_ITEM: AtomicBool = AtomicBool::new(false);

/// One change or repair at a time: each reads what is there and then writes.
static ENTRIES: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    ENTRIES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The `.app` the program `exe` runs from, when it is `…/X.app/Contents/MacOS/…` and the bundle carries the login
/// item.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let in_app = macos.ends_with("Contents/MacOS") && app.extension().is_some_and(|extension| extension == "app");
    let carries_item = contents.join("Library/LaunchAgents").join(BUNDLED_AGENT_FILE).is_file();
    (in_app && carries_item).then(|| app.to_path_buf())
}

/// The login item inside the running app.
fn item() -> Retained<SMAppService> {
    let name = NSString::from_str(BUNDLED_AGENT_FILE);
    // SAFETY: `agentServiceWithPlistName:` takes one NSString, which outlives the call, and returns an object that is
    // retained here. SMAppService is not a main-thread class.
    unsafe { SMAppService::agentServiceWithPlistName(&name) }
}

fn status_of(item: &SMAppService) -> ItemStatus {
    // SAFETY: `status` takes no argument and only reads.
    ItemStatus::of_code(unsafe { item.status() }.0)
}

/// What macOS says about the item inside the app `exe` runs from; `None` outside a bundle, where macOS is not asked.
fn bundled_status(exe: &Path) -> Option<ItemStatus> {
    bundle_of(exe)?;
    Some(status_of(&item()))
}

/// Asks macOS to register the item and says what it then is. An item that is registered already, or that waits for the
/// person's approval, is answered with an error, so the status decides and the error is only logged.
fn register(item: &SMAppService) -> ItemStatus {
    // SAFETY: `registerAndReturnError:` takes only the error slot the binding provides.
    if let Err(error) = unsafe { item.registerAndReturnError() } {
        tracing::info!(
            code = error.code(),
            domain = %error.domain(),
            "macOS answered the registration of the login item with an error"
        );
    }
    status_of(item)
}

/// Takes the registration back.
fn unregister(item: &SMAppService) -> Result<(), PlatformError> {
    // SAFETY: `unregisterAndReturnError:` takes only the error slot the binding provides.
    unsafe { item.unregisterAndReturnError() }.map_err(|error| PlatformError::Failed {
        context: "login item",
        // The domain and the code, not the description, which may name a path.
        message: format!("{} {}", error.domain(), error.code()),
    })
}

/// The user's home folder.
fn home() -> Result<PathBuf, PlatformError> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .ok_or(PlatformError::Unsupported("the home folder"))
}

/// Whether the volume of `path` is mounted read-only; `false` when the OS cannot say.
fn read_only(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let mut found = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is a NUL-terminated string and `found` is room for one `statvfs`, both alive for the call.
    if unsafe { libc::statvfs(path.as_ptr(), found.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: `statvfs` returned 0, so it filled the structure.
    let found = unsafe { found.assume_init() };
    found.f_flag & libc::ST_RDONLY != 0
}

/// Why nothing may be registered while the data folder is overridden in this process.
fn scratch_refusal() -> Option<&'static str> {
    login_mac::data_override_refusal(std::env::var_os(sucrose_core::paths::DATA_DIR_ENV).as_deref())
}

/// Why nothing may be registered for `exe`.
fn refusal(exe: &Path) -> Option<&'static str> {
    scratch_refusal().or_else(|| login_mac::place_refusal(exe, read_only(exe)))
}

/// Whose program the file starts. Only a program that is known to be gone counts as gone.
fn named_by_the_file(home: &Path, exe: &Path) -> Named {
    if autostart::entry_state(EntryKind::LaunchAgent, home, exe).entry_present {
        return Named::This;
    }
    let program = std::fs::read_to_string(autostart::entry_path(EntryKind::LaunchAgent, home))
        .ok()
        .and_then(|text| login_mac::launch_agent_program(&text));
    match program {
        Some(program) if matches!(program.try_exists(), Ok(false)) => Named::Gone,
        _ => Named::Another,
    }
}

/// Whether macOS says "Allow in the Background" is off for the file in the user's folder.
fn file_turned_off(home: &Path) -> bool {
    NSURL::from_file_path(autostart::entry_path(EntryKind::LaunchAgent, home)).is_some_and(|url| {
        // SAFETY: `statusForLegacyURL:` takes one file URL, which outlives the call, and only reads.
        let status = unsafe { SMAppService::statusForLegacyURL(&url) };
        status == SMAppServiceStatus::RequiresApproval
    })
}

/// What the file says: there when it starts `exe`, and turned off when macOS says so.
fn file_state(home: &Path, exe: &Path) -> AutostartState {
    let mut state = autostart::entry_state(EntryKind::LaunchAgent, home, exe);
    state.disabled_by_os = state.entry_present && file_turned_off(home);
    state
}

/// Turns start at login on: the item inside the app when macOS accepts it, else the file. After it there is one of the
/// two.
pub(crate) fn enable_autostart(exe: &Path) -> Result<(), PlatformError> {
    let failed = |message: &str| PlatformError::Failed {
        context: "startup entry",
        message: message.to_owned(),
    };
    if !exe.is_absolute() {
        return Err(failed("the executable path is not absolute"));
    }
    if let Some(reason) = refusal(exe) {
        return Err(failed(reason));
    }
    let home = home()?;
    let _one = one_at_a_time();
    autoreleasepool(|_| {
        let stood_in = autostart::entry_stands_in(&home);
        let item = bundle_of(exe).map(|_| item());
        let before = item.as_deref().map(status_of);
        // The item may have been unregistered a moment ago (startup off and on again), which macOS finishes later.
        let after = item
            .as_deref()
            .map(|item| login_mac::register_with_retries(|| register(item), thread::sleep));
        match login_mac::plan_enable(item.is_some(), after) {
            Keep::Bundled => {
                autostart::remove_entry(EntryKind::LaunchAgent, &home)?;
                if let (Some(before), Some(after)) = (before, after) {
                    note_registration(before, after, stood_in);
                }
                tracing::info!(status = ?after, "start at login: the login item inside the app is kept");
            }
            Keep::File => {
                // Whatever macOS kept of the refused item goes, so it cannot start a second Sucrose later.
                if let Some(Err(error)) = item.as_deref().map(unregister) {
                    tracing::debug!(%error, "there was no login item to take back");
                }
                autostart::write_entry(EntryKind::LaunchAgent, &home, exe)?;
                tracing::info!(status = ?after, "start at login: the LaunchAgent file in the user's folder is kept");
            }
        }
        Ok(())
    })
}

/// Remembers a registration that starts the item, for the service to watch for its login start. `stood_in`: a file
/// stood in for the item until now.
fn note_registration(before: ItemStatus, after: ItemStatus, stood_in: bool) {
    if login_mac::starts_at_registration(before, after, stood_in) {
        NEW_ITEM.store(true, Ordering::SeqCst);
    }
}

/// Whether a registration since the last call started the item.
pub(crate) fn take_new_login_item() -> bool {
    NEW_ITEM.swap(false, Ordering::SeqCst)
}

/// For an item macOS calls enabled and did not start: it is unregistered and the LaunchAgent file, marked as its
/// stand-in, takes its place. An item that was turned off or unregistered meanwhile is left as it is.
pub(crate) fn replace_item_with_file(exe: &Path) -> Result<(), PlatformError> {
    let home = home()?;
    let _one = one_at_a_time();
    autoreleasepool(|_| {
        if bundle_of(exe).is_none() {
            return Ok(());
        }
        let item = item();
        if status_of(&item) != ItemStatus::Enabled {
            return Ok(());
        }
        unregister(&item)?;
        autostart::write_stand_in_entry(&home, exe)?;
        tracing::warn!(
            reason = "macOS calls the item enabled and no login start came from it",
            status_now = ?status_of(&item),
            "start at login: the LaunchAgent file in the user's folder takes the place of the login item inside the app"
        );
        Ok(())
    })
}

/// Turns start at login off: whichever entry is there goes.
pub(crate) fn disable_autostart() -> Result<(), PlatformError> {
    let home = home()?;
    let _one = one_at_a_time();
    autoreleasepool(|_| {
        let file = autostart::remove_entry(EntryKind::LaunchAgent, &home);
        let bundled = match std::env::current_exe().ok().and_then(|exe| bundle_of(&exe)) {
            Some(_) => {
                let item = item();
                match status_of(&item) {
                    ItemStatus::Enabled | ItemStatus::NeedsApproval => unregister(&item),
                    ItemStatus::NotRegistered | ItemStatus::NotFound => Ok(()),
                }
            }
            None => Ok(()),
        };
        file.and(bundled)
    })
}

/// The state of Sucrose's own entry for `exe`.
pub(crate) fn autostart_state(exe: &Path) -> AutostartState {
    let Ok(home) = home() else {
        return AutostartState::default();
    };
    autoreleasepool(|_| {
        login_mac::entry_of(
            bundled_status(exe),
            file_state(&home, exe),
            autostart::entry_stands_in(&home),
        )
    })
}

/// At the service's start: a file beside a registered item goes; while Normal is stored, a file that stands in place of
/// the item gives way to it when macOS takes it now, and a file whose program is gone is written again. A file that is
/// marked as the stand-in of an item that did not start stays, as every file does in a service a login start made.
/// Nothing is done while the data folder is overridden: the entries belong to the person's own Sucrose.
pub(crate) fn repair_autostart(exe: &Path, normal_stored: bool) {
    if let Some(reason) = scratch_refusal() {
        tracing::info!(reason, "start at login: the entries are not looked after");
        return;
    }
    let Ok(home) = home() else {
        return;
    };
    let _one = one_at_a_time();
    autoreleasepool(|_| {
        if !autostart::entry_path(EntryKind::LaunchAgent, &home).exists() {
            return;
        }
        let file = AutostartState {
            entry_present: true,
            disabled_by_os: file_turned_off(&home),
            legacy_entry: false,
        };
        let named = named_by_the_file(&home, exe);
        let from_login = std::env::args_os().any(|argument| argument == autostart::FROM_LOGIN_FLAG);
        let stands_in = autostart::entry_stands_in(&home);
        let status = bundled_status(exe);
        let repair = login_mac::plan_repair(status, file, named, normal_stored, !from_login && !stands_in);
        tracing::info!(
            ?status,
            ?named,
            stands_in,
            from_login,
            turned_off = file.disabled_by_os,
            ?repair,
            "start at login: a LaunchAgent file is in the user's folder"
        );
        match repair {
            Repair::Nothing => {}
            Repair::RemoveFile => report(
                autostart::remove_entry(EntryKind::LaunchAgent, &home),
                "start at login: the file beside the login item inside the app was removed",
            ),
            Repair::UseItem => {
                if !use_item(exe, &home) && named == Named::Gone {
                    rewrite_file(exe, &home);
                }
            }
            Repair::RewriteFile => rewrite_file(exe, &home),
        }
    });
}

/// Logs how a repair of the file went.
fn report(done: Result<(), PlatformError>, what: &'static str) {
    match done {
        Ok(()) => tracing::info!("{what}"),
        Err(error) => tracing::warn!(%error, "start at login: the file could not be put right"),
    }
}

/// Asks for the item inside the app again and removes the file when macOS takes it. One attempt: nothing was
/// unregistered just before. `false` when the file stays the entry.
fn use_item(exe: &Path, home: &Path) -> bool {
    if refusal(exe).is_some() {
        return false;
    }
    let item = item();
    let before = status_of(&item);
    let after = register(&item);
    if !after.is_registered() {
        // Whatever macOS kept of the refused item goes, so it cannot start a second Sucrose later.
        if let Err(error) = unregister(&item) {
            tracing::debug!(%error, "there was no login item to take back");
        }
        return false;
    }
    report(
        autostart::remove_entry(EntryKind::LaunchAgent, home),
        "start at login: macOS takes the login item inside the app now, the file was removed",
    );
    // A file that stands in never gets here: it does not go back to the item.
    note_registration(before, after, false);
    true
}

/// Writes the file again for `exe`, in place of a program that is gone.
fn rewrite_file(exe: &Path, home: &Path) {
    match refusal(exe) {
        Some(reason) => tracing::info!(
            reason,
            "start at login: the file names another place and is left as it is"
        ),
        None => report(
            autostart::write_entry(EntryKind::LaunchAgent, home, exe),
            "start at login: the file named another place and was written again",
        ),
    }
}

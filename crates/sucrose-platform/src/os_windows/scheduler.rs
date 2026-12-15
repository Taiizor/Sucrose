//! Scheduler startup on Windows (TRAY-04, D-35): the Task Scheduler task `\Sucrose\Sucrose.Service`, written for the
//! current user through the Task Scheduler COM interfaces. The task starts the service's own executable with no
//! arguments, with its folder as working directory, when this user signs in; it runs at the limited run level with an
//! interactive token and no stored password, so it never asks for administrator permission. The task of the C# app
//! (`\Sucrose\Autorun for Sucrose`) is never changed, and the `\Sucrose` folder is never removed: every function here turns
//! the name it is given into a [`TaskName`] before it opens a session, a `TaskName` exists only for a name
//! [`scheduler_task_parts`] accepts (Sucrose's own task, never the C# one in any spelling) or, through
//! [`delete_legacy_task`] alone, for the one fixed C# name, and the calls that name a folder or a task take the name from
//! it. [`delete_legacy_task`] is reached only through the install module, which only the setup calls (D-05).

use std::path::Path;

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, RPC_E_CHANGED_MODE, VARIANT_BOOL},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            TaskScheduler::{
                IExecAction, ILogonTrigger, IRegisteredTask, ITaskFolder, ITaskService, TASK_ACTION_EXEC,
                TASK_CREATE_OR_UPDATE, TASK_INSTANCES_IGNORE_NEW, TASK_LOGON_INTERACTIVE_TOKEN, TASK_RUNLEVEL_LUA,
                TASK_TRIGGER_LOGON, TaskScheduler,
            },
            Variant::VARIANT,
        },
    },
    core::{BSTR, HRESULT, Interface},
};

use self::name::TaskName;
use super::os_error;
use crate::{
    PlatformError,
    autostart::{AutostartState, SCHEDULER_TASK_DESCRIPTION, scheduler_action_matches, scheduler_exe_text},
};

/// The root folder of the Task Scheduler.
const ROOT: &str = "\\";

/// The checked task name, in a module of its own so that its fields cannot be filled in from outside it.
mod name {
    use crate::{PlatformError, autostart::scheduler_task_parts};

    /// A task name that passed [`scheduler_task_parts`]: the folder and the name of a task Sucrose owns. [`Self::parse`]
    /// is the only way to get one, and the calls that name a folder or a task take a `&TaskName`, so the Task Scheduler
    /// is never asked about a name that was not checked. The check needs no session, so its test touches no task.
    pub(super) struct TaskName<'a> {
        folder: &'a str,
        leaf: &'a str,
    }

    impl<'a> TaskName<'a> {
        /// The checked form of `name`, or why it is refused.
        pub(super) fn parse(name: &'a str) -> Result<Self, PlatformError> {
            let (folder, leaf) = scheduler_task_parts(name)?;
            Ok(Self { folder, leaf })
        }

        /// The one task of the C# app, by its fixed name: the only way to a [`TaskName`] that [`scheduler_task_parts`] refuses. It
        /// exists for `delete_legacy_task` alone.
        pub(super) fn legacy() -> Self {
            let (folder, leaf) = crate::autostart::LEGACY_SCHEDULER_TASK
                .rsplit_once('\\')
                .unwrap_or(("\\", crate::autostart::LEGACY_SCHEDULER_TASK));
            Self { folder, leaf }
        }

        /// The folder of the task, for example `\Sucrose`.
        pub(super) fn folder(&self) -> &'a str {
            self.folder
        }

        /// The name of the task inside its folder.
        pub(super) fn leaf(&self) -> &'a str {
            self.leaf
        }
    }
}

/// COM on the calling thread for the length of one call, paired with the connection to the Task Scheduler. A thread that
/// is a multi-threaded apartment already keeps it: the Task Scheduler interfaces work in either.
struct Session {
    /// Dropped first: every COM object of the call is released before COM is uninitialised.
    service: ITaskService,
    _com: Com,
}

/// Whether this call initialised COM and so has to pair it with `CoUninitialize`.
struct Com {
    owned: bool,
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: pairs the successful CoInitializeEx of `Session::open` on this thread; the COM objects of the call
            // are fields declared before this one in `Session`, or locals of functions that hold the session, so they
            // are released first.
            unsafe { CoUninitialize() };
        }
    }
}

impl Session {
    /// Initialises COM and connects to the Task Scheduler of this machine as this user.
    fn open() -> Result<Self, PlatformError> {
        // SAFETY: no pointer is passed; a success (S_OK or S_FALSE) is paired with the CoUninitialize in `Com::drop`.
        let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let com = if init.is_ok() {
            Com { owned: true }
        } else if init == RPC_E_CHANGED_MODE {
            Com { owned: false }
        } else {
            return Err(os_error(
                "initialising COM for the Task Scheduler",
                &windows::core::Error::from(init),
            ));
        };
        // SAFETY: COM is initialised on this thread; `TaskScheduler` is the documented class of `ITaskService`.
        let service: ITaskService = unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }
            .map_err(|error| os_error("creating the Task Scheduler service", &error))?;
        let empty = VARIANT::default();
        // SAFETY: `service` is a live interface and the four arguments are valid empty variants, which mean the local
        // machine and the current user.
        unsafe { service.Connect(&empty, &empty, &empty, &empty) }
            .map_err(|error| os_error("connecting to the Task Scheduler", &error))?;
        Ok(Self { service, _com: com })
    }

    /// The folder of the task `name` (for example `\Sucrose`), `None` when it does not exist.
    fn folder(&self, name: &TaskName<'_>) -> Result<Option<ITaskFolder>, PlatformError> {
        // SAFETY: `service` is a live interface and the argument is an owned BSTR that outlives the call.
        match unsafe { self.service.GetFolder(&BSTR::from(name.folder())) } {
            Ok(folder) => Ok(Some(folder)),
            Err(error) if is_missing(error.code()) => Ok(None),
            Err(error) => Err(os_error("opening the task folder", &error)),
        }
    }

    /// The folder of the task `name`, created under the root when it is missing. It is never removed.
    fn folder_or_create(&self, name: &TaskName<'_>) -> Result<ITaskFolder, PlatformError> {
        if let Some(folder) = self.folder(name)? {
            return Ok(folder);
        }
        // SAFETY: `service` is a live interface and the argument is an owned BSTR that outlives the call.
        let root = match unsafe { self.service.GetFolder(&BSTR::from(ROOT)) } {
            Ok(root) => root,
            Err(error) if is_missing(error.code()) => {
                return Err(PlatformError::Unsupported("the Task Scheduler root folder"));
            }
            Err(error) => return Err(os_error("opening the task folder", &error)),
        };
        let sub = name.folder().trim_start_matches('\\');
        // SAFETY: `root` is a live interface; the name is an owned BSTR and an empty variant asks for the default
        // security descriptor of the folder.
        unsafe { root.CreateFolder(&BSTR::from(sub), &VARIANT::default()) }
            .map_err(|error| os_error("creating the task folder", &error))
    }

    /// The current user as `DOMAIN\user`, as the Task Scheduler itself names the connected user.
    fn user(&self) -> Result<String, PlatformError> {
        // SAFETY: `service` is a live interface; both calls only return a BSTR.
        let (user, domain) = unsafe { (self.service.ConnectedUser(), self.service.ConnectedDomain()) };
        let user = user.map_err(|error| os_error("reading the current user", &error))?;
        let domain = domain.map_err(|error| os_error("reading the current domain", &error))?;
        Ok(if domain.is_empty() {
            user.to_string()
        } else {
            format!("{domain}\\{user}")
        })
    }
}

fn is_missing(code: HRESULT) -> bool {
    code == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) || code == HRESULT::from_win32(ERROR_PATH_NOT_FOUND.0)
}

/// The task `name` in its `folder`, `None` when it does not exist.
fn task_in(folder: &ITaskFolder, name: &TaskName<'_>) -> Result<Option<IRegisteredTask>, PlatformError> {
    // SAFETY: `folder` is a live interface and the name is an owned BSTR that outlives the call.
    match unsafe { folder.GetTask(&BSTR::from(name.leaf())) } {
        Ok(task) => Ok(Some(task)),
        Err(error) if is_missing(error.code()) => Ok(None),
        Err(error) => Err(os_error("reading the startup task", &error)),
    }
}

/// The Task Scheduler's boolean for `value`.
fn variant_bool(value: bool) -> VARIANT_BOOL {
    VARIANT_BOOL::from(value)
}

/// Writes the task `name` for `exe` (create or update).
pub(super) fn register(name: &str, exe: &Path) -> Result<(), PlatformError> {
    // The check of the name comes before the session and everything else.
    let name = TaskName::parse(name)?;
    if !exe.is_absolute() {
        return Err(PlatformError::Failed {
            context: "startup task",
            message: "the executable path is not absolute".to_owned(),
        });
    }
    let program = scheduler_exe_text(exe)?;
    let working_directory = Path::new(program).parent().and_then(Path::to_str).unwrap_or_default();
    let session = Session::open()?;
    let user = session.user()?;

    // The folder is created only when it is missing, and never removed.
    let folder = session.folder_or_create(&name)?;

    // SAFETY: `service` is a live interface; flags are 0 as the documentation requires.
    let definition = unsafe { session.service.NewTask(0) }.map_err(|error| os_error("creating a task", &error))?;
    let step = |what: &'static str| move |error: windows::core::Error| os_error(what, &error);

    // SAFETY: every interface below is a live COM object obtained from `definition` in this function, every BSTR is an
    // owned value that outlives its call, and no pointer is kept after the calls return.
    unsafe {
        definition
            .RegistrationInfo()
            .map_err(step("reading the task registration"))?
            .SetDescription(&BSTR::from(SCHEDULER_TASK_DESCRIPTION))
            .map_err(step("setting the task description"))?;

        let trigger: ILogonTrigger = definition
            .Triggers()
            .map_err(step("reading the task triggers"))?
            .Create(TASK_TRIGGER_LOGON)
            .map_err(step("adding the logon trigger"))?
            .cast()
            .map_err(step("reading the logon trigger"))?;
        trigger
            .SetUserId(&BSTR::from(user.as_str()))
            .map_err(step("setting the trigger user"))?;

        let action: IExecAction = definition
            .Actions()
            .map_err(step("reading the task actions"))?
            .Create(TASK_ACTION_EXEC)
            .map_err(step("adding the action"))?
            .cast()
            .map_err(step("reading the action"))?;
        action
            .SetPath(&BSTR::from(program))
            .map_err(step("setting the action path"))?;
        if !working_directory.is_empty() {
            action
                .SetWorkingDirectory(&BSTR::from(working_directory))
                .map_err(step("setting the working directory"))?;
        }

        let settings = definition.Settings().map_err(step("reading the task settings"))?;
        settings
            .SetDisallowStartIfOnBatteries(variant_bool(false))
            .map_err(step("setting the battery rule"))?;
        settings
            .SetStopIfGoingOnBatteries(variant_bool(false))
            .map_err(step("setting the battery rule"))?;
        settings
            .SetExecutionTimeLimit(&BSTR::from("PT0S"))
            .map_err(step("setting the time limit"))?;
        settings
            .SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW)
            .map_err(step("setting the instance rule"))?;
        settings
            .SetEnabled(variant_bool(true))
            .map_err(step("enabling the task"))?;

        let principal = definition.Principal().map_err(step("reading the task principal"))?;
        principal
            .SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)
            .map_err(step("setting the logon type"))?;
        principal
            .SetRunLevel(TASK_RUNLEVEL_LUA)
            .map_err(step("setting the run level"))?;

        let user_id = VARIANT::from(BSTR::from(user.as_str()));
        folder
            .RegisterTaskDefinition(
                &BSTR::from(name.leaf()),
                &definition,
                TASK_CREATE_OR_UPDATE.0,
                &user_id,
                &VARIANT::default(),
                TASK_LOGON_INTERACTIVE_TOKEN,
                &VARIANT::default(),
            )
            .map_err(step("registering the task"))?;
    }
    Ok(())
}

/// Removes the task `name`; a missing task or folder is success.
pub(super) fn remove(name: &str) -> Result<(), PlatformError> {
    // The check of the name comes before the session.
    remove_task(&TaskName::parse(name)?)
}

/// Removes the C# app's task `\Sucrose\Autorun for Sucrose` (never its folder); a missing task or folder is success. This is the
/// only call that reaches that name, it takes no parameter, and only the setup calls it through the install module (D-05).
pub(super) fn delete_legacy_task() -> Result<(), PlatformError> {
    remove_task(&TaskName::legacy())
}

/// Deletes the checked task `name`.
fn remove_task(name: &TaskName<'_>) -> Result<(), PlatformError> {
    let session = Session::open()?;
    let Some(folder) = session.folder(name)? else {
        return Ok(());
    };
    // SAFETY: `folder` is a live interface; the name is an owned BSTR and the flags are 0.
    match unsafe { folder.DeleteTask(&BSTR::from(name.leaf()), 0) } {
        Ok(()) => Ok(()),
        Err(error) if is_missing(error.code()) => Ok(()),
        Err(error) => Err(os_error("removing the startup task", &error)),
    }
}

/// Whether a task named `name` exists, whatever it starts: a missing task or folder is `Ok(false)`, and anything the
/// Task Scheduler cannot answer is an error, never "absent".
pub(super) fn exists(name: &str) -> Result<bool, PlatformError> {
    let name = TaskName::parse(name)?;
    let session = Session::open()?;
    let Some(folder) = session.folder(&name)? else {
        return Ok(false);
    };
    Ok(task_in(&folder, &name)?.is_some())
}

/// What the Task Scheduler says about the task `name` for `exe`: present when its first action starts `exe`, disabled
/// when the task is not enabled. Anything unreadable counts as absent; [`exists`] is the read that can say "cannot tell".
pub(super) fn state(name: &str, exe: &Path) -> AutostartState {
    match read_state(name, exe) {
        Ok(state) => state,
        Err(error) => {
            tracing::debug!(%error, "the startup task cannot be read");
            AutostartState::default()
        }
    }
}

fn read_state(name: &str, exe: &Path) -> Result<AutostartState, PlatformError> {
    let name = TaskName::parse(name)?;
    let session = Session::open()?;
    let Some(folder) = session.folder(&name)? else {
        return Ok(AutostartState::default());
    };
    let Some(task) = task_in(&folder, &name)? else {
        return Ok(AutostartState::default());
    };
    // SAFETY: `task` is a live interface; the collection and the action come from it and are released here.
    let (enabled, path) = unsafe {
        let enabled = task
            .Enabled()
            .map_err(|error| os_error("reading the task state", &error))?;
        let actions = task
            .Definition()
            .and_then(|definition| definition.Actions())
            .map_err(|error| os_error("reading the task actions", &error))?;
        let mut count = 0_i32;
        actions
            .Count(&raw mut count)
            .map_err(|error| os_error("counting the task actions", &error))?;
        let path = if count >= 1 {
            // The collection is 1-based.
            let action: IExecAction = actions
                .get_Item(1)
                .and_then(|action| action.cast())
                .map_err(|error| os_error("reading the task action", &error))?;
            let mut path = BSTR::new();
            action
                .Path(&raw mut path)
                .map_err(|error| os_error("reading the action path", &error))?;
            Some(path.to_string())
        } else {
            None
        };
        (enabled.as_bool(), path)
    };
    Ok(AutostartState {
        entry_present: path.is_some_and(|found| scheduler_action_matches(&found, exe)),
        disabled_by_os: !enabled,
        legacy_entry: false,
    })
}

#[cfg(test)]
mod tests {
    use super::name::TaskName;
    use crate::autostart::{LEGACY_SCHEDULER_TASK, SCHEDULER_TASK};

    #[test]
    fn the_legacy_task_name_is_the_csharp_task_and_only_the_fixed_one() {
        let legacy = TaskName::legacy();

        assert_eq!(legacy.folder(), r"\Sucrose");
        assert_eq!(legacy.leaf(), "Autorun for Sucrose");
        assert_eq!(format!("{}\\{}", legacy.folder(), legacy.leaf()), LEGACY_SCHEDULER_TASK);
        assert!(
            TaskName::parse(LEGACY_SCHEDULER_TASK).is_err(),
            "every other call still refuses the C# name"
        );
    }

    // These tests open no session: only the check runs. A check that stops refusing fails here and touches no task,
    // which is why no test hands the name of the C# task to `register`, `remove` or the reads.
    #[test]
    fn scheduler_task_name_of_the_csharp_app_is_refused_in_every_spelling() {
        for name in [
            LEGACY_SCHEDULER_TASK,
            r"\SUCROSE\AUTORUN FOR SUCROSE",
            r"\sucrose\autorun for sucrose",
            r"\Sucrose\Autorun for Sucrose ",
            r"\Sucrose\Autorun for Sucrose.",
            r"\Sucrose\\Autorun for Sucrose",
            r"\\Sucrose\Autorun for Sucrose",
            "/Sucrose/Autorun for Sucrose",
            r"\Sucrose/Autorun for Sucrose",
            r"Sucrose\Autorun for Sucrose",
            r"\Sucrose\Sucrose.Service\..\Autorun for Sucrose",
        ] {
            assert!(TaskName::parse(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn scheduler_task_name_is_only_the_task_of_sucrose_and_the_names_of_its_test() {
        let own = TaskName::parse(SCHEDULER_TASK).expect("Sucrose's own task is accepted");
        assert_eq!((own.folder(), own.leaf()), (r"\Sucrose", "Sucrose.Service"));
        let test = format!("{SCHEDULER_TASK}.Test-4711");
        let test = TaskName::parse(&test).expect("the task of the real-machine test is accepted");
        assert_eq!((test.folder(), test.leaf()), (r"\Sucrose", "Sucrose.Service.Test-4711"));
        for name in [
            r"\Sucrose\Other",
            r"\Other\Sucrose.Service",
            r"\sucrose\sucrose.service",
            r"\Sucrose\Sucrose.Service ",
            r"\Sucrose\Sucrose.Service.",
            r"\Sucrose\Sucrose.Service.Test-",
            r"\Sucrose\Sucrose.Service.Test-12a",
            r"\Sucrose\Sucrose.Service.Test-1\Autorun for Sucrose",
        ] {
            assert!(TaskName::parse(name).is_err(), "{name:?}");
        }
    }
}

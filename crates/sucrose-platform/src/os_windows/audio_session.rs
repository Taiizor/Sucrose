//! The volume of the audio sessions of one process tree (PROP-05, D-06). A renderer sets the volume and mute of the sessions
//! its own process and the web engine processes it started have on the default render device: a session is found by
//! the process id it reports, and only a process of the tree (one snapshot of the process list, a cycle-safe walk) is ever
//! changed (T-04-112). The sessions of every other application are listed but never touched.

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_NOT_FOUND, RPC_E_CHANGED_MODE},
        Media::Audio::{
            IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
            eMultimedia, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
        },
    },
    core::Interface,
};

use super::os_error;
use crate::{PlatformError, audio};

/// COM on the calling thread for the length of one call. A thread that is a single-threaded apartment already (a window
/// thread of an engine) keeps its apartment: the audio session interfaces are free-threaded and work in either.
struct Com {
    /// Whether this call initialised COM and so has to pair it with `CoUninitialize`.
    owned: bool,
}

impl Com {
    fn enter() -> Result<Self, PlatformError> {
        // SAFETY: no pointer is passed; a success (S_OK or S_FALSE) is paired with the CoUninitialize in Drop.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result.is_ok() {
            Ok(Self { owned: true })
        } else if result == RPC_E_CHANGED_MODE {
            Ok(Self { owned: false })
        } else {
            Err(os_error(
                "initialising COM for the audio sessions",
                &windows::core::Error::from(result),
            ))
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: pairs the successful CoInitializeEx of `enter` on this thread; every COM object of the call was dropped
            // before, because the guard is the first local of the caller.
            unsafe { CoUninitialize() };
        }
    }
}

/// Every process of the machine as (process id, parent process id), from one snapshot.
fn process_parents() -> Result<Vec<(u32, u32)>, PlatformError> {
    // SAFETY: no pointer is passed; the returned handle is closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|error| os_error("taking a snapshot of the processes", &error))?;
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0),
        ..PROCESSENTRY32W::default()
    };
    let mut processes = Vec::new();
    // SAFETY: `snapshot` is the live snapshot handle and `entry` is a writable PROCESSENTRY32W whose `dwSize` is its size,
    // as both functions require; they keep no pointer.
    let mut more = unsafe { Process32FirstW(snapshot, &raw mut entry) }.is_ok();
    while more {
        processes.push((entry.th32ProcessID, entry.th32ParentProcessID));
        // SAFETY: as for Process32FirstW above.
        more = unsafe { Process32NextW(snapshot, &raw mut entry) }.is_ok();
    }
    // SAFETY: `snapshot` was returned by CreateToolhelp32Snapshot above and is closed once; a failure only leaks a handle.
    let _ = unsafe { CloseHandle(snapshot) };
    Ok(processes)
}

/// Sets the volume and mute of every session of the default render device whose process is in `tree`; returns how many it
/// changed. A session that ends between the listing and the change is skipped.
fn set_sessions(tree: &[u32], level: f32, muted: bool) -> Result<usize, PlatformError> {
    // SAFETY: COM is initialised on this thread by the caller; MMDeviceEnumerator is the documented class of the interface.
    let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
        .map_err(|error| os_error("creating the audio device enumerator", &error))?;
    // SAFETY: `enumerator` is a live COM interface.
    let device = match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) } {
        Ok(device) => device,
        // No render device: no page can play a sound, so there is nothing to change.
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(0),
        Err(error) => return Err(os_error("finding the default render device", &error)),
    };
    // SAFETY: `device` is a live COM interface; Activate fills a new interface of the type asked for.
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|error| os_error("opening the audio session manager", &error))?;
    // SAFETY: `manager` is a live COM interface.
    let sessions =
        unsafe { manager.GetSessionEnumerator() }.map_err(|error| os_error("listing the audio sessions", &error))?;
    // SAFETY: `sessions` is a live COM interface.
    let count = unsafe { sessions.GetCount() }.map_err(|error| os_error("counting the audio sessions", &error))?;
    let mut changed = 0;
    for index in 0..count {
        // SAFETY: `sessions` is live and `index` is below its count; a session that ended since is an error, skipped.
        let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
            continue;
        };
        let Ok(control) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        // SAFETY: `control` is a live COM interface.
        let Ok(process) = (unsafe { control.GetProcessId() }) else {
            continue;
        };
        if process == 0 || !tree.contains(&process) {
            continue;
        }
        let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
            continue;
        };
        // SAFETY: `volume` is a live COM interface; a null event context is the documented "none".
        let done = unsafe { volume.SetMasterVolume(level, std::ptr::null()) }
            .and_then(|()| unsafe { volume.SetMute(muted, std::ptr::null()) });
        match done {
            Ok(()) => changed += 1,
            Err(error) => tracing::debug!(%error, process, "an audio session could not be changed, it is skipped"),
        }
    }
    Ok(changed)
}

/// See [`crate::Platform::set_process_tree_volume`].
pub(super) fn set_process_tree_volume(root_pid: u32, level: f32, muted: bool) -> Result<usize, PlatformError> {
    if root_pid == 0 {
        return Err(PlatformError::Failed {
            context: "setting the audio level",
            message: "process id 0 is not a process of this application".to_owned(),
        });
    }
    let tree = audio::descendants(root_pid, &process_parents()?);
    let _com = Com::enter()?;
    set_sessions(&tree, audio::clamp_level(level), muted)
}

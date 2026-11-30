//! The volume of the audio sessions of one process tree (PROP-05, D-06). A renderer sets the volume and mute of the sessions
//! its own process and the web engine processes it started have on the default render device: a session is found by
//! the process id it reports, and only a process of the tree (one snapshot of the process list, a cycle-safe walk) is ever
//! changed (T-04-112). The sessions of every other application are listed but never touched.

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_NOT_FOUND, RPC_E_CHANGED_MODE, S_OK},
        Media::Audio::{
            AudioSessionStateActive, Endpoints::IAudioMeterInformation, IAudioSessionControl2, IAudioSessionEnumerator,
            IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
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
use crate::{
    PlatformError, audio,
    audio::{SessionLevel, SessionReading, plays_for_another},
};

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
pub(super) fn process_parents() -> Result<Vec<(u32, u32)>, PlatformError> {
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

/// The sessions of the default render device, `None` when the machine has no render device: no page can play a sound
/// then, so there is nothing to change or to read.
fn session_enumerator() -> Result<Option<IAudioSessionEnumerator>, PlatformError> {
    // SAFETY: COM is initialised on this thread by the caller; MMDeviceEnumerator is the documented class of the interface.
    let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
        .map_err(|error| os_error("creating the audio device enumerator", &error))?;
    // SAFETY: `enumerator` is a live COM interface.
    let device = match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) } {
        Ok(device) => device,
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(None),
        Err(error) => return Err(os_error("finding the default render device", &error)),
    };
    // SAFETY: `device` is a live COM interface; Activate fills a new interface of the type asked for.
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|error| os_error("opening the audio session manager", &error))?;
    // SAFETY: `manager` is a live COM interface.
    let sessions =
        unsafe { manager.GetSessionEnumerator() }.map_err(|error| os_error("listing the audio sessions", &error))?;
    Ok(Some(sessions))
}

/// Sets the volume and mute of every session of the default render device whose process is in `tree`; returns how many it
/// changed. A session that ends between the listing and the change is skipped.
fn set_sessions(tree: &[u32], level: f32, muted: bool) -> Result<usize, PlatformError> {
    let Some(sessions) = session_enumerator()? else {
        return Ok(0);
    };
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

/// What every session of the default render device says about itself. Nothing is changed and no name is read: a session that
/// ends between the listing and the reading is skipped.
fn read_sessions() -> Result<Vec<SessionReading>, PlatformError> {
    let Some(sessions) = session_enumerator()? else {
        return Ok(Vec::new());
    };
    // SAFETY: `sessions` is a live COM interface.
    let count = unsafe { sessions.GetCount() }.map_err(|error| os_error("counting the audio sessions", &error))?;
    let mut readings = Vec::new();
    for index in 0..count {
        // SAFETY: `sessions` is live and `index` is below its count; a session that ended since is an error, skipped.
        let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
            continue;
        };
        let Ok(control) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
            continue;
        };
        // SAFETY: `control` is a live COM interface; S_OK means this is the system sounds session, S_FALSE that it is not.
        let system_sounds = unsafe { control.IsSystemSoundsSession() } == S_OK;
        // SAFETY: `control` is a live COM interface.
        let (Ok(process), Ok(state)) = (unsafe { control.GetProcessId() }, unsafe { control.GetState() }) else {
            continue;
        };
        // SAFETY: `volume` is a live COM interface.
        let (Ok(level), Ok(muted)) = (unsafe { volume.GetMasterVolume() }, unsafe { volume.GetMute() }) else {
            continue;
        };
        readings.push(SessionReading {
            process,
            system_sounds,
            active: state == AudioSessionStateActive,
            muted: muted.as_bool(),
            volume: level,
        });
    }
    Ok(readings)
}

/// The volume, mute, state and stream peak of every session of the default render device whose process is in `processes`.
/// Nothing is changed and no name is read; a session that ends between the listing and the reading is skipped.
fn read_levels(processes: &[u32]) -> Result<Vec<SessionLevel>, PlatformError> {
    let Some(sessions) = session_enumerator()? else {
        return Ok(Vec::new());
    };
    // SAFETY: `sessions` is a live COM interface.
    let count = unsafe { sessions.GetCount() }.map_err(|error| os_error("counting the audio sessions", &error))?;
    let mut levels = Vec::new();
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
        // A process outside the list is skipped by its id before anything else about it is looked at.
        if process == 0 || !processes.contains(&process) {
            continue;
        }
        let (Ok(volume), Ok(meter)) = (
            control.cast::<ISimpleAudioVolume>(),
            control.cast::<IAudioMeterInformation>(),
        ) else {
            continue;
        };
        // SAFETY: `meter` is a live COM interface; GetPeakValue only reads the meter.
        let Ok(peak) = (unsafe { meter.GetPeakValue() }) else {
            continue;
        };
        // SAFETY: `control` is a live COM interface.
        let Ok(state) = (unsafe { control.GetState() }) else {
            continue;
        };
        // SAFETY: `volume` is a live COM interface; both calls only read.
        let (Ok(level), Ok(muted)) = (unsafe { volume.GetMasterVolume() }, unsafe { volume.GetMute() }) else {
            continue;
        };
        levels.push(SessionLevel {
            process,
            active: state == AudioSessionStateActive,
            muted: muted.as_bool(),
            level,
            peak,
        });
    }
    Ok(levels)
}

/// See [`crate::audio_session_levels`].
pub(crate) fn audio_session_levels(processes: &[u32]) -> Result<Vec<SessionLevel>, PlatformError> {
    if processes.is_empty() {
        return Ok(Vec::new());
    }
    let _com = Com::enter()?;
    read_levels(processes)
}

/// See [`crate::Platform::other_audio_playing`].
pub(super) fn other_audio_playing(own_root: u32) -> Result<bool, PlatformError> {
    if own_root == 0 {
        return Err(PlatformError::Failed {
            context: "looking for another application's sound",
            message: "process id 0 is not a process of this application".to_owned(),
        });
    }
    let tree = audio::descendants(own_root, &process_parents()?);
    let _com = Com::enter()?;
    Ok(plays_for_another(&read_sessions()?, &tree))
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

/// Held by the tests that count or open the sessions of this test process, so that one test's stream is not another's change.
#[cfg(test)]
pub(super) static SESSION_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use windows::Win32::{
        Media::Audio::{AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, IAudioClient, IAudioRenderClient},
        System::Com::CoTaskMemFree,
    };

    use super::*;

    /// The processes that have an active session on the default render device now.
    fn active_session_processes() -> Result<Vec<u32>, PlatformError> {
        let _com = Com::enter()?;
        Ok(read_sessions()?
            .into_iter()
            .filter(|session| session.active)
            .map(|session| session.process)
            .collect())
    }

    /// A shared-mode render stream of this test process that plays one buffer of silence and keeps running until it is
    /// dropped. `None` when the machine has no render device.
    struct SilentStream {
        client: IAudioClient,
        // Declared last so the stream is stopped before COM goes.
        _com: Com,
    }

    impl SilentStream {
        fn open() -> Option<Self> {
            let com = Com::enter().ok()?;
            // SAFETY: COM is initialised on this thread by `com`; MMDeviceEnumerator is the documented class of the interface.
            let enumerator: IMMDeviceEnumerator =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
            // SAFETY: `enumerator` is a live COM interface.
            let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }.ok()?;
            // SAFETY: `device` is a live COM interface; Activate fills a new interface of the type asked for.
            let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
            // SAFETY: `client` is a live COM interface; the mix format it returns is a COM allocation that is used for the
            // Initialize call and freed with CoTaskMemFree, as the documentation asks.
            let started = unsafe {
                let format = client.GetMixFormat().ok()?;
                let initialised = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, format, None);
                CoTaskMemFree(Some(format.cast_const().cast()));
                initialised.ok()?;
                let frames = client.GetBufferSize().ok()?;
                let render: IAudioRenderClient = client.GetService().ok()?;
                render.GetBuffer(frames).ok()?;
                render.ReleaseBuffer(frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32).ok()?;
                client.Start()
            };
            started.ok()?;
            Some(Self { client, _com: com })
        }
    }

    impl Drop for SilentStream {
        fn drop(&mut self) {
            // SAFETY: `client` is a live COM interface; a failed Stop only leaves the stream to end with the process.
            let _ = unsafe { self.client.Stop() };
        }
    }

    #[test]
    #[allow(clippy::print_stderr)]
    fn a_session_that_renders_a_silent_buffer_is_listed_and_is_nobody_elses_sound_under_its_own_root() {
        let _serial = SESSION_TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(_stream) = SilentStream::open() else {
            eprintln!("no render device, the audio session test is not run");
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(300));
        let own = std::process::id();

        let active = active_session_processes().expect("the sessions are listed");
        assert!(active.contains(&own), "this process has an active session: {active:?}");

        let _com = Com::enter().expect("COM");
        let ours: Vec<SessionReading> = read_sessions()
            .expect("the sessions are read")
            .into_iter()
            .filter(|session| session.process == own)
            .collect();
        assert!(!ours.is_empty());
        assert!(
            plays_for_another(&ours, &[]),
            "without the own root the session of this process is another application's sound"
        );
        assert!(
            !plays_for_another(&ours, &[own]),
            "with this process as the root its session is not counted"
        );
        assert!(other_audio_playing(own).is_ok());
    }

    #[test]
    #[allow(clippy::print_stderr)]
    fn the_levels_of_a_listed_process_are_read_and_those_of_an_unlisted_one_are_not() {
        let _serial = SESSION_TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(_stream) = SilentStream::open() else {
            eprintln!("no render device, the audio level test is not run");
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(300));
        let own = std::process::id();

        let levels = audio_session_levels(&[own]).expect("the levels are read");
        assert!(!levels.is_empty(), "this process has a session");
        for session in &levels {
            assert_eq!(session.process, own, "only the listed process is read");
            assert!((0.0..=1.0).contains(&session.level), "level {}", session.level);
            assert!((0.0..=1.0).contains(&session.peak), "peak {}", session.peak);
        }
        // The stream plays a buffer of silence: the peak is 0, so nothing is audible.
        assert!(
            levels
                .iter()
                .all(|session| session.peak == 0.0 && session.audible() == 0.0)
        );
        assert!(
            audio_session_levels(&[own.wrapping_add(1_000_003)])
                .expect("the levels are read")
                .iter()
                .all(|session| session.process != own),
            "a process outside the list is never read"
        );
        assert!(audio_session_levels(&[]).expect("an empty list is read").is_empty());
    }

    #[test]
    fn process_id_zero_is_never_the_own_root_of_the_others_query() {
        assert!(other_audio_playing(0).is_err());
    }
}

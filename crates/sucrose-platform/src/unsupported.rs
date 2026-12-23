//! The desktop surface and event loop on OSes that have no wallpaper support yet: every call reports
//! [`PlatformError::Unsupported`] instead of pretending. macOS has an event loop, a desktop surface and session signals
//! of its own (`os_macos/`) and takes only the other types from here.

use std::{
    io,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::Duration,
};

use crate::{
    AppWindow, AppWindowError, DpiAwareness, PlatformError,
    audio::SessionLevel,
    autostart::{self, AutostartState, EntryKind},
    input::{InputEvent, MouseButton},
};
#[cfg(not(target_os = "macos"))]
use crate::{Flow, LoopEnd, LoopEvent, Placement, RectPx, TrayAction, TrayEntry, TrayImages, input::ShellPress};

#[cfg(not(target_os = "macos"))]
/// A surface behind the desktop icons. Not available on this OS.
#[derive(Debug)]
pub struct DesktopSurface;

// The native type releases its OS resource when dropped, and callers drop it on purpose (the engine before the
// surface, the tray before the settings are saved). The stub owns nothing, but has a Drop too, so that code that
// drops it explicitly (clippy::drop_non_drop) builds on every OS.
#[cfg(not(target_os = "macos"))]
impl Drop for DesktopSurface {
    fn drop(&mut self) {}
}

#[cfg(not(target_os = "macos"))]
impl DesktopSurface {
    /// Always fails on this OS.
    pub fn attach(_rect: RectPx) -> Result<Self, PlatformError> {
        Err(PlatformError::Unsupported("desktop surface"))
    }

    /// The native window handle; there is none here.
    pub fn native_handle(&self) -> u64 {
        0
    }

    /// Never true: no surface exists on this OS.
    pub fn has_keyboard_focus(&self) -> bool {
        false
    }

    /// Returns at once: no surface exists on this OS, so no press is shared with a shell.
    pub fn wait_for_shell_press(&self, _button: MouseButton, _at: (i32, i32), _limit: Duration) -> ShellPress {
        ShellPress::NotShared
    }

    /// Always fails on this OS.
    pub fn set_rect(&self, _rect: RectPx) -> Result<Placement, PlatformError> {
        Err(PlatformError::Unsupported("desktop surface"))
    }

    /// Always fails on this OS.
    pub fn hold_frame(&self) -> Result<f32, PlatformError> {
        Err(PlatformError::Unsupported("desktop surface"))
    }

    /// Never true: no frame is held on this OS.
    pub fn raise_held_frame(&self) -> bool {
        false
    }

    /// Does nothing on this OS: no frame is ever held.
    pub fn release_frame(&self) {}

    /// Never true: no frame is held on this OS.
    pub fn holds_frame(&self) -> bool {
        false
    }

    /// Never true: no surface exists on this OS.
    pub fn destroyed_externally(&self) -> bool {
        false
    }
}

#[cfg(not(target_os = "macos"))]
/// The thread's message loop. Not available on this OS.
#[derive(Debug)]
pub struct EventLoop;

#[cfg(not(target_os = "macos"))]
impl EventLoop {
    /// Always fails on this OS.
    pub fn new() -> Result<Self, PlatformError> {
        Err(PlatformError::Unsupported("event loop"))
    }

    /// Does nothing: there is no loop to deliver a quit to.
    pub fn quit_on_termination(&mut self) {}

    /// A handle that can stop the loop from another thread.
    pub fn proxy(&self) -> LoopProxy {
        LoopProxy
    }

    /// Returns at once: there is nothing to run.
    pub fn run(self, _handler: impl FnMut(LoopEvent) -> Flow) -> LoopEnd {
        LoopEnd::Quit
    }

    /// A handle for the loop's timers, which do nothing on this OS.
    pub fn timers(&self) -> LoopTimers {
        LoopTimers
    }

    /// A handle for the session and power notifications, which never arrive on this OS.
    pub fn signals(&self) -> LoopSignals {
        LoopSignals
    }

    /// Always fails on this OS: nothing delivers raw input.
    pub fn register_raw_input(&self, _mouse: bool, _keyboard: bool) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported("raw input"))
    }
}

/// The native save dialog. Not available on this OS: the person is never asked ([`crate::Capabilities::save_dialog`] is false).
#[cfg(not(target_os = "macos"))]
pub(crate) fn pick_save_path(_title: &str, _filter: &str, _default_name: &str) -> Option<PathBuf> {
    None
}

/// The native error message box. Not available on this OS: nothing is shown and `false` says so.
pub(crate) fn show_error_box(_title: &str, _text: &str) -> bool {
    false
}

/// The system error sound. Not available on this OS: nothing is played.
pub(crate) fn error_sound() {}

/// The cursor position. Not available on this OS.
pub(crate) fn cursor_position() -> Option<(i32, i32)> {
    None
}

/// The primary mouse button. The swapped-buttons setting is not read on this OS: the left button.
pub(crate) fn primary_button() -> MouseButton {
    MouseButton::Left
}

/// Whether a press lands on the desktop. No desktop surface exists on this OS: always true, so nothing is kept from a
/// page.
pub(crate) fn press_lands_on_desktop(_at: (i32, i32)) -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
/// Starts and stops the timers of an [`EventLoop`]. Not available on this OS.
#[derive(Debug, Clone, Copy)]
pub struct LoopTimers;

#[cfg(not(target_os = "macos"))]
impl LoopTimers {
    /// Does nothing on this OS.
    pub fn set(&self, _id: u32, _ms: u32) {}

    /// Does nothing on this OS.
    pub fn kill(&self, _id: u32) {}
}

#[cfg(not(target_os = "macos"))]
/// Starts and stops the session and power notifications of an [`crate::EventLoop`]. Not available on this OS.
#[derive(Debug, Clone, Copy)]
pub struct LoopSignals;

#[cfg(not(target_os = "macos"))]
impl LoopSignals {
    /// Registers nothing: `false`, the notifications are not on.
    pub fn watch_session(&self, _on: bool) -> bool {
        false
    }

    /// Registers nothing: `false`, the notifications are not on.
    pub fn watch_power(&self, _on: bool) -> bool {
        false
    }

    /// Registers nothing: `false`, the notifications are not on.
    pub fn watch_spaces(&self, _on: bool) -> bool {
        false
    }
}

#[cfg(not(target_os = "macos"))]
/// Wakes or stops an [`EventLoop`] from any thread.
#[derive(Debug, Clone)]
pub struct LoopProxy;

#[cfg(not(target_os = "macos"))]
impl LoopProxy {
    /// Does nothing on this OS.
    pub fn wake(&self) {}

    /// Does nothing on this OS.
    pub fn quit(&self) {}
}

/// The notification-area icon. Not available on this OS.
#[cfg(not(target_os = "macos"))]
#[derive(Debug)]
pub struct Tray;

// The native type releases its OS resource when dropped, and callers drop it on purpose (the engine before the
// surface, the tray before the settings are saved). The stub owns nothing, but has a Drop too, so that code that
// drops it explicitly (clippy::drop_non_drop) builds on every OS.
#[cfg(not(target_os = "macos"))]
impl Drop for Tray {
    fn drop(&mut self) {}
}

#[cfg(not(target_os = "macos"))]
impl Tray {
    /// Always fails on this OS.
    pub fn new(
        _images: TrayImages,
        _paused: bool,
        _tooltip: &str,
        _entries: &[TrayEntry],
        _on_action: impl Fn(TrayAction) + Send + Sync + 'static,
    ) -> Result<Self, PlatformError> {
        Err(PlatformError::Unsupported("tray icon"))
    }

    /// Does nothing on this OS.
    pub fn set_paused(&self, _paused: bool) {}

    /// Does nothing on this OS.
    pub fn set_tooltip(&self, _tooltip: &str) {}

    /// Does nothing on this OS.
    pub fn set_rtl(&self, _rtl: bool) {}

    /// Does nothing on this OS.
    pub fn apply(&mut self, _entries: &[TrayEntry]) -> Result<(), PlatformError> {
        Ok(())
    }
}

/// An Application wallpaper's program. Not available on this OS: nothing can start an exe and embed its window here.
#[derive(Debug)]
pub struct AppProcess;

impl AppProcess {
    /// Always fails on this OS.
    pub fn start(_exe: &Path, _tail: Option<&str>, _working_dir: &Path) -> Result<Self, PlatformError> {
        Err(PlatformError::Unsupported("application wallpapers"))
    }

    /// Always fails on this OS.
    pub fn wait_for_window(&mut self, _timeout: Duration) -> Result<AppWindow, AppWindowError> {
        Err(AppWindowError::Platform(PlatformError::Unsupported(
            "application wallpapers",
        )))
    }

    /// Always fails on this OS.
    pub fn embed(&self, _window: &AppWindow, _surface: u64, _rect: [i32; 4]) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported("application wallpapers"))
    }

    /// Always `None`: no window is embedded on this OS.
    #[must_use]
    pub fn screen_rect(_hwnd: u64) -> Option<[i32; 4]> {
        None
    }

    /// Does nothing: no window is embedded on this OS.
    pub fn watch_location(
        &mut self,
        _window: &AppWindow,
        _surface: u64,
        _rect: [i32; 4],
        _wake: std::sync::Arc<dyn Fn() + Send + Sync>,
    ) {
    }

    /// Always quiet: no window is embedded on this OS.
    pub fn take_watch_event(&mut self) -> crate::app::WatchEvent {
        crate::app::WatchEvent::Quiet
    }

    /// Does nothing: no window is embedded on this OS.
    pub fn move_to(&self, _window: &AppWindow, _surface: u64, _rect: [i32; 4]) {}

    /// Does nothing: no window is embedded on this OS.
    pub fn post_input(_hwnd: u64, _event: &InputEvent, _rect: [i32; 4]) {}

    /// Does nothing: no window is embedded on this OS.
    pub fn hide(_hwnd: u64) {}

    /// Does nothing: no window is embedded on this OS.
    pub fn show(_hwnd: u64) {}

    /// Always `false`: no window is embedded on this OS.
    #[must_use]
    pub fn is_shown(_hwnd: u64) -> bool {
        false
    }
}

/// Renderer processes started by the service. No wallpaper renderer exists on this OS yet, so this only spawns.
#[derive(Debug)]
pub struct RendererJob;

impl RendererJob {
    /// Always succeeds: there is nothing to create.
    pub fn new() -> Result<Self, PlatformError> {
        Ok(Self)
    }

    /// Starts `cmd` as a plain child process.
    pub fn spawn(&self, cmd: &mut Command) -> io::Result<Child> {
        cmd.spawn()
    }

    /// Does nothing: this OS has no job to end.
    pub fn terminate_all(&self) -> Result<(), PlatformError> {
        Ok(())
    }
}

/// A plain spawn: no OS here opens a console window for a child of a GUI process.
pub(crate) fn spawn_detached(cmd: &mut Command) -> io::Result<Child> {
    cmd.spawn()
}

pub(crate) fn init_dpi_awareness() -> DpiAwareness {
    DpiAwareness::NotApplicable
}

/// The kind of start entry file this OS uses and the folder it lives under: the home folder for a macOS LaunchAgent,
/// the config folder for a Linux XDG autostart file.
fn entry_target() -> Result<(EntryKind, PathBuf), PlatformError> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").filter(|home| Path::new(home).is_absolute());
        home.map(|home| (EntryKind::LaunchAgent, PathBuf::from(home)))
            .ok_or(PlatformError::Unsupported("the home folder"))
    }
    #[cfg(target_os = "linux")]
    {
        autostart::config_dir_from(
            std::env::var_os("XDG_CONFIG_HOME").as_deref(),
            std::env::var_os("HOME").as_deref(),
        )
        .map(|dir| (EntryKind::Desktop, dir))
        .ok_or(PlatformError::Unsupported("the config folder"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Err(PlatformError::Unsupported("start with the OS"))
    }
}

/// Writes Sucrose's own LaunchAgent or XDG autostart file for `exe`.
pub(crate) fn enable_autostart(exe: &Path) -> Result<(), PlatformError> {
    if !exe.is_absolute() {
        return Err(PlatformError::Failed {
            context: "startup entry",
            message: "the executable path is not absolute".to_owned(),
        });
    }
    let (kind, base) = entry_target()?;
    autostart::write_entry(kind, &base, exe)
}

/// Removes Sucrose's own entry file.
pub(crate) fn disable_autostart() -> Result<(), PlatformError> {
    let (kind, base) = entry_target()?;
    autostart::remove_entry(kind, &base)
}

/// Reads Sucrose's own entry file.
pub(crate) fn autostart_state(exe: &Path) -> AutostartState {
    entry_target().map_or_else(
        |_| AutostartState::default(),
        |(kind, base)| autostart::entry_state(kind, &base, exe),
    )
}

/// The C# app has no start entry on these OSes.
pub(crate) fn legacy_entry() -> bool {
    false
}

/// These OSes have no SMBIOS source yet: both names are missing, never guessed.
#[cfg(not(target_os = "macos"))]
pub(crate) fn device_names() -> crate::DeviceNames {
    crate::DeviceNames::default()
}

/// There is no Winlogon Userinit value on these OSes.
pub(crate) fn userinit_value() -> Result<String, crate::userinit::UserinitError> {
    Err(crate::userinit::UserinitError::NotPlainString)
}

/// There is no Userinit value and no Windows power override to change on these OSes, so the elevated verbs (Userinit and the
/// power overrides) have nothing they may write: they answer as a process that is not elevated does.
pub(crate) fn run_verb(_verb: crate::ElevatedVerb) -> u8 {
    crate::userinit::EXIT_NOT_ELEVATED
}

/// There is no session id on these OSes.
pub(crate) fn current_session_id() -> u32 {
    0
}

/// The lock screen has no medium pipe on these OSes (the capability says so, never faked).
pub(crate) fn serve_medium(
    _server: &crate::lock_screen::MediumServer,
    _cancel: &std::sync::atomic::AtomicBool,
    _on_connected: &mut dyn FnMut(),
) -> Result<crate::lock_screen::ServeOutcome, crate::PlatformError> {
    Err(crate::PlatformError::Unsupported("the lock screen"))
}

/// The lock screen has no medium pipe on these OSes.
pub(crate) fn receive_medium(
    _dest: &std::path::Path,
    _session: u32,
) -> Result<crate::lock_screen::Received, crate::lock_screen::MediumError> {
    Err(crate::lock_screen::MediumError::Io(crate::lock_screen::LockError {
        context: "the lock screen",
        code: 0,
    }))
}

/// There is no account lock screen picture to read on these OSes (the capability says so, never faked).
pub(crate) fn read_current_picture() -> Result<Option<crate::lock_picture::CurrentPicture>, crate::PlatformError> {
    Err(crate::PlatformError::Unsupported("the lock screen picture"))
}

/// There is no account lock screen picture to set on these OSes.
pub(crate) fn set_lock_picture(_path: &std::path::Path) -> Result<(), crate::PlatformError> {
    Err(crate::PlatformError::Unsupported("the lock screen picture"))
}

/// No provider is registered on these OSes.
pub(crate) fn provider_registered() -> bool {
    false
}

/// There is no `%ProgramFiles%` folder of the lock screen on these OSes.
pub(crate) fn program_files_dir() -> Option<std::path::PathBuf> {
    None
}

/// There is no Windows update revision on these OSes.
pub(crate) fn windows_ubr() -> u32 {
    0
}

/// Always fails on this OS: the audio sessions cannot be read.
pub fn audio_session_levels(_processes: &[u32]) -> Result<Vec<SessionLevel>, PlatformError> {
    Err(PlatformError::Unsupported("reading audio session levels"))
}

/// Nothing is painted on this OS, so there is nothing to refresh.
pub(crate) fn refresh_desktop() {}

/// Always fails on this OS: there is no foreground right to hand over.
pub(crate) fn allow_set_foreground(_pid: u32) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("foreground handoff"))
}

/// The wall clock since the Unix epoch in nanoseconds: not monotonic, which is why [crate::monotonic_ns] documents it
/// as a fallback until these OSes get a real implementation.
#[cfg(not(target_os = "macos"))]
pub(crate) fn monotonic_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX))
}

/// The installer's and uninstaller's OS calls: Windows only (D-002), so every call reports it, except the two reads of the C#
/// app's start entries, which answer that there is none (the C# app never ran here).
pub(crate) mod install {
    use std::{path::Path, path::PathBuf, time::Duration};

    use crate::{
        PlatformError,
        install::{InstallFolders, ProcessInfo, UninstallEntry, UninstallValues},
    };

    fn unsupported() -> PlatformError {
        PlatformError::Unsupported("installing")
    }

    pub(crate) fn create_shortcut(_link: &Path, _target: &Path, _icon: &Path) -> Result<(), PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn shortcut_target(_link: &Path) -> Result<PathBuf, PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn remove_shortcut(_link: &Path) -> Result<(), PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn install_folders() -> Result<InstallFolders, PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn write_uninstall_entry(_values: &UninstallValues) -> Result<(), PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn read_uninstall_entry() -> Result<Option<UninstallEntry>, PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn remove_uninstall_entry() -> Result<(), PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn processes_under(_folder: &Path) -> Result<Vec<ProcessInfo>, PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn terminate(_pid: u32) -> Result<(), PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn wait_gone(_pids: &[u32], _timeout: Duration) -> Result<bool, PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn remove_gpu_preferences_under(_prefix: &Path) -> Result<Vec<String>, PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn remove_legacy_run_value() -> Result<(), PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn remove_legacy_scheduler_task() -> Result<(), PlatformError> {
        Err(unsupported())
    }

    pub(crate) fn legacy_run_value_exists() -> Result<bool, PlatformError> {
        Ok(false)
    }

    pub(crate) fn legacy_scheduler_task_exists() -> Result<bool, PlatformError> {
        Ok(false)
    }

    pub(crate) fn delete_after_exit(_path: &Path) -> Result<(), PlatformError> {
        Err(unsupported())
    }
}

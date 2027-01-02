//! The only crate for OS-specific code (D-002). Each OS implements [`Platform`]; anything an OS cannot do is
//! reported through [`Capabilities`] instead of being faked. This crate may opt out of the workspace `unsafe_code`
//! lint with `#![allow(unsafe_code)]` once it needs FFI (D-011).

// D-011: the OS modules call the OS APIs; each unsafe block carries a SAFETY comment, which clippy enforces.
#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

use std::{
    io,
    path::Path,
    process::{Child, Command},
};

#[cfg(any(target_os = "macos", test))]
mod delivery;
#[cfg(any(target_os = "macos", test))]
mod foreground_mac;
#[cfg(any(target_os = "macos", test))]
mod gpu_mac;
#[cfg(any(target_os = "macos", test))]
mod held_frame;
#[cfg(any(target_os = "macos", test))]
mod icons_mac;
#[cfg(any(target_os = "macos", test))]
mod input_mac;
#[cfg(any(target_os = "macos", test))]
mod keys_mac;
#[cfg(any(target_os = "macos", test))]
mod known_mac;
#[cfg(any(target_os = "macos", test))]
mod login_mac;
#[cfg(any(windows, target_os = "macos"))]
mod menu_book;
#[cfg(target_os = "linux")]
mod os_linux;
#[cfg(target_os = "macos")]
mod os_macos;
#[cfg(target_os = "windows")]
mod os_windows;
#[cfg(any(target_os = "macos", test))]
mod picture_mac;
#[cfg(any(target_os = "macos", test))]
mod save_name;
#[cfg(any(target_os = "macos", test))]
mod session_mac;
mod trash;
#[cfg(unix)]
mod unix;
#[cfg(not(target_os = "windows"))]
mod unsupported;

#[cfg(target_os = "linux")]
use os_linux as imp;
#[cfg(target_os = "macos")]
use os_macos as imp;
#[cfg(target_os = "windows")]
use os_windows as imp;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
compile_error!("Sucrose supports Windows, macOS and Linux only");

pub mod app;
pub mod audio;
pub mod autostart;
pub mod geometry;
pub mod icon;
pub mod input;
pub mod install;
pub mod layout;
pub mod local_net;
mod local_time;
pub mod lock_picture;
pub mod lock_screen;
mod permission;
pub mod power_override;
pub mod userinit;

pub use app::{AppWindow, AppWindowError};
pub use audio::{clamp_level, descendants};
pub use autostart::{
    AutostartState, autostart_state, disable_autostart, disable_scheduler_task, enable_autostart,
    enable_scheduler_task, legacy_entry, login_item_newly_registered, repair_autostart, replace_login_item_with_file,
    run_elevated, scheduler_task_exists, scheduler_task_state, userinit_exists, userinit_state,
};
pub use geometry::{DisplayTarget, MonitorInfo, Placement, PlacementVerdict, RectPx, attach_display_ids, edid_key};
pub use icon::truncate_tooltip;
#[cfg(target_os = "windows")]
pub use imp::end_process;
pub use imp::{AppProcess, DesktopSurface, EventLoop, LoopProxy, LoopSignals, LoopTimers, RendererJob, Tray};

/// Reads that exist on macOS only: the window server's list of a process's windows, which the reader of the remote tools
/// asks too, and for the runner tests the level of the desktop surface and what the read of the window in front sees.
#[cfg(target_os = "macos")]
pub mod macos {
    pub use crate::imp::{
        WindowEntry, double_click_interval, foreground_description, key_event, playing_activity, screen_point,
        surface_level, unwindowed, wheel_event, window_server_windows,
    };
}
pub use local_time::{LocalStamp, local_date_time, local_stamp};
pub use permission::{Permission, PermissionState};
pub use sucrose_core::settings::GpuPreference;
pub use trash::move_to_trash;
#[cfg(unix)]
pub use unix::{current_uid, end_process, keep_termination_signals, touch, user_temp_dir};
pub use userinit::ElevatedVerb;

/// The file name of the elevated helper executable, which sits beside the running executable (D-054).
pub const ELEVATE_EXE: &str = "sucrose-elevate.exe";

/// Whether an error number of a file call is macOS keeping a folder from Sucrose, on the system named `os` (D-18). For
/// Documents, Desktop, Downloads and other volumes macOS answers a privacy refusal with EPERM (1) and plain file
/// permissions with EACCES (13). That is the word of Apple's support in its developer forum, not measured here: no
/// hosted image refuses a folder. The real-Mac row of 06-72 about a refused folder reads the number from the log; should
/// it be another one, this is the place to change.
#[must_use]
pub fn refused_by_macos(os: &str, raw: Option<i32>) -> bool {
    const EPERM: i32 = 1;
    os == "macos" && raw == Some(EPERM)
}

/// [`refused_by_macos`] for `error`, on the running system.
#[must_use]
pub fn folder_refused(error: &io::Error) -> bool {
    refused_by_macos(std::env::consts::OS, error.raw_os_error())
}

/// The pictures of the tray icon, for [`Tray::new`]. Windows chooses between the two ICO files, macOS draws the template
/// image and dims it instead of taking another one.
#[derive(Debug, Clone, Copy)]
pub struct TrayImages {
    /// The icon while wallpapers play: an ICO file (the C# Launcher's image, D-14).
    pub ico: &'static [u8],
    /// The icon while a performance rule pauses or closes them: the grey ICO file (the C# Launcher's grayscale image,
    /// D-27).
    pub ico_paused: &'static [u8],
    /// The template image of the macOS menu bar (D-32): a PNG, black with alpha only, which macOS tints.
    pub template_png: &'static [u8],
}

/// What the user chose on the tray icon (D-14, TRAY-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    /// Open Sucrose: from the menu item, or on Windows a left double-click on the icon.
    Open,
    /// Close Wallpaper, or Close All Wallpapers while more than one monitor runs one (D-33).
    CloseWallpapers,
    /// Reload Wallpaper, or Reload All Wallpapers likewise (D-33).
    ReloadWallpapers,
    /// Change Wallpaper: the service changes the wallpaper at once by the cycling rules (D-20, D-33), while cycling is on and
    /// another compatible theme exists.
    ChangeWallpaper,
    /// Customize Wallpaper for the monitor whose renderer holds this slot: the direct item while one theme runs, one entry of
    /// the monitor submenu while several do (D-33). The slot is the service's number of the monitor's renderer.
    Customize(u32),
    /// Open Wallpaper: start the selected theme while no wallpaper runs.
    OpenWallpaper,
    /// Settings: the Portal at the General page.
    Settings,
    /// Report Issue: the issue page in the default browser (the item of the Report Issue submenu named Report an Issue).
    ReportIssue,
    /// Create Log File, the other item of the Report Issue submenu: the service opens the native save dialog
    /// ([`pick_save_path`]) and bundles the logs where the person chooses (SVC-07).
    CreateLogFile,
    /// Check for Updates: a manual check of the update module. Its label follows the check (Checking, Update Progress, Preparing).
    CheckForUpdates,
    /// The exit item: Close Applications or Exit, by what its label says.
    Exit,
}

/// One entry of the tray menu. The service owns the texts, so the platform crate carries no language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEntry {
    /// An item that tells the service `action` when it is chosen.
    Item {
        /// What choosing the item means.
        action: TrayAction,
        /// The label.
        text: String,
        /// Whether the item can be chosen.
        enabled: bool,
    },
    /// A separator line.
    Separator,
    /// An item that opens a submenu of `items`. Only items and separators are drawn inside it; a submenu inside a submenu
    /// is not supported and makes the menu fail to build.
    Submenu {
        /// The label.
        text: String,
        /// Whether the submenu can be opened.
        enabled: bool,
        /// The entries of the submenu.
        items: Vec<TrayEntry>,
    },
}

impl TrayEntry {
    /// Whether `old` and `new` have the same structure: the same sequence of separators, actions and submenus, each
    /// submenu with the same structure inside. Only the texts and the enabled flags may differ then, and the menu changes in
    /// place; any other difference fills the menu again.
    #[must_use]
    pub fn same_structure(old: &[Self], new: &[Self]) -> bool {
        old.len() == new.len()
            && old.iter().zip(new).all(|pair| match pair {
                (Self::Separator, Self::Separator) => true,
                (Self::Item { action: a, .. }, Self::Item { action: b, .. }) => a == b,
                (Self::Submenu { items: a, .. }, Self::Submenu { items: b, .. }) => Self::same_structure(a, b),
                _ => false,
            })
    }
}

/// Shows the native save dialog and returns the path the person chose, or `None` when they cancel or the dialog cannot be shown
/// ([`Capabilities::save_dialog`] is false). `filter` is in the legacy form `Text|*.ext|Text|*.ext` (the Launcher's
/// `SaveDialogFilter`); the dialog starts in the Desktop folder with `default_name` in the name field, as the legacy dialog did. It
/// blocks until the person answers, so the caller is a thread made for it, never the service loop or a UI thread. On Windows
/// it enters a COM apartment of its own. On macOS the panel is shown by the main thread, whose run loop has to be running,
/// and a call from the main thread returns `None` at once.
#[must_use]
pub fn pick_save_path(title: &str, filter: &str, default_name: &str) -> Option<std::path::PathBuf> {
    imp::pick_save_path(title, filter, default_name)
}

/// Shows the native error message box (title, text, one OK button, an error icon, system modal) and returns when the person closes
/// it: the fallback of the Portal's crash dialog when its own window cannot be drawn (D-31). `false` where the OS cannot show one (the
/// caller logs it, nothing is faked, D-002).
#[must_use]
pub fn show_error_box(title: &str, text: &str) -> bool {
    imp::show_error_box(title, text)
}

/// Plays the system error sound (the crash dialog plays it when it opens). Nothing is played where the OS has none.
pub fn error_sound() {
    imp::error_sound();
}

/// Whether `url` is an address `Platform::open_url` may open: `https://` with a host, and no whitespace or control
/// character anywhere (T-05-12). Nothing else (`http`, `file`, a program name, a path) is ever handed to the shell.
#[must_use]
pub fn is_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty() && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// The System Settings application at its fixed place, which is opened when macOS refuses a pane's own address.
const SYSTEM_SETTINGS_APP: &str = "file:///System/Applications/System%20Settings.app";

/// A pane of the OS's settings that Sucrose may open ([`Platform::open_settings_pane`]). What is handed to the OS comes
/// from this enum alone, never from a caller's text (T-06-40).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPane {
    /// macOS System Settings, General, Login Items & Extensions (D-19).
    LoginItems,
    /// macOS System Settings, Privacy & Security, Screen & System Audio Recording, where the person allows or refuses
    /// what [`Permission::SystemAudio`] stands for (06-61).
    SystemAudio,
    /// macOS System Settings, Privacy & Security, Input Monitoring ([`Permission::InputMonitoring`], D-11).
    InputMonitoring,
    /// macOS System Settings, Privacy & Security, Accessibility ([`Permission::Accessibility`], D-13).
    Accessibility,
    /// macOS System Settings, Desktop & Dock, where "Click wallpaper to reveal desktop" stands (D-26).
    DesktopAndDock,
    /// macOS System Settings, Privacy & Security, Local Network (macOS 15 and newer, D-18). Where macOS opens no page
    /// of that name, Privacy & Security itself shows (06-PROBE.md d_panes).
    LocalNetwork,
    /// macOS System Settings, Privacy & Security, Files and Folders (D-18).
    FilesAndFolders,
}

impl SettingsPane {
    /// The address of the pane.
    #[must_use]
    pub const fn url(self) -> &'static str {
        match self {
            Self::LoginItems => "x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
            Self::SystemAudio => {
                "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_AudioCapture"
            }
            Self::InputMonitoring => {
                "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_ListenEvent"
            }
            Self::Accessibility => {
                "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Accessibility"
            }
            Self::DesktopAndDock => "x-apple.systempreferences:com.apple.Desktop-Settings.extension",
            Self::LocalNetwork => {
                "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_LocalNetwork"
            }
            Self::FilesAndFolders => {
                "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_FilesAndFolders"
            }
        }
    }

    /// What is tried to open the pane, in order: its address, then System Settings itself.
    #[must_use]
    pub const fn targets(self) -> [&'static str; 2] {
        [self.url(), SYSTEM_SETTINGS_APP]
    }
}

/// Hands `targets` to `open` in order until one opens and names that one; `None` when every one is refused.
#[cfg(any(target_os = "macos", test))]
fn open_first(targets: &[&'static str], mut open: impl FnMut(&str) -> bool) -> Option<&'static str> {
    targets.iter().copied().find(|target| open(target))
}

/// The size of a `width` by `height` picture made to fit in `side` by `side`, its shape kept; a smaller one keeps its
/// size. `None` for a picture without a size.
#[cfg(any(target_os = "macos", test))]
fn fit_within(width: usize, height: usize, side: u32) -> Option<(u32, u32)> {
    let (width, height) = (u64::try_from(width).ok()?, u64::try_from(height).ok()?);
    let (longer, side) = (width.max(height), u64::from(side));
    if width == 0 || height == 0 || side == 0 {
        return None;
    }
    let scaled = |edge: u64| {
        let edge = if longer > side {
            (edge.saturating_mul(side) / longer).max(1)
        } else {
            edge
        };
        u32::try_from(edge).ok()
    };
    Some((scaled(width)?, scaled(height)?))
}

/// Turns RGBA pixels whose colors are premultiplied by their alpha into straight RGBA, as [`Thumbnail`] holds them.
#[cfg(any(target_os = "macos", test))]
fn un_premultiply(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            let straight = (u32::from(*channel) * 255 + alpha / 2) / alpha;
            *channel = u8::try_from(straight).unwrap_or(255);
        }
    }
}

/// A clock in nanoseconds that every process on this machine reads the same way, for comparing moments across
/// the service and its renderers (D-02). On Windows it is QueryPerformanceCounter scaled to nanoseconds, on macOS
/// `CLOCK_MONOTONIC_RAW`: both are monotonic and system-wide, so a change of the wall clock moves neither. On Linux,
/// which has no implementation yet, it is the wall clock since the Unix epoch, which is **not** monotonic.
#[must_use]
pub fn monotonic_ns() -> u64 {
    imp::monotonic_ns()
}

/// Whether `error` means another process holds the file open (a sharing or lock violation): the legacy "File in Use" case.
/// Only Windows has such locks; on the other OSes the answer is always `false`.
#[must_use]
pub fn file_in_use(error: &io::Error) -> bool {
    // ERROR_SHARING_VIOLATION (32) and ERROR_LOCK_VIOLATION (33).
    cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33))
}

/// What an [`EventLoop`] tells its handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopEvent {
    /// Another thread called [`LoopProxy::wake`]: drain whatever it queued.
    Wake,
    /// Another thread (or the tray menu) called [`LoopProxy::quit`].
    Quit,
    /// A monitor was plugged in or removed, its resolution or DPI changed, or the work area changed. Bursts are
    /// normal: the receiver debounces.
    DisplayChanged,
    /// The person opened Sucrose again while it runs: macOS sends its reopen event to a process of the app instead of
    /// starting a second one. macOS only; on another OS a second process starts.
    Reopen,
    /// macOS opened another Space on a display; only while [`LoopSignals::watch_spaces`] is on.
    SpaceChanged,
    /// The shell (explorer.exe) started again, so everything it owned, including the desktop surface, is gone.
    ShellRestarted,
    /// The timer with this id (see [`LoopTimers::set`]) fired.
    Timer(u32),
    /// A raw mouse or keyboard event arrived on the loop's window, on macOS a mouse event another program got (see
    /// [`EventLoop::register_raw_input`]).
    Input(input::InputEvent),
    /// The OS reported a change of this user's session (lock, user switch, log off, remote connection), see
    /// [`LoopSignals::watch_session`].
    Session(SessionEvent),
    /// The OS reported that the PC goes to sleep or woke up, see [`LoopSignals::watch_power`].
    Power(PowerEvent),
    /// The OS ends the session (shutdown, restart or log off) and the process is ended right after this event is handled: the
    /// last chance to remove what only a running process should leave behind. A cancelled end is no event. On macOS it is
    /// the quit request that follows the workspace's power-off notice.
    EndSession,
}

/// A change of the user's session, as the OS announces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    /// The console is connected to this session again (another user switched away and back).
    ConsoleConnected,
    /// The console is connected to another session (a user switch).
    ConsoleDisconnected,
    /// A remote desktop client connected to this session.
    RemoteConnected,
    /// A remote desktop client disconnected from this session.
    RemoteDisconnected,
    /// The user logged on.
    LoggedOn,
    /// The user is logging off.
    LoggedOff,
    /// The session was locked.
    Locked,
    /// The session was unlocked.
    Unlocked,
}

/// A change of the power state of the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerEvent {
    /// The PC is about to sleep or hibernate.
    Suspend,
    /// The PC woke up.
    Resume,
}

/// What the session is now, read once when the performance rules start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionSnapshot {
    /// The lock screen is in front.
    pub locked: bool,
    /// The console is connected to this session (false while another user is switched in).
    pub console_connected: bool,
    /// This is a remote desktop session.
    pub remote: bool,
}

/// The window the user is working in, as the OS reports it. Only what the fullscreen rule needs; the title is never
/// read (T-02-28). On macOS it is a window of the frontmost application, and an application in front without any window
/// is an invisible one with an empty rectangle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundWindow {
    /// The window rectangle in physical pixels, frame included.
    pub rect: RectPx,
    /// The window class name (`Progman`, `Chrome_WidgetWin_1`, ...); on macOS the application's bundle identifier,
    /// empty for a program without one.
    pub class_name: String,
    /// The process that owns the window.
    pub process_id: u32,
    /// Whether the window is visible.
    pub visible: bool,
    /// Whether the window is minimized.
    pub minimized: bool,
    /// Whether the shell hides the window although it is "visible" (another virtual desktop, a suspended UWP app).
    pub cloaked: bool,
}

/// What the handler of an [`EventLoop`] wants next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Keep running.
    Continue,
    /// Return from [`EventLoop::run`].
    Exit,
}

/// Why [`EventLoop::run`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopEnd {
    /// The handler asked to exit, or the thread was told to quit: the normal end.
    Quit,
    /// The OS could not hand out messages any more: the owner must not treat this as a quit.
    Failed,
}

/// What the current OS and session support. The UI hides or explains anything that is `false`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// A surface behind the desktop icons can host a wallpaper.
    pub desktop_wallpaper: bool,
    /// Another application's window can be embedded behind the desktop icons (Application wallpapers): true on Windows
    /// (D-049); macOS and Linux report false until they have an embedder.
    pub embed_application: bool,
    /// Fullscreen applications can be detected.
    pub fullscreen_detection: bool,
    /// The GPU an executable uses is a choice ([`Platform::set_gpu_preference`]): on Windows the per-app graphics
    /// setting of its Direct3D devices; on macOS only where the Mac has a low power GPU and another one built in (D-16).
    /// Where this is `false` the service says why once ([`Platform::gpu_preference_reason`]).
    pub gpu_preference: bool,
    /// Sucrose can start with the OS: a Run value (Windows), a LaunchAgent (macOS) or an XDG autostart file (Linux).
    pub autostart: bool,
    /// Sucrose can start with the OS through a scheduled task for the current user ([`Platform::enable_scheduler_task`]):
    /// the Windows Task Scheduler. Where this is `false` the Portal shows the Scheduler option turned off with the reason
    /// ("Not available on" and the OS name), and the service has no task to read or remove (D-002).
    pub scheduler_startup: bool,
    /// Sucrose can start with the OS before the desktop does, through the machine-wide Winlogon `Userinit` value, behind
    /// the OS's own elevation prompt ([`Platform::run_elevated`], D-36). Windows only. Where this is `false` the Portal
    /// shows the Priority option turned off with the reason ("Not available on" and the OS name), a stored Priority
    /// gets the note that names Normal, and the service has no token to read or remove (D-002).
    pub priority_startup: bool,
    /// The window backdrop materials (Mica, Acrylic, Tabbed) can be shown behind a window (Windows 11 22H2 and later).
    /// Where this is `false` a stored backdrop is applied as none without changing the setting (D-22).
    pub window_backdrop: bool,
    /// A window of this process can be opened hidden and shown later at the bounds it was opened with (GPUI
    /// `WindowOptions::show` false, then `activate_window`): the Portal the tray starts for Customize Wallpaper shows only
    /// the properties editor (TRAY-02). True on Windows; macOS and Linux report false until checked there (gpui-pre's Linux
    /// backends ignore `show`, and the macOS one honours it in code but has not run on a Mac), and the Portal then opens
    /// its window as before (D-002).
    pub hidden_window_start: bool,
    /// Folders can be moved to the recycle bin (Windows) or trash (macOS, Linux) instead of being deleted (D-09). The
    /// `trash` crate supports a bin on all three OSes; on a Linux system without a trash folder the move itself fails
    /// and the caller keeps the item.
    pub recycle_bin: bool,
    /// The volume and mute of the audio sessions of one process tree can be set ([`Platform::set_process_tree_volume`]):
    /// the per-wallpaper volume of web pages. Where this is `false` the call is unsupported and the caller says so once.
    pub audio_session_volume: bool,
    /// Whether another application's sound can be detected ([`Platform::other_audio_playing`]): the "play sound only
    /// while all applications are silent" rule. Windows (the audio sessions) and macOS (Core Audio's process objects).
    /// Where this is `false` the rule logs that once and stays off (D-002).
    pub other_audio_detection: bool,
    /// Session, power and screen saver state can be read and announced ([`Platform::session_snapshot`],
    /// [`Platform::screen_saver_running`], [`LoopSignals`]): the lock, sleep, user switch, log out and screen saver
    /// performance rules. Where this is `false` those rules cannot act and the service says so once (D-002).
    pub performance_signals: bool,
    /// The desktop icons can be hidden and shown ([`Platform::set_desktop_icons_visible`]) and their state read
    /// ([`Platform::desktop_icons_visible`]): the Hide desktop icons row (DESK-08). Windows and macOS; on macOS the change
    /// restarts Finder, so the Portal asks first (D-42). Where this is `false` the row is shown turned off with the reason
    /// ("Not available on" and the OS name, D-002).
    pub desktop_icons: bool,
    /// The system can be kept awake while a wallpaper plays ([`Platform::set_thread_awake`]): the Stay Awake row (DESK-11).
    /// Windows (the thread's execution state) and macOS (a power assertion); Linux has no call of its own until Phase 7.
    /// Where this is `false` the row is shown turned off with the reason, never faked (D-002).
    pub keep_awake: bool,
    /// The OS desktop picture can be set from the theme's thumbnail ([`Platform::set_os_wallpaper`]): the Background Image
    /// row (DESK-09). Windows and macOS (the open Space only, D-51); Linux has no call of its own until Phase 7. Where this
    /// is `false` the row is shown turned off with the reason, never faked (D-002).
    pub os_wallpaper: bool,
    /// The OS slideshow can be turned off ([`Platform::disable_slideshow`]): the slideshow row and the "disable slideshow"
    /// checkbox of Background Image (DESK-09). Windows only: macOS has no public call for it (D-29). Where this is `false`
    /// both are shown turned off with the reason, keeping their stored values (D-002).
    pub os_slideshow: bool,
    /// The OS shell's thumbnail of a file can be asked for ([`Platform::shell_thumbnail`]): the cover of a Gif or Video theme
    /// made without a picked one (THEM-01). Windows (the shell) and macOS (Quick Look); where this is `false` the cover is the
    /// default picture, never faked (D-002).
    pub shell_thumbnail: bool,
    /// The folders the folder guard refuses by name can be listed ([`Platform::known_folders`]): the profile, Desktop, Documents,
    /// Downloads, Program Files and Windows folders (on macOS the home folder, Desktop, Documents, Downloads, the two
    /// Applications folders, /System and /Library). Windows and macOS; Linux has no list until Phase 7, and where this is
    /// `false` only a filesystem root and the size and count limits refuse a Web or Application theme's folder (D-002, D-25).
    pub known_folders: bool,
    /// The native save dialog can be shown ([`pick_save_path`]): the tray's Create Log File (SVC-07). Windows and macOS; Linux has
    /// none until Phase 7, and where this is `false` the item does nothing and says so in the log, never faked (D-002).
    pub save_dialog: bool,
    /// The live lock screen (a credential-provider DLL that plays the theme inside LogonUI, DESK-10) can run in this process's
    /// package: Windows when the process is not WOW64 (an x86 package on 64-bit Windows cannot serve LogonUI a DLL of its own
    /// width). False on macOS and Linux, never faked (D-002); whether it works on this Windows build is
    /// `sucrose_core::lock_screen::live_support`.
    pub lock_screen_live: bool,
    /// The account's lock screen picture can be read and set ([`lock_picture::read_current`], [`lock_picture::set_picture`]): the
    /// still-image fallback of the lock screen where live playback cannot run (DESK-10, D-16). Windows only; false on macOS and
    /// Linux, never faked (D-002). With this and `lock_screen_live` both false the lock screen is unsupported.
    pub lock_screen_picture: bool,
    /// The OS draws the minimize, zoom and close buttons of a window whose title bar the app draws: the macOS traffic
    /// lights. Where this is `true` a drawn title bar must not draw buttons of its own; where it is `false` (Windows and
    /// Linux) the app draws them, as the compact Update window does (G-05-12).
    pub system_window_buttons: bool,
    /// What plays on the computer can be read, for the media keys of the Audio group: Windows (the now playing session)
    /// and macOS where `/usr/bin/perl` is, which runs the bundled reader (06-CONTEXT D-43). Whether a Mac still lets that
    /// reader ask is known only once it runs. Linux has no provider until Phase 7, and the page then gets the legacy
    /// "nothing playing" values (D-002).
    pub media_session: bool,
}

/// A picture the OS shell made of a file ([`Platform::shell_thumbnail`]): straight (not premultiplied) RGBA, `width * height * 4`
/// bytes, rows without padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels, red, green, blue, alpha.
    pub rgba: Vec<u8>,
}

/// One monitor of the OS desktop picture: the path the shell names it by and the picture it shows now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsWallpaper {
    /// The monitor's device path as the shell's desktop wallpaper object names it; it equals [`MonitorInfo::device_path`]
    /// of the same display. Empty for the one entry that stands for every monitor where that object cannot be created
    /// and the older call of the OS answers instead (Windows: `SPI_GETDESKWALLPAPER`). On macOS the display's UUID.
    pub monitor_path: String,
    /// The picture the monitor shows now; empty when it shows none (a colour).
    pub file: std::path::PathBuf,
    /// How that picture is laid on the display; `None` where the OS does not tell it with the picture (Windows).
    pub layout: Option<PictureLayout>,
}

/// How a desktop picture is laid on its display (macOS: the options of the picture), kept so that a picture that is given
/// back looks as it did. A value the OS did not answer is `None` and is not given to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PictureLayout {
    /// The scaling of the picture (`NSImageScaling`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scaling: Option<u64>,
    /// Whether the picture may be cut to fill the display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipping: Option<bool>,
    /// The colour around a picture that does not fill the display: red, green, blue and alpha of sRGB, each from 0 to
    /// 65535.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<[u16; 4]>,
}

/// What became of a picture that was asked for on one display where a picture holds only for the open Space
/// ([`Platform::set_os_wallpaper_over`]). A refusal is an error; these are the ways the OS took the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpacePicture {
    /// The display shows the picture.
    Shown,
    /// The Space open on the display did not show the picture the caller read there: another Space is open, and nothing
    /// was written.
    OtherSpace,
    /// The OS took the call, but what it answers afterwards is not the picture: it may have landed on the Space all the
    /// same, so what it replaced must be kept.
    Unconfirmed,
}

/// A processor architecture Sucrose is built for, as the prerequisites of the engines name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    /// 32-bit x86.
    X86,
    /// 64-bit x86.
    X64,
    /// 64-bit ARM.
    Arm64,
    /// A processor no prerequisite is defined for.
    Other,
}

impl Arch {
    /// The architecture this build runs on.
    #[must_use]
    pub fn current() -> Self {
        if cfg!(target_arch = "x86") {
            Self::X86
        } else if cfg!(target_arch = "x86_64") {
            Self::X64
        } else if cfg!(target_arch = "aarch64") {
            Self::Arm64
        } else {
            Self::Other
        }
    }
}

/// What the OS says about the Visual C++ Redistributable of one architecture (D-15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VcRedist {
    /// The OS lists the runtime as installed.
    pub installed: bool,
    /// The version it reports, in the OS's own spelling (empty when it reports none).
    pub version: String,
}

/// A GPU adapter of this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuAdapter {
    /// The adapter's description (for example the GPU model).
    pub name: String,
    /// The adapter's LUID in the form typeperf prints in GPU instance names (`0x00000000_0x0000A1B2`: high part,
    /// then low part), so logs and `cargo xtask measure` name an adapter the same way. On macOS the Metal device's
    /// registry id in the same form.
    pub luid: String,
    /// Dedicated video memory in MiB; on macOS the recommended working set of the Metal device.
    pub dedicated_video_memory_mb: u64,
    /// The PCI vendor id the driver reports (`0x10DE` NVIDIA, `0x1002` AMD, `0x8086` Intel, `0x1414` Microsoft's
    /// software renderer). On macOS it is read from the name (Apple is `0x106B`), 0 when the name says nothing.
    pub vendor_id: u32,
}

/// What the file manager's preference says about the desktop icons, where hiding them means changing a preference of the
/// user's that has to be given back afterwards (macOS: Finder's `CreateDesktop`, D-23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IconsSetting {
    /// The preference is absent: the icons are shown.
    Default,
    /// The preference says to show the icons.
    Shown,
    /// The preference says to hide the icons.
    Hidden,
}

/// What [`Platform::set_gpu_preference`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuPreferenceChange {
    /// The OS setting was written.
    Written,
    /// The OS setting already had the wanted preference, so nothing was written.
    Unchanged,
}

/// Why a platform call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlatformError {
    /// This OS does not provide the feature (reported through capabilities where the UI needs to know).
    #[error("{0} is not supported on this OS")]
    Unsupported(&'static str),
    /// An OS call failed.
    #[error("{context} failed with OS error {code}")]
    Os {
        /// What was being done.
        context: &'static str,
        /// The OS error code (the HRESULT on Windows).
        code: i32,
    },
    /// A library that wraps the OS failed.
    #[error("{context} failed: {message}")]
    Failed {
        /// What was being done.
        context: &'static str,
        /// What the library reported.
        message: String,
    },
    /// An elevated step of the OS did not do its work.
    #[error("{0}")]
    Elevate(#[from] ElevateError),
}

/// Why a call of [`Platform::run_elevated`] did not do its work.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ElevateError {
    /// The user refused the OS's elevation prompt (or it could not be shown): nothing was changed.
    #[error("the elevation prompt was refused")]
    UacRefused,
    /// The elevated process wrote the value, the OS did not keep it, and the original was written again.
    #[error("the OS did not keep the changed value")]
    NotKept,
    /// The elevated process refused to write: the value is not one it may change.
    #[error("the elevated process refused to change the value")]
    Refused,
    /// The elevated process could not be started or finished, or a registry call failed.
    #[error("the elevated step failed: {0}")]
    Failed(String),
}

/// Who signed a file whose signature [`Platform::verify_microsoft_signature`] accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignerInfo {
    /// The common name of the leaf signing certificate (`Microsoft Corporation` for an accepted file).
    pub subject: String,
}

/// Why a file's signature was not accepted (D-15, D-019). Every variant means: do not run the file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TrustError {
    /// The file could not be opened or read.
    #[error("the file could not be read: {0}")]
    Io(String),
    /// The file carries no signature.
    #[error("the file is not signed")]
    NotSigned,
    /// The file was changed after it was signed, or its signature is damaged.
    #[error("the signature does not match the file")]
    BadSignature,
    /// The signature does not chain to a trusted root, or the chain is expired or otherwise invalid.
    #[error("the signature is not trusted (code {code:#x})")]
    Untrusted {
        /// The OS verdict (the HRESULT-style code WinVerifyTrust returned).
        code: i32,
    },
    /// The signing certificate was revoked.
    #[error("the signing certificate was revoked")]
    Revoked,
    /// The signature is valid, but the signer is not Microsoft or the chain does not end in a Microsoft root.
    #[error("the file is not signed by Microsoft (signer: {signer})")]
    NotMicrosoft {
        /// The signer's common name, empty when it has none.
        signer: String,
    },
    /// This OS has no signature check.
    #[error("signature checks are not supported on this OS")]
    Unsupported,
    /// An OS call failed while the signer was read.
    #[error("{context} failed with OS error {code}")]
    Os {
        /// What was being done.
        context: &'static str,
        /// The OS error code.
        code: i32,
    },
}

/// The DPI awareness a thread of this process runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiAwareness {
    /// Per-Monitor-V2: coordinates are physical pixels and windows get DPI changes.
    PerMonitorV2,
    /// Per-Monitor (V1).
    PerMonitor,
    /// One DPI for the whole session.
    System,
    /// DPI virtualized by the OS.
    Unaware,
    /// The OS reported something else.
    Unknown,
    /// The OS has no such concept.
    NotApplicable,
}

/// Makes this process Per-Monitor-V2 aware and reports the awareness that is in effect afterwards. Call it before
/// any window or engine thread exists: threads inherit the process default.
pub fn init_dpi_awareness() -> DpiAwareness {
    imp::init_dpi_awareness()
}

/// Starts a sibling executable that has to outlive the caller, without a console window where the OS would open one and,
/// on macOS, in a session of its own. The Portal uses it to start the service when none runs. The child gets no handle back to the caller: the caller
/// builds `cmd` from an argument vector, never a shell string.
pub fn spawn_detached(cmd: &mut Command) -> io::Result<Child> {
    imp::spawn_detached(cmd)
}

/// Lets the process `pid` bring a window to the front once. A process the user just started holds the foreground right
/// and uses this to pass it to the Portal that is already open, so the existing window comes to the front instead of
/// only flashing in the taskbar. Fails with [`PlatformError::Unsupported`] where the OS has no such right, and with
/// [`PlatformError::Os`] when the caller does not hold it; callers log that and go on.
pub fn allow_set_foreground(pid: u32) -> Result<(), PlatformError> {
    imp::allow_set_foreground(pid)
}

/// Disconnects the server end of a named pipe, which ends the connection for every handle of it (the IPC layer uses it
/// to drop a peer whose reader thread is blocked on another handle). Windows only: other OSes have no equivalent call
/// and the IPC layer reports that itself.
#[cfg(target_os = "windows")]
pub fn disconnect_pipe(handle: std::os::windows::io::BorrowedHandle<'_>) -> Result<(), PlatformError> {
    imp::disconnect_pipe(handle)
}

/// The parts of a process's own memory, in bytes, that a measurement needs to tell apart (the heap Rust keeps alive, the
/// heap's committed pages, and the video memory the process uses). A field is `None` where the OS gives no reading:
/// it is reported, never guessed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemoryDetail {
    /// Bytes the process heap has handed out and not got back (what Rust code keeps alive).
    pub heap_allocated: Option<u64>,
    /// Bytes of the process heap the OS has committed, which stay committed after frees until the heap gives them back.
    pub heap_committed: Option<u64>,
    /// Video memory this process uses in the adapters' local segment group (dedicated memory), over all adapters.
    pub gpu_local: Option<u64>,
    /// Video memory this process uses in the adapters' non-local segment group (shared system memory), over all adapters.
    pub gpu_non_local: Option<u64>,
}

/// Reads [`MemoryDetail`] for this process. It is a measurement aid: callers read it only while they log it.
pub fn memory_detail() -> MemoryDetail {
    #[cfg(target_os = "windows")]
    {
        imp::memory_detail()
    }
    #[cfg(not(target_os = "windows"))]
    {
        MemoryDetail::default()
    }
}

/// The processes whose sound is Sucrose's own when the service is the process `root`: `root` and its descendants, and
/// every other process with a Core Audio object that [`audio::is_own`] holds for (WebKit plays a page's sound in a
/// process launchd starts). The descendants alone when Core Audio does not answer, which can take 2 s: never call it
/// under a lock or on a main loop.
#[cfg(target_os = "macos")]
#[must_use]
pub fn own_sound_processes(root: u32) -> Vec<u32> {
    imp::own_sound_processes(root)
}

/// Asks Core Audio, once in this process, to call its notification handlers on a thread of its own, so that what it
/// reports reaches a program whose main thread turns no run loop and never runs on the main loop of the service. Whoever
/// calls Core Audio calls this first. It is a call of Core Audio itself and can take as long as one: never call it under
/// a lock or on a main loop.
#[cfg(target_os = "macos")]
pub fn core_audio_on_own_thread() {
    imp::core_audio_on_own_thread();
}

/// Every process object of Core Audio, without changing anything (a measuring aid, as [`audio_session_levels`] is on
/// Windows: sound is checked by number, not by ear). No sound is read. The bundle ids it holds are for comparing only
/// and are never logged. Can take 2 s when Core Audio does not answer.
#[cfg(target_os = "macos")]
pub fn sounds() -> Result<Vec<audio::MacSound>, PlatformError> {
    imp::sounds()
}

/// Reads the volume, mute and stream peak of every audio session of the default render device whose process is in
/// `processes`, without changing anything (a measurement aid: sound is checked by number, not by ear). A session of any
/// other process is skipped by its process id; no name is ever read. Empty where the machine has no render device; an error
/// on an OS that cannot read sessions.
pub fn audio_session_levels(processes: &[u32]) -> Result<Vec<audio::SessionLevel>, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        imp::audio_session_levels(processes)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unsupported::audio_session_levels(processes)
    }
}

/// The build number of this Windows (22631 for Windows 11 23H2, 26100 for 24H2), or 0 where the OS does not answer or
/// this is not Windows. Engine switches that differ from Windows 11 24H2 on read it.
#[must_use]
pub fn os_build() -> u32 {
    #[cfg(target_os = "windows")]
    {
        imp::windows_build()
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// The product name and the maker of this computer, as the firmware reports them (the SMBIOS strings; on macOS the model
/// identifier and "Apple Inc."). Both are personal to the machine: callers show or send them only where the person allowed
/// it, and never log them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceNames {
    /// The product name (SMBIOS `SystemProductName`; macOS `hw.model`, for example `Mac15,3`): trimmed, at most 250
    /// characters; `None` when the OS gives none.
    pub model: Option<String>,
    /// The maker (SMBIOS `SystemManufacturer`): trimmed, at most 250 characters; `None` when the OS gives none.
    pub manufacturer: Option<String>,
}

/// Reads [`DeviceNames`] without WMI (Windows keeps the two strings in the registry, read only; macOS answers from
/// sysctl); both are `None` where the OS has no such source (Linux reports none until Phase 7).
#[must_use]
pub fn device_names() -> DeviceNames {
    imp::device_names()
}

/// The cursor position in pixels of the virtual screen ([`RectPx`]), or `None` where the OS cannot tell (Linux, a locked
/// session).
#[must_use]
pub fn cursor_position() -> Option<(i32, i32)> {
    imp::cursor_position()
}

/// The physical mouse button whose messages are the left-button ones: the right button while the buttons are swapped in
/// the mouse settings, else (and where the OS cannot tell) the left one.
#[must_use]
pub fn primary_button() -> input::MouseButton {
    imp::primary_button()
}

/// Whether the window under the cursor at `at` (pixels of the virtual screen) belongs to the desktop (see
/// [`input::PressGate`], `InputDesktop`): on Windows its root window is the shell's `Progman` or `WorkerW`; on macOS the
/// window that would get the press is none, or lies at the level of the desktop's icons or below (main thread only, else
/// false). True where the OS has no desktop surface, so nothing is kept from a page there.
#[must_use]
pub fn press_lands_on_desktop(at: (i32, i32)) -> bool {
    imp::press_lands_on_desktop(at)
}

/// Repaints the desktop after the last wallpaper surface is gone, so no frame of the wallpaper is left behind.
pub fn refresh_desktop() {
    imp::refresh_desktop();
}

/// Shows a surface behind the desktop icons that covers `rect`. With `picture` the surface shows the part of that larger
/// rectangle which lies over `rect`: an engine draws the whole picture into [`DesktopSurface::native_handle`] (macOS,
/// a Span where a window is shown on one display only). Without one this is `DesktopSurface::attach` on every OS.
///
/// # Errors
/// As the OS's `attach`, and [`PlatformError::Unsupported`] for a picture outside macOS.
pub fn attach_surface(rect: RectPx, picture: Option<RectPx>) -> Result<DesktopSurface, PlatformError> {
    match picture {
        None => DesktopSurface::attach(rect),
        Some(picture) => attach_part(rect, picture),
    }
}

/// Moves `surface` onto `rect`, showing its part of `picture` as [`attach_surface`] does, and reports where it really is.
/// A surface may gain or lose its picture here.
///
/// # Errors
/// As the OS's `set_rect`, and [`PlatformError::Unsupported`] for a picture outside macOS.
pub fn move_surface(
    surface: &DesktopSurface,
    rect: RectPx,
    picture: Option<RectPx>,
) -> Result<Placement, PlatformError> {
    match picture {
        None => surface.set_rect(rect),
        Some(picture) => set_part(surface, rect, picture),
    }
}

#[cfg(target_os = "macos")]
fn attach_part(rect: RectPx, picture: RectPx) -> Result<DesktopSurface, PlatformError> {
    DesktopSurface::attach_part(rect, picture)
}

#[cfg(target_os = "macos")]
fn set_part(surface: &DesktopSurface, rect: RectPx, picture: RectPx) -> Result<Placement, PlatformError> {
    surface.set_part(rect, picture)
}

#[cfg(not(target_os = "macos"))]
fn attach_part(_rect: RectPx, _picture: RectPx) -> Result<DesktopSurface, PlatformError> {
    Err(PlatformError::Unsupported("a part of a picture"))
}

#[cfg(not(target_os = "macos"))]
fn set_part(_surface: &DesktopSurface, _rect: RectPx, _picture: RectPx) -> Result<Placement, PlatformError> {
    Err(PlatformError::Unsupported("a part of a picture"))
}

/// OS integration used by the service.
pub trait Platform: Send + Sync {
    /// Short OS name for logs, the same value as `std::env::consts::OS`.
    fn name(&self) -> &'static str;

    /// Features this implementation provides.
    fn capabilities(&self) -> Capabilities;

    /// A string that identifies the current user on this machine (the account SID on Windows, the numeric uid on
    /// macOS), used to name the per-user service endpoint and to restrict it to that user.
    fn user_key(&self) -> Result<String, PlatformError> {
        Err(PlatformError::Unsupported("user identity"))
    }

    /// The connected displays, primary first. Empty where the OS cannot enumerate them.
    fn monitors(&self) -> Vec<MonitorInfo> {
        Vec::new()
    }

    /// Whether one window can show a picture over several displays. False only on macOS while "Displays have separate
    /// Spaces" is on (the default), which shows a window on one display only: Span then takes one surface per display,
    /// each showing its part of the picture ([`attach_surface`]).
    fn one_window_spans_monitors(&self) -> bool {
        true
    }

    /// The window the user is working in, or `None` where the OS cannot tell or there is none.
    fn foreground_window(&self) -> Option<ForegroundWindow> {
        None
    }

    /// Whether the desktop is in front, for `InputDesktop`: the window in front is one of the shell's desktop windows
    /// (Windows), or there is no window in front (macOS).
    fn desktop_in_front(&self) -> bool {
        let front = self.foreground_window().map(|window| window.class_name);
        input::desktop_in_front(front.as_deref(), false)
    }

    /// The state of this user's session now, or `None` where the OS cannot tell ([`Capabilities::performance_signals`]
    /// is false).
    fn session_snapshot(&self) -> Option<SessionSnapshot> {
        None
    }

    /// Whether the screen saver runs now, or `None` where the OS cannot tell.
    fn screen_saver_running(&self) -> Option<bool> {
        None
    }

    /// The UI language of the OS as a BCP 47 name (for example `tr-TR`), or `None` where the OS cannot tell. The
    /// caller maps it to one of the app's languages. On macOS it is the first preferred language of the user; Linux
    /// reports none until Phase 7. Any thread.
    fn os_ui_language(&self) -> Option<String> {
        None
    }

    /// Registers the scheduled task `name` (a folder and a name, see [`autostart::SCHEDULER_TASK`]) for the current user:
    /// it starts `exe` with no arguments, with the folder of `exe` as working directory, when the user signs in, at the
    /// limited run level and with no stored password. Writing it again updates it. Every name but Sucrose's own is
    /// refused before the Task Scheduler is asked ([`autostart::scheduler_task_parts`]), the task of the C# app in any
    /// spelling included. Fails with [`PlatformError::Unsupported`] where [`Capabilities::scheduler_startup`] is false.
    fn enable_scheduler_task(&self, name: &str, exe: &Path) -> Result<(), PlatformError> {
        let _ = (name, exe);
        Err(PlatformError::Unsupported("scheduler startup"))
    }

    /// Removes the scheduled task `name`; a missing task is success, and the folder of the task is never removed.
    fn disable_scheduler_task(&self, name: &str) -> Result<(), PlatformError> {
        let _ = name;
        Err(PlatformError::Unsupported("scheduler startup"))
    }

    /// What the OS says about the scheduled task `name` for `exe`: absent where there is no Task Scheduler.
    fn scheduler_task_state(&self, name: &str, exe: &Path) -> AutostartState {
        let _ = (name, exe);
        AutostartState::default()
    }

    /// Whether a scheduled task named `name` exists, whatever it starts. `Ok(false)` when the task or its folder is
    /// missing, and where there is no Task Scheduler (no task can be there); an error when the Task Scheduler cannot be
    /// asked. [`Platform::scheduler_task_state`] reports a task it cannot read as absent, so a caller that has to know
    /// whether a task is gone asks here.
    fn scheduler_task_exists(&self, name: &str) -> Result<bool, PlatformError> {
        let _ = name;
        Ok(false)
    }

    /// Asks the OS to give the Direct3D devices of the executable `exe` the GPU `preference` names (the per-app
    /// graphics setting on Windows). Other settings the OS keeps for that executable are preserved. macOS has no such
    /// setting: on a Mac with two GPUs high performance answers [`GpuPreferenceChange::Unchanged`], because an app
    /// without `NSSupportsAutomaticGraphicsSwitching` stays on the discrete GPU, and the other preferences fail because
    /// macOS decides.
    fn set_gpu_preference(&self, exe: &Path, preference: GpuPreference) -> Result<GpuPreferenceChange, PlatformError> {
        let _ = (exe, preference);
        Err(PlatformError::Unsupported("GPU preference"))
    }

    /// Why [`Capabilities::gpu_preference`] is false, in a few words for the log.
    fn gpu_preference_reason(&self) -> &'static str {
        "this OS has no per-app GPU preference"
    }

    /// Tells the OS which system backdrop material to draw behind `window`: on Windows 11 22H2 and later the DWM system
    /// backdrop type (Mica: main window, Tabbed: tabbed window; Acrylic and None clear it, because the Portal draws
    /// Acrylic through GPUI's accent policy). Fails with the OS error (the HRESULT on Windows) when the OS refuses, and
    /// with [`PlatformError::Unsupported`] where [`Capabilities::window_backdrop`] is false; nothing is changed then.
    fn set_window_backdrop(
        &self,
        window: &dyn raw_window_handle::HasWindowHandle,
        backdrop: sucrose_core::settings::Backdrop,
    ) -> Result<(), PlatformError> {
        let _ = (window, backdrop);
        Err(PlatformError::Unsupported("window backdrop"))
    }

    /// Hides `window`, a top-level window of this process, at once. Call it on the thread that owns the window: what the
    /// hide sends to it (its deactivation) and to the window the OS activates instead reaches their window procedures
    /// before the call returns, so the caller must hold nothing those borrow. Hiding a hidden window does nothing. Fails
    /// with [`PlatformError::Failed`] for a window of another thread or one that no longer exists, and with
    /// [`PlatformError::Unsupported`] where the OS offers no such call here.
    fn hide_window(&self, window: raw_window_handle::RawWindowHandle) -> Result<(), PlatformError> {
        let _ = window;
        Err(PlatformError::Unsupported("hiding a window"))
    }

    /// Tells the library that made `window`, a top-level window of this process, once more that it is on the screen, as
    /// macOS does when a covered window comes back. That is where GPUI asks macOS for a new display link, which paces its
    /// drawing; an old one can fall silent while its window is in full view. Call it on the thread that owns the window,
    /// holding nothing its handlers borrow. Fails with [`PlatformError::Unsupported`] where windows draw without one.
    fn restart_drawing(&self, window: raw_window_handle::RawWindowHandle) -> Result<(), PlatformError> {
        let _ = window;
        Err(PlatformError::Unsupported("starting a window's drawing again"))
    }

    /// Moves `window`, a top-level window of this process, so that the top-left corner of its client area is at `origin`,
    /// in physical pixels of the virtual screen (the space of [`MonitorInfo::rect`]); its size, z-order and activation stay
    /// as they are. Where the client lies inside the window is read from the window, not assumed, so it lands exactly for
    /// a frame of any shape (GPUI on Windows asks for a window rectangle with half of the frame above the client, but a
    /// window whose title bar the app draws has none there). A client already at `origin` is not moved. Call it on the
    /// thread that owns the window, holding nothing its handlers borrow: the move reaches its window procedure before the
    /// call returns. A move onto a monitor of another DPI lets the OS rescale the window, so keep `origin` on the monitor
    /// the window is on. Fails with [`PlatformError::Failed`] for a window of another thread or one that no longer exists,
    /// with [`PlatformError::Os`] when the OS refuses the move, and with [`PlatformError::Unsupported`] where the OS offers
    /// no such call here.
    fn place_client(
        &self,
        window: raw_window_handle::RawWindowHandle,
        origin: (i32, i32),
    ) -> Result<(), PlatformError> {
        let _ = (window, origin);
        Err(PlatformError::Unsupported("placing a window's client area"))
    }

    /// Every GPU adapter, to name a LUID. The order is the OS's enumeration order and is not evidence of which
    /// adapter a device of this process uses (see [`Platform::default_gpu_adapter`]). Empty where the OS has none to
    /// report.
    fn gpu_adapters(&self) -> Vec<GpuAdapter> {
        Vec::new()
    }

    /// The adapter a graphics device of this process gets when it names no adapter, read back from such a device, so
    /// it reflects the OS GPU preference. While no `d3d11-adapter` is set this is the adapter libmpv's video device
    /// uses. `None` where it cannot be determined.
    fn default_gpu_adapter(&self) -> Option<GpuAdapter> {
        None
    }

    /// The Visual C++ Redistributable of `arch` as the OS lists it, or `None` where the OS has no such prerequisite
    /// (only Windows needs it). A Windows machine without the runtime answers `Some` with `installed` false.
    fn vc_redist(&self, arch: Arch) -> Option<VcRedist> {
        let _ = arch;
        None
    }

    /// Checks that the executable at `path` carries an Authenticode signature that verifies, whose leaf signer is
    /// `Microsoft Corporation` and whose chain ends in a Microsoft root (D-15, D-019). The check is the only authority
    /// for running a downloaded installer: where it cannot be made the answer is [`TrustError::Unsupported`], never a
    /// pass.
    fn verify_microsoft_signature(&self, path: &Path) -> Result<SignerInfo, TrustError> {
        let _ = path;
        Err(TrustError::Unsupported)
    }

    /// The common name of the leaf signer of the Authenticode signature of the file at `path`, answered only when the OS trusts that
    /// signature (the update check of D-11: the Ed25519 signature is the anchor, Authenticode is looked at only when the OS
    /// trusts it). `Ok(None)` means no trusted publisher: the file carries no signature, or one the OS does not trust (a self-signed or
    /// test signature, an unknown root, an expired or revoked certificate). A file changed after it was signed is
    /// [`TrustError::BadSignature`]. Where the OS has no Authenticode the answer is [`TrustError::Unsupported`].
    fn authenticode_publisher(&self, path: &Path) -> Result<Option<String>, TrustError> {
        let _ = path;
        Err(TrustError::Unsupported)
    }

    /// Sets the volume (0.0 to 1.0) and the mute of every audio session whose process is `root_pid` or one of its descendants
    /// and of no other process, and returns how many sessions it changed. A session that ends between the listing and the
    /// change is skipped, and a process that plays nothing gives 0, not an error. The root is the caller's own process id,
    /// never a value that came over IPC (T-04-112). Fails with [`PlatformError::Unsupported`] where
    /// [`Capabilities::audio_session_volume`] is false.
    fn set_process_tree_volume(&self, root_pid: u32, level: f32, muted: bool) -> Result<usize, PlatformError> {
        let _ = (root_pid, level, muted);
        Err(PlatformError::Unsupported("per-process audio session volume"))
    }

    /// Whether any application outside the process tree of `own_root` plays sound now. On Windows: an active, unmuted
    /// session above volume 0 on the default render device that is not the system sounds. On macOS: a process whose
    /// output runs, on any device, that is not the alert sound service and not Sucrose's own ([`audio::is_own`]);
    /// macOS shows no level or mute of another program. The sessions are only read, never changed, and no application
    /// is named. No render device or no session is `false`. A call of Core Audio that does not return fails after at
    /// most 2 s. Fails with [`PlatformError::Unsupported`] where
    /// [`Capabilities::other_audio_detection`] is false; `own_root` is the caller's own process id, never a value that came
    /// over IPC.
    fn other_audio_playing(&self, own_root: u32) -> Result<bool, PlatformError> {
        let _ = own_root;
        Err(PlatformError::Unsupported("detecting another application's sound"))
    }

    /// Opens the `https://` address `url` in the default browser. Anything that is not an https address
    /// ([`is_https_url`]) is refused with [`PlatformError::Failed`] and nothing is started. Any thread.
    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        let _ = url;
        Err(PlatformError::Unsupported("opening an address"))
    }

    /// Opens `pane` of the OS's settings; on macOS System Settings itself is opened when macOS refuses the pane's
    /// address. Any thread.
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where the OS has no such pane, [`PlatformError::Failed`] when nothing could be
    /// opened.
    fn open_settings_pane(&self, pane: SettingsPane) -> Result<(), PlatformError> {
        let _ = pane;
        Err(PlatformError::Unsupported("opening the system settings"))
    }

    /// Whether this OS asks a person for something Sucrose tells about. Where it does not, every
    /// [`Permission`] reads as granted, nothing is asked and the Portal is told nothing. Any thread.
    fn has_permissions(&self) -> bool {
        false
    }

    /// What the OS says about `permission` right now, without asking the person anything; `None` when the OS gives no
    /// answer at all, which is never read as a refusal. A running process may keep being told its first answer (macOS).
    /// Any thread.
    fn permission_state(&self, permission: Permission) -> Option<PermissionState> {
        let _ = permission;
        Some(PermissionState::Granted)
    }

    /// Asks the person for `permission` where the OS has a question for it, and hands the answer to `done`, on any
    /// thread and possibly before this returns. Nothing waits for the answer. Where the OS asks nothing, `done` gets a
    /// yes at once. Any thread.
    fn request_permission(&self, permission: Permission, done: Box<dyn FnOnce(bool) + Send>) {
        let _ = permission;
        done(true);
    }

    /// Looks once whether the OS keeps Sucrose from `port` of `host`, a device of the home network
    /// ([`local_net::lan_target`]), and hands `done` whether it does, on any thread and possibly before this returns.
    /// macOS 15 and newer open one connection that carries no data and may wait for over 20 seconds; everything else
    /// answers at once that nothing is blocked. Any thread.
    fn look_at_local_network(&self, host: &str, port: u16, done: Box<dyn FnOnce(bool) + Send>) {
        local_net::look(host, port, done);
    }

    /// Whether a click on the wallpaper moves the other windows aside, `None` where the OS has no such setting (macOS:
    /// "Click wallpaper to reveal desktop" set to Always, D-26). It is read and never written. Any thread.
    fn click_reveals_desktop(&self) -> Option<bool> {
        None
    }

    /// Runs the installer at `path` with `args` through the OS shell, so the OS shows its own elevation prompt where
    /// the installer asks for one (Sucrose never elevates itself), waits for it to end and returns its exit code. A
    /// refused prompt or a launch failure is a [`PlatformError::Os`].
    fn run_installer(&self, path: &Path, args: &str) -> Result<i32, PlatformError> {
        let _ = (path, args);
        Err(PlatformError::Unsupported("installer launch"))
    }

    /// Runs the verb `verb` in the elevated helper (`sucrose-elevate.exe` beside the running executable, [`ELEVATE_EXE`],
    /// D-054), through the OS's own elevation prompt (Sucrose never elevates itself otherwise), waits for it and maps what
    /// came of it. The command line of the elevated process is `--elevated <verb>` and nothing else. A missing helper is an
    /// [`ElevateError::Failed`] before any prompt opens. Where [`Capabilities::priority_startup`] is false the call fails.
    ///
    /// # Errors
    /// [`ElevateError::UacRefused`] for a refused prompt, [`ElevateError::NotKept`] and [`ElevateError::Refused`] for what
    /// the elevated process reports, [`ElevateError::Failed`] otherwise.
    fn run_elevated(&self, verb: ElevatedVerb) -> Result<(), ElevateError> {
        let _ = verb;
        Err(ElevateError::Failed(
            "an elevated step is not supported on this OS".to_owned(),
        ))
    }

    /// Whether Sucrose's own path (`exe`) is a token of the machine-wide Userinit value: read without elevation. A value
    /// that cannot be read counts as absent, and so does every OS without such a value.
    fn userinit_state(&self, exe: &Path) -> AutostartState {
        let _ = exe;
        AutostartState::default()
    }

    /// Whether Sucrose's own path (`exe`) is a token of the machine-wide Userinit value, for a caller that has to know
    /// whether the token is gone: [`Platform::userinit_state`] reports a value it cannot read as absent. `Ok(false)` where
    /// there is no such value (every OS but Windows, and a missing key or value there) and for a value that is not a
    /// plain string, which the elevated verb never writes to and refuses to change ([`userinit::token_exists`]).
    ///
    /// # Errors
    /// The read itself failed (access denied or another registry error): whether the token is there is not known.
    fn userinit_exists(&self, exe: &Path) -> Result<bool, PlatformError> {
        let _ = exe;
        Ok(false)
    }

    /// Whether the desktop icons are shown now (read from the shell, on macOS from Finder's preference; no change), or
    /// `None` where the OS has no such state or the shell cannot be read. A caller that shows the state asks
    /// [`Capabilities::desktop_icons`] first.
    fn desktop_icons_visible(&self) -> Option<bool> {
        None
    }

    /// Shows (`true`) or hides (`false`) the desktop icons and returns the state read back afterwards. The window that
    /// takes the command is looked up on every call, nothing is sent when the desktop already is in the asked state, and
    /// the icons are never stored as a setting (DESK-08).
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where [`Capabilities::desktop_icons`] is false; [`PlatformError::Failed`] when the
    /// shell has no icon window now or did not take the command.
    fn set_desktop_icons_visible(&self, visible: bool) -> Result<bool, PlatformError> {
        let _ = visible;
        Err(PlatformError::Unsupported("hiding the desktop icons"))
    }

    /// What the file manager's preference for the desktop icons says now, where the OS keeps them in one that has to be
    /// given back after a change (macOS: Finder's `CreateDesktop`). `None` where there is no such preference: a caller
    /// then changes the icons with [`Platform::set_desktop_icons_visible`] and stores nothing.
    fn desktop_icons_setting(&self) -> Option<IconsSetting> {
        None
    }

    /// Writes that preference ([`IconsSetting::Default`] removes it) and, with `restart`, restarts the file manager so that
    /// it takes effect: its open windows close and come back. A restart takes seconds and must run on a worker thread.
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where [`Platform::desktop_icons_setting`] is `None`; [`PlatformError::Failed`] or
    /// [`PlatformError::Os`] when the preference was not written, the file manager is not running or did not come back.
    fn write_desktop_icons_setting(&self, setting: IconsSetting, restart: bool) -> Result<(), PlatformError> {
        let _ = (setting, restart);
        Err(PlatformError::Unsupported("hiding the desktop icons"))
    }

    /// Asks the OS, for the calling thread, to keep the system and the display awake (`true`) or withdraws that request
    /// (`false`). The request belongs to the thread that made it and ends with it, so the caller keeps one thread for it
    /// (the keep-awake module, DESK-11). No elevation is involved.
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where [`Capabilities::keep_awake`] is false; [`PlatformError::Failed`] when the OS
    /// refused the request.
    fn set_thread_awake(&self, on: bool) -> Result<(), PlatformError> {
        let _ = on;
        Err(PlatformError::Unsupported("keeping the system awake"))
    }

    /// Says that a wallpaper of this process moves (`true`) or that none does any more (`false`). On macOS the process
    /// then holds one `NSProcessInfo` activity, which asks macOS not to slow it down (App Nap) and leaves idle sleep
    /// allowed: it never keeps the system or the display awake, only [`Platform::set_thread_awake`] does that. A call
    /// with the value in force changes nothing. Does nothing on the other systems (D-087).
    fn set_playing_activity(&self, on: bool) {
        let _ = on;
    }

    /// The execution state the whole system holds now (the `ES_*` bits that every program's request adds up to), or `None`
    /// where there is none: what a test reads to see that a request of this process reached the OS. Needs no elevation.
    fn system_execution_state(&self) -> Option<u32> {
        None
    }

    /// The monitors of the OS desktop picture in the shell's index order, each with the picture it shows now. Only
    /// monitors that are attached now are listed: one the shell still remembers a picture for is left out, so it is
    /// never read, set or restored. Reads only; empty where the OS has no such call (Linux). On macOS these are the
    /// pictures of the Space that is open on each display, whatever [`Capabilities::os_wallpaper`] says.
    ///
    /// # Errors
    /// When the shell's monitors or one of their pictures cannot be read, or the shell lists monitors and none of them is
    /// attached. That is never answered as "no monitor" or "no picture", because the caller saves the user's picture from
    /// this answer before it writes.
    fn os_wallpapers(&self) -> Result<Vec<OsWallpaper>, PlatformError> {
        Ok(Vec::new())
    }

    /// Sets `file` as the OS desktop picture of the monitor `monitor_path` (as [`OsWallpaper::monitor_path`] names it), or
    /// of every monitor with `None`, filled to the monitor. This writes the user's desktop picture: it is called only for
    /// a theme's thumbnail the user asked for, or to restore the picture saved before (DESK-09).
    ///
    /// On macOS only the Space that is open on a display changes, and the picture is read back.
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where the OS has no such call (Linux); [`PlatformError::Os`] when the OS refused
    /// the picture; [`PlatformError::Failed`] when macOS did not keep it.
    fn set_os_wallpaper(&self, monitor_path: Option<&str>, file: &Path) -> Result<(), PlatformError> {
        let _ = (monitor_path, file);
        Err(PlatformError::Unsupported("setting the OS wallpaper"))
    }

    /// Sets `file` on the display `monitor_path` where a picture holds only for the open Space
    /// ([`Platform::os_wallpaper_is_per_space`]), only while the Space open there still shows `expected`, the picture the
    /// caller read on it: the OS writes to whatever Space is open at that moment, so the look and the write are one step.
    /// Tells a call the OS refused from one it took without the display showing the picture afterwards. `layout` is how the
    /// picture is laid; with `None` it fills the display.
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where a picture does not hold per Space; an error when the OS refused the picture or
    /// the display is not there: the Space then shows what it showed.
    fn set_os_wallpaper_over(
        &self,
        monitor_path: &str,
        file: &Path,
        expected: &Path,
        layout: Option<&PictureLayout>,
    ) -> Result<SpacePicture, PlatformError> {
        let _ = (monitor_path, file, expected, layout);
        Err(PlatformError::Unsupported("setting the picture of a Space"))
    }

    /// Whether [`Platform::set_os_wallpaper`] can bring back what every monitor shows now. False on macOS where one shows
    /// an Aerial, a dynamic or a folder picture, or macOS cannot tell (D-25).
    fn os_wallpaper_restorable(&self) -> bool {
        true
    }

    /// Whether setting `picture`, one a monitor showed before, brings back what it showed then: the rule a restore
    /// applies. False on macOS for the system's default desktop file, an Aerial, a folder, a `.madesktop` file and a
    /// `.heic` or `.heif` of the system's own (D-25), which a path alone does not bring back. It refuses less than
    /// [`Platform::os_wallpaper_restorable`], which only decides whether the person is asked first: a `.heic` photo of
    /// their own is given back.
    fn os_picture_restorable(&self, picture: &Path) -> bool {
        let _ = picture;
        true
    }

    /// Whether a desktop picture holds only for the Space that is open on a monitor (macOS, D-51), so what a picture
    /// replaced has to be kept Space by Space.
    fn os_wallpaper_is_per_space(&self) -> bool {
        false
    }

    /// Whether the OS desktop background is a slideshow now, or `None` where there is no such state or it cannot be read.
    /// Reads only.
    fn slideshow_active(&self) -> Option<bool> {
        None
    }

    /// Turns the OS slideshow off by setting each monitor's current picture again as a static one (the legacy
    /// `DisableSlideshow`) and returns whether anything was changed: `false`, with nothing written, when no slideshow is
    /// active or its state cannot be read.
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where [`Capabilities::os_slideshow`] is false; an error when the OS refused a
    /// picture or the background still is a slideshow afterwards.
    fn disable_slideshow(&self) -> Result<bool, PlatformError> {
        Err(PlatformError::Unsupported("turning the OS slideshow off"))
    }

    /// The OS shell's thumbnail of the file `path`, at most `max` by `max` pixels, as the shell's thumbnail cache or its
    /// thumbnail handler gives it (never the file's icon): the legacy `ShellObject.Thumbnail` with `ThumbnailOnly`. It is called
    /// from a worker thread, never the service loop. On Windows it enters and leaves its own COM apartment; on macOS it asks
    /// Quick Look and waits at most 30 s. An error never names the path.
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] where [`Capabilities::shell_thumbnail`] is false; [`PlatformError::Os`] when the file
    /// is missing or the shell has no thumbnail for it.
    fn shell_thumbnail(&self, path: &Path, max: u32) -> Result<Thumbnail, PlatformError> {
        let _ = (path, max);
        Err(PlatformError::Unsupported("the shell thumbnail"))
    }

    /// The folders the folder guard of Web and Application themes refuses by name, from the OS's own list of known folders. It
    /// is empty and case-sensitive where [`Capabilities::known_folders`] is false: there only a filesystem root and the limits
    /// refuse. It reads the OS list only, never the folders' contents.
    fn known_folders(&self) -> sucrose_core::guard::KnownFolders {
        sucrose_core::guard::KnownFolders::default()
    }
}

/// The work of the elevated Sucrose process for `verb` (`sucrose-elevate.exe --elevated <verb>`) and its exit code (see
/// [`userinit::EXIT_DONE`] and the other `EXIT_` constants). Writes nothing unless the process is elevated.
pub fn run_verb(verb: ElevatedVerb) -> u8 {
    imp::run_verb(verb)
}

/// Runs the verb `verb` in the elevated helper `helper` (a file named [`ELEVATE_EXE`]) through the OS's own elevation prompt, like
/// [`Platform::run_elevated`] but with the helper the caller names instead of the one beside the running executable: the setup
/// runs the helper of the App folder it just installed. The command line of the elevated process is `--elevated <verb>` and
/// nothing else. A path that is not an existing helper is an error before any prompt opens.
///
/// # Errors
/// [`ElevateError::UacRefused`] for a refused prompt, [`ElevateError::NotKept`] and [`ElevateError::Refused`] for what the
/// elevated process reports, [`ElevateError::Failed`] otherwise and on every OS but Windows.
pub fn run_elevated_at(helper: &Path, verb: ElevatedVerb) -> Result<(), ElevateError> {
    #[cfg(target_os = "windows")]
    {
        imp::run_elevated_at(helper, verb)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (helper, verb);
        Err(ElevateError::Failed(
            "an elevated step is not supported on this OS".to_owned(),
        ))
    }
}

/// The implementation for the OS this binary was built for.
pub fn current() -> Box<dyn Platform> {
    Box::new(imp::Current)
}

#[cfg(test)]
mod tests {
    #[test]
    fn current_matches_the_build_target() {
        assert_eq!(super::current().name(), std::env::consts::OS);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn one_window_spans_and_a_part_of_a_picture_is_unsupported_outside_macos() {
        let rect = super::RectPx {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        };

        assert!(super::current().one_window_spans_monitors());
        assert!(matches!(
            super::attach_surface(rect, Some(rect)),
            Err(super::PlatformError::Unsupported("a part of a picture"))
        ));
    }

    #[test]
    fn no_capability_is_claimed_by_default() {
        let text = format!("{:?}", super::Capabilities::default());

        assert!(!text.contains("true"), "{text}");
        assert!(!super::Capabilities::default().embed_application);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn shell_thumbnail_is_unsupported_where_the_os_reports_no_capability() {
        let platform = super::current();

        assert!(!platform.capabilities().shell_thumbnail);
        assert!(matches!(
            platform.shell_thumbnail(std::path::Path::new("a.gif"), 1024),
            Err(super::PlatformError::Unsupported(_))
        ));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn known_folders_is_empty_where_the_os_reports_no_capability() {
        let platform = super::current();

        assert!(!platform.capabilities().known_folders);
        assert!(platform.known_folders().entries.is_empty());
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn memory_detail_is_empty_where_the_os_has_no_reading() {
        assert_eq!(super::memory_detail(), super::MemoryDetail::default());
    }

    #[test]
    fn a_picture_is_scaled_down_to_the_side_it_may_have() {
        use super::fit_within;

        assert_eq!(fit_within(96, 64, 1024), Some((96, 64)));
        assert_eq!(fit_within(1920, 1080, 1024), Some((1024, 576)));
        assert_eq!(fit_within(1080, 1920, 1024), Some((576, 1024)));
        assert_eq!(fit_within(5000, 1, 1024), Some((1024, 1)));
        assert_eq!(fit_within(0, 64, 1024), None);
        assert_eq!(fit_within(64, 0, 1024), None);
    }

    #[test]
    fn premultiplied_colors_become_straight() {
        // Opaque and clear pixels stay; half alpha doubles the color and never passes 255.
        let mut pixels = [10, 20, 30, 255, 0, 0, 0, 0, 64, 32, 200, 128];

        super::un_premultiply(&mut pixels);

        assert_eq!(pixels, [10, 20, 30, 255, 0, 0, 0, 0, 128, 64, 255, 128]);
    }

    #[test]
    fn the_settings_pane_has_one_fixed_address() {
        let pane = super::SettingsPane::LoginItems;
        let address = "x-apple.systempreferences:com.apple.LoginItems-Settings.extension";

        assert_eq!(pane.url(), address);
        assert_eq!(
            pane.targets(),
            [address, "file:///System/Applications/System%20Settings.app"]
        );
        // Neither target is an address open_url takes, so no caller reaches them with a text of its own.
        assert!(pane.targets().iter().all(|target| !super::is_https_url(target)));
    }

    #[test]
    fn the_audio_pane_has_an_address_and_a_fallback() {
        let pane = super::SettingsPane::SystemAudio;
        let address = "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_AudioCapture";

        assert_eq!(pane.url(), address);
        assert_eq!(
            pane.targets(),
            [address, "file:///System/Applications/System%20Settings.app"]
        );
        assert!(pane.targets().iter().all(|target| !super::is_https_url(target)));
    }

    #[test]
    fn the_input_panes_have_addresses_and_a_fallback() {
        use super::SettingsPane;
        const PRIVACY: &str = "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?";
        for (pane, address) in [
            (SettingsPane::InputMonitoring, format!("{PRIVACY}Privacy_ListenEvent")),
            (SettingsPane::Accessibility, format!("{PRIVACY}Privacy_Accessibility")),
            (
                SettingsPane::DesktopAndDock,
                "x-apple.systempreferences:com.apple.Desktop-Settings.extension".to_owned(),
            ),
        ] {
            assert_eq!(pane.url(), address);
            assert_eq!(
                pane.targets(),
                [pane.url(), "file:///System/Applications/System%20Settings.app"]
            );
            assert!(pane.targets().iter().all(|target| !super::is_https_url(target)));
        }
    }

    #[test]
    fn the_network_and_folder_panes_have_addresses_and_a_fallback() {
        use super::SettingsPane;
        const PRIVACY: &str = "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?";
        for (pane, address) in [
            (SettingsPane::LocalNetwork, format!("{PRIVACY}Privacy_LocalNetwork")),
            (
                SettingsPane::FilesAndFolders,
                format!("{PRIVACY}Privacy_FilesAndFolders"),
            ),
        ] {
            assert_eq!(pane.url(), address);
            assert_eq!(
                pane.targets(),
                [pane.url(), "file:///System/Applications/System%20Settings.app"]
            );
            assert!(pane.targets().iter().all(|target| !super::is_https_url(target)));
        }
    }

    #[test]
    fn only_macos_refuses_a_folder_with_eperm() {
        use super::refused_by_macos;

        assert!(refused_by_macos("macos", Some(1)), "EPERM: a privacy refusal");
        assert!(!refused_by_macos("macos", Some(13)), "EACCES: plain permissions");
        assert!(!refused_by_macos("macos", Some(2)));
        assert!(!refused_by_macos("macos", None));
        for other in ["linux", "windows"] {
            assert!(!refused_by_macos(other, Some(1)), "{other}");
        }
        // The running system answers through the same rule.
        let error = std::io::Error::from_raw_os_error(1);
        assert_eq!(super::folder_refused(&error), cfg!(target_os = "macos"));
        assert!(!super::folder_refused(&std::io::Error::from(
            std::io::ErrorKind::PermissionDenied
        )));
    }

    #[test]
    fn a_refused_pane_opens_system_settings_itself() {
        let targets = super::SettingsPane::LoginItems.targets();
        let ask = |accepted: Option<&str>| {
            let mut asked = Vec::new();
            let opened = super::open_first(&targets, |target| {
                asked.push(target.to_owned());
                accepted == Some(target)
            });
            (opened, asked)
        };

        assert_eq!(ask(Some(targets[0])), (Some(targets[0]), vec![targets[0].to_owned()]));
        let both = targets.map(str::to_owned).to_vec();
        assert_eq!(ask(Some(targets[1])), (Some(targets[1]), both.clone()));
        assert_eq!(ask(None), (None, both));
    }

    #[test]
    fn only_https_addresses_with_a_host_may_be_opened() {
        use super::is_https_url;
        assert!(is_https_url("https://github.com/Taiizor/Sucrose/issues/new/choose"));
        assert!(is_https_url("https://example.org"));
        assert!(is_https_url("https://example.org?x=1"));
        for refused in [
            "http://github.com",
            "HTTPS://github.com",
            "file:///C:/Windows/System32/calc.exe",
            "calc.exe",
            "C:\\Windows\\notepad.exe",
            "https://",
            "https:///path",
            "https://?x=1",
            "https://exa mple.org",
            "https://example.org/\n",
            "https://example.org/\u{0}",
            "ftp://example.org",
            "javascript:alert(1)",
            "",
        ] {
            assert!(!is_https_url(refused), "{refused:?}");
        }
    }

    fn item(action: super::TrayAction, text: &str, enabled: bool) -> super::TrayEntry {
        super::TrayEntry::Item {
            action,
            text: text.to_owned(),
            enabled,
        }
    }

    #[test]
    fn a_menu_with_other_texts_or_flags_keeps_its_structure() {
        use super::TrayAction::{Exit, Open};
        let old = [
            item(Open, "Open Sucrose", true),
            super::TrayEntry::Separator,
            item(Exit, "Exit", true),
        ];
        let relabelled = [
            item(Open, "Sucrose'yi Aç", false),
            super::TrayEntry::Separator,
            item(Exit, "Çıkış", true),
        ];
        assert!(super::TrayEntry::same_structure(&old, &relabelled));
        assert!(super::TrayEntry::same_structure(&[], &[]));
    }

    #[test]
    fn a_menu_with_other_actions_or_separators_has_another_structure() {
        use super::TrayAction::{CloseWallpapers, Exit, Open};
        let old = [
            item(Open, "a", true),
            super::TrayEntry::Separator,
            item(Exit, "b", true),
        ];
        let fewer = [item(Open, "a", true), item(Exit, "b", true)];
        let swapped = [
            item(Open, "a", true),
            super::TrayEntry::Separator,
            item(CloseWallpapers, "b", true),
        ];
        let separator_moved = [
            super::TrayEntry::Separator,
            item(Open, "a", true),
            item(Exit, "b", true),
        ];
        assert!(!super::TrayEntry::same_structure(&old, &fewer));
        assert!(!super::TrayEntry::same_structure(&old, &swapped));
        assert!(!super::TrayEntry::same_structure(&old, &separator_moved));
    }

    fn submenu(items: Vec<super::TrayEntry>) -> super::TrayEntry {
        super::TrayEntry::Submenu {
            text: "Customize Wallpaper".to_owned(),
            enabled: true,
            items,
        }
    }

    #[test]
    fn a_submenu_keeps_its_structure_while_its_items_only_change_text_or_flag() {
        use super::TrayAction::{Customize, Exit};
        let old = [
            submenu(vec![
                item(Customize(0), "Monitor 1: a", true),
                item(Customize(1), "Monitor 2: b", true),
            ]),
            item(Exit, "Exit", true),
        ];
        let relabelled = [
            super::TrayEntry::Submenu {
                text: "Customize Wallpaper (Paused)".to_owned(),
                enabled: false,
                items: vec![
                    item(Customize(0), "Monitor 1: c", false),
                    item(Customize(1), "Monitor 2: d", false),
                ],
            },
            item(Exit, "Exit", true),
        ];
        assert!(super::TrayEntry::same_structure(&old, &relabelled));
    }

    #[test]
    fn a_submenu_with_other_actions_or_a_plain_item_in_its_place_has_another_structure() {
        use super::TrayAction::{Customize, Exit};
        let old = [
            submenu(vec![item(Customize(0), "a", true), item(Customize(1), "b", true)]),
            item(Exit, "x", true),
        ];
        let other_slot = [
            submenu(vec![item(Customize(0), "a", true), item(Customize(2), "b", true)]),
            item(Exit, "x", true),
        ];
        let fewer = [submenu(vec![item(Customize(0), "a", true)]), item(Exit, "x", true)];
        let direct = [item(Customize(0), "a", true), item(Exit, "x", true)];
        let empty = [submenu(Vec::new()), item(Exit, "x", true)];
        for other in [&other_slot[..], &fewer[..], &direct[..], &empty[..]] {
            assert!(!super::TrayEntry::same_structure(&old, other), "{other:?}");
        }
    }

    #[test]
    fn a_platform_that_says_nothing_cannot_start_a_window_hidden() {
        assert!(!super::Capabilities::default().hidden_window_start);
    }

    #[test]
    fn a_platform_that_says_nothing_leaves_the_window_buttons_to_the_app() {
        assert!(!super::Capabilities::default().system_window_buttons);
    }
}

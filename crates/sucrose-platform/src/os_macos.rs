//! macOS implementation: the event loop and its application object, the session, power and screen saver signals, the identity of the user, the
//! monitors, the window in front, the desktop surface with the held frame of a Heavy pause, the power assertion of Stay
//! Awake, the activity of a playing wallpaper, the GPUs, the language, addresses, known folders, device name and clock
//! (shell.rs), the save panel, the thumbnail of a file, Finder's desktop icons, the desktop picture, the menu bar icon
//! and start at login, which processes have sound (audio.rs), what macOS says of a permission and its question
//! (permission.rs, accessibility.rs) and the mouse a web wallpaper is played with (input.rs); the rest is still
//! unsupported.rs.

mod accessibility;
mod activity;
mod application;
mod audio;
mod awake;
mod desktop_icons;
mod display;
mod event_loop;
mod foreground;
mod gpu;
mod hold;
mod input;
mod login_item;
mod observers;
mod os_wallpaper;
mod permission;
mod responsible;
mod save_dialog;
mod session;
mod shell;
mod surface;
mod thumbnail;
mod tray;
mod window;

use std::{
    io,
    os::unix::process::CommandExt as _,
    path::Path,
    process::{Child, Command},
};

use sucrose_core::guard::KnownFolders;

use crate::{
    Capabilities, ForegroundWindow, GpuAdapter, GpuPreference, GpuPreferenceChange, IconsSetting, MonitorInfo,
    OsWallpaper, Permission, PermissionState, PictureLayout, Platform, PlatformError, SessionSnapshot, SettingsPane,
    SpacePicture, Thumbnail, icons_mac, known_mac,
};

pub use crate::unsupported::{AppProcess, RendererJob};
pub(crate) use crate::unsupported::{
    allow_set_foreground, current_session_id, error_sound, init_dpi_awareness, legacy_entry, primary_button,
    program_files_dir, provider_registered, read_current_picture, receive_medium, refresh_desktop, run_verb,
    serve_medium, set_lock_picture, show_error_box, userinit_value, windows_ubr,
};
pub use activity::playing_activity;
pub(crate) use audio::{core_audio_on_own_thread, own_sound_processes, sounds};
pub use display::{WindowEntry, window_server_windows};
pub use event_loop::{EventLoop, LoopProxy, LoopTimers};
pub use foreground::foreground_description;
pub(crate) use input::{cursor_position, press_lands_on_desktop};
pub use input::{double_click_interval, key_event, screen_point, unwindowed, wheel_event};
pub(crate) use login_item::{
    autostart_state, disable_autostart, enable_autostart, repair_autostart, replace_item_with_file, take_new_login_item,
};
pub(crate) use save_dialog::pick_save_path;
pub use session::LoopSignals;
pub(crate) use shell::{device_names, monotonic_ns};
pub use surface::{DesktopSurface, surface_level};
pub use tray::Tray;

/// Starts `cmd` in a session of its own, so that the end of the process that started it, or of the launchd job that one
/// came from (the login start, `sucrose --login`), does not end it. Its stdin, stdout and stderr stay as the caller set
/// them: the Portal hands its crash over a piped stdin. Only for programs that outlive their starter; the renderers are
/// started by [`RendererJob`], in the service's session.
pub(crate) fn spawn_detached(cmd: &mut Command) -> io::Result<Child> {
    // SAFETY: the closure is all that runs in the forked child before `exec`: it calls `setsid`, which is
    // async-signal-safe, and reads `errno`. It allocates nothing and takes no lock.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    cmd.spawn()
}

pub(crate) struct Current;

impl Platform for Current {
    fn name(&self) -> &'static str {
        "macos"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            desktop_wallpaper: true,
            autostart: true,
            recycle_bin: true,
            system_window_buttons: true,
            performance_signals: true,
            fullscreen_detection: true,
            desktop_icons: true,
            keep_awake: true,
            os_wallpaper: true,
            known_folders: true,
            save_dialog: true,
            shell_thumbnail: true,
            other_audio_detection: true,
            gpu_preference: gpu::has_gpu_choice(),
            media_session: Path::new("/usr/bin/perl").is_file(),
            ..Capabilities::default()
        }
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        display::monitors()
    }

    fn one_window_spans_monitors(&self) -> bool {
        display::one_window_spans_monitors()
    }

    fn restart_drawing(&self, window: raw_window_handle::RawWindowHandle) -> Result<(), PlatformError> {
        window::restart_drawing(window)
    }

    fn foreground_window(&self) -> Option<ForegroundWindow> {
        foreground::foreground_window()
    }

    // No window in front is the desktop: Finder in front without a window (06-CONTEXT D-13).
    fn desktop_in_front(&self) -> bool {
        let front = self.foreground_window().map(|window| window.class_name);
        crate::input::desktop_in_front(front.as_deref(), true)
    }

    fn session_snapshot(&self) -> Option<SessionSnapshot> {
        session::session_snapshot()
    }

    fn screen_saver_running(&self) -> Option<bool> {
        session::screen_saver_running()
    }

    fn other_audio_playing(&self, own_root: u32) -> Result<bool, PlatformError> {
        audio::other_audio_playing(own_root)
    }

    fn user_key(&self) -> Result<String, PlatformError> {
        Ok(crate::current_uid().to_string())
    }

    fn os_ui_language(&self) -> Option<String> {
        shell::os_ui_language()
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        shell::open_url(url)
    }

    fn open_settings_pane(&self, pane: SettingsPane) -> Result<(), PlatformError> {
        shell::open_settings_pane(pane)
    }

    fn has_permissions(&self) -> bool {
        true
    }

    fn permission_state(&self, permission: Permission) -> Option<PermissionState> {
        permission::state(permission)
    }

    fn request_permission(&self, permission: Permission, done: Box<dyn FnOnce(bool) + Send>) {
        permission::request(permission, done);
    }

    fn click_reveals_desktop(&self) -> Option<bool> {
        Some(foreground::click_reveals_desktop())
    }

    fn known_folders(&self) -> KnownFolders {
        shell::home_folder().map_or_else(known_mac::without_home, |home| known_mac::folders(&home))
    }

    fn shell_thumbnail(&self, path: &Path, max: u32) -> Result<Thumbnail, PlatformError> {
        thumbnail::shell_thumbnail(path, max)
    }

    fn set_thread_awake(&self, on: bool) -> Result<(), PlatformError> {
        awake::set_thread_awake(on)
    }

    fn set_playing_activity(&self, on: bool) {
        activity::set_playing_activity(on);
    }

    fn desktop_icons_visible(&self) -> Option<bool> {
        Some(icons_mac::visible(desktop_icons::setting()))
    }

    fn set_desktop_icons_visible(&self, visible: bool) -> Result<bool, PlatformError> {
        let setting = if visible {
            IconsSetting::Shown
        } else {
            IconsSetting::Hidden
        };
        desktop_icons::write(setting, true)?;
        Ok(icons_mac::visible(desktop_icons::setting()))
    }

    fn desktop_icons_setting(&self) -> Option<IconsSetting> {
        Some(desktop_icons::setting())
    }

    fn write_desktop_icons_setting(&self, setting: IconsSetting, restart: bool) -> Result<(), PlatformError> {
        desktop_icons::write(setting, restart)
    }

    fn os_wallpapers(&self) -> Result<Vec<OsWallpaper>, PlatformError> {
        os_wallpaper::wallpapers()
    }

    fn set_os_wallpaper(&self, monitor_path: Option<&str>, file: &Path) -> Result<(), PlatformError> {
        os_wallpaper::set_wallpaper(monitor_path, file)
    }

    fn set_os_wallpaper_over(
        &self,
        monitor_path: &str,
        file: &Path,
        expected: &Path,
        layout: Option<&PictureLayout>,
    ) -> Result<SpacePicture, PlatformError> {
        os_wallpaper::set_wallpaper_over(monitor_path, file, expected, layout)
    }

    fn os_wallpaper_restorable(&self) -> bool {
        os_wallpaper::restorable()
    }

    fn os_picture_restorable(&self, picture: &Path) -> bool {
        os_wallpaper::picture_restorable(picture)
    }

    fn os_wallpaper_is_per_space(&self) -> bool {
        true
    }

    fn set_gpu_preference(&self, _exe: &Path, preference: GpuPreference) -> Result<GpuPreferenceChange, PlatformError> {
        gpu::set_gpu_preference(preference)
    }

    fn gpu_preference_reason(&self) -> &'static str {
        gpu::NO_CHOICE_REASON
    }

    fn gpu_adapters(&self) -> Vec<GpuAdapter> {
        gpu::gpu_adapters()
    }

    fn default_gpu_adapter(&self) -> Option<GpuAdapter> {
        gpu::default_gpu_adapter()
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    #[test]
    #[allow(clippy::print_stdout, reason = "the log of a macOS runner shows what was measured")]
    fn a_detached_child_has_a_session_of_its_own() {
        let mut command = Command::new("/bin/sleep");
        command.arg("30");
        let mut child = super::spawn_detached(&mut command).expect("sleep starts");
        let pid = i32::try_from(child.id()).expect("a process id");

        // SAFETY: `getsid` takes a process id and only reads; the child is not waited for yet, so the id is still its.
        let session = unsafe { libc::getsid(pid) };
        // SAFETY: as above, for this process.
        let own = unsafe { libc::getsid(0) };
        let _ = child.kill();
        let _ = child.wait();

        println!("os_macos: the detached child {pid} is in session {session}, this process in {own}");
        assert_eq!(session, pid, "the child leads a session of its own");
        assert_ne!(session, own);
    }
}

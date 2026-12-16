//! macOS implementation. Nothing is implemented yet.

use crate::{Capabilities, Platform};

pub use crate::unsupported::{
    AppProcess, DesktopSurface, EventLoop, LoopProxy, LoopSignals, LoopTimers, RendererJob, Tray,
};
pub(crate) use crate::unsupported::{
    allow_set_foreground, autostart_state, current_session_id, cursor_position, device_names, disable_autostart,
    enable_autostart, error_sound, init_dpi_awareness, legacy_entry, monotonic_ns, pick_save_path,
    press_lands_on_desktop, primary_button, program_files_dir, provider_registered, read_current_picture,
    receive_medium, refresh_desktop, run_verb, serve_medium, set_lock_picture, show_error_box, spawn_detached,
    userinit_value, windows_ubr,
};

pub(crate) struct Current;

impl Platform for Current {
    fn name(&self) -> &'static str {
        "macos"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            autostart: true,
            recycle_bin: true,
            system_window_buttons: true,
            ..Capabilities::default()
        }
    }
}

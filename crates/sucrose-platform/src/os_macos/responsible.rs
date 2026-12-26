//! The process macOS holds responsible for a process: the application its sound and its permission questions belong
//! to. A renderer's page is played by a process WebKit has launchd start, and this is what still names Sucrose for it.
//!
//! Apple does not document the function (06-CONTEXT D-64 (2)), so it is looked up at run time; without it nobody is
//! named, and [`crate::audio::is_own`] has a rule for that case.

use std::{ffi::c_void, mem, sync::OnceLock};

/// `responsibility_get_pid_responsible_for_pid`: a process id in, the responsible process's id out, or a value that
/// is not above 0 where it names none.
type Responsible = unsafe extern "C" fn(libc::pid_t) -> libc::pid_t;

/// The function, looked up once in libSystem; `None` on a macOS that no longer has it.
fn function() -> Option<Responsible> {
    static FUNCTION: OnceLock<Option<Responsible>> = OnceLock::new();
    *FUNCTION.get_or_init(|| {
        // SAFETY: a NUL-terminated name, searched in what the process has loaded (libSystem always is).
        let symbol = unsafe {
            libc::dlsym(
                libc::RTLD_DEFAULT,
                c"responsibility_get_pid_responsible_for_pid".as_ptr(),
            )
        };
        if symbol.is_null() {
            return None;
        }
        // SAFETY: the symbol of this name is a function that takes a `pid_t` and returns a `pid_t`.
        Some(unsafe { mem::transmute::<*mut c_void, Responsible>(symbol) })
    })
}

/// The process macOS holds responsible for `pid`; `None` where it gives no answer.
pub(super) fn responsible_pid(pid: u32) -> Option<u32> {
    let pid = libc::pid_t::try_from(pid).ok().filter(|&pid| pid > 0)?;
    let function = function()?;
    // SAFETY: the function takes a process id by value and returns one; it touches no memory of the caller.
    let holder = unsafe { function(pid) };
    u32::try_from(holder).ok().filter(|&holder| holder > 0)
}

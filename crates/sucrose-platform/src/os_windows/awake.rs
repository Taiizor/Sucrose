//! Keeping the system awake: the execution state request of one thread (DESK-11) and the state the whole system holds.
//!
//! `SetThreadExecutionState` is per thread: the request ends with the thread that made it, and a request made on one
//! thread cannot be withdrawn from another. No elevation is involved here; the legacy elevated
//! `powercfg /requestsoverride` is the separate [`crate::power_override`] (D-065).

use std::{ffi::c_void, mem::size_of};

use windows::Win32::System::Power::{
    CallNtPowerInformation, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE,
    SetThreadExecutionState, SystemExecutionState,
};

use crate::PlatformError;

/// The request that keeps both the system and the display awake until it is withdrawn.
const HOLD: EXECUTION_STATE = EXECUTION_STATE(ES_CONTINUOUS.0 | ES_SYSTEM_REQUIRED.0 | ES_DISPLAY_REQUIRED.0);

/// Asks the OS, for the calling thread, to keep the system and the display awake (`on`) or withdraws the request.
pub(super) fn set_thread_awake(on: bool) -> Result<(), PlatformError> {
    let flags = if on { HOLD } else { ES_CONTINUOUS };
    // SAFETY: SetThreadExecutionState only takes flag bits and changes the request of the calling thread.
    let previous = unsafe { SetThreadExecutionState(flags) };
    if previous.0 == 0 {
        return Err(PlatformError::Failed {
            context: "keep awake",
            message: "the OS refused the execution state request".to_owned(),
        });
    }
    Ok(())
}

/// The execution state the whole system holds, read through `CallNtPowerInformation(SystemExecutionState)`: the bits
/// every program's request adds up to. `None` when the call fails.
pub(super) fn system_execution_state() -> Option<u32> {
    let mut state: u32 = 0;
    // SAFETY: the output buffer is one u32 that lives for the whole call and its length is passed; the call takes no
    // input buffer.
    let status = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some((&raw mut state).cast::<c_void>()),
            size_of::<u32>() as u32,
        )
    };
    status.is_ok().then_some(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hold_request_names_the_system_and_the_display() {
        assert_eq!(HOLD.0 & ES_SYSTEM_REQUIRED.0, ES_SYSTEM_REQUIRED.0);
        assert_eq!(HOLD.0 & ES_DISPLAY_REQUIRED.0, ES_DISPLAY_REQUIRED.0);
        assert_eq!(HOLD.0 & ES_CONTINUOUS.0, ES_CONTINUOUS.0);
    }

    #[test]
    fn the_system_execution_state_can_be_read_without_elevation() {
        assert!(system_execution_state().is_some());
    }
}

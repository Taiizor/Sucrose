//! Keeping the Mac awake: one IOKit power assertion per thread (DESK-11).
//!
//! The assertion is of the type that keeps the display on, which keeps the system from idle sleep too: what
//! `ES_DISPLAY_REQUIRED` and `ES_SYSTEM_REQUIRED` ask for together on Windows. IOKit counts an assertion against the
//! process; it is kept here per thread, so that it ends with the thread that took it, as the Windows request does.
//! macOS releases whatever a process still holds when the process ends. `pmset -g assertions` lists it. No elevation is
//! involved.

use std::cell::RefCell;

use objc2_core_foundation::CFString;
use objc2_io_kit::{
    IOPMAssertionCreateWithName, IOPMAssertionID, IOPMAssertionRelease, kIOPMAssertionLevelOn, kIOPMNullAssertionID,
    kIOReturnSuccess,
};

use crate::PlatformError;

/// The assertion type that keeps the display, and with it the system, from idle sleep: the text of the C macro
/// `kIOPMAssertPreventUserIdleDisplaySleep`, which the bindings do not carry.
const KIND: &str = "PreventUserIdleDisplaySleep";

/// What `pmset -g assertions` and Activity Monitor show as the reason.
const NAME: &str = "Sucrose: a wallpaper is playing";

thread_local! {
    /// The calling thread's assertion; dropped, and so released, when the thread ends.
    static HELD: RefCell<Option<Assertion>> = const { RefCell::new(None) };
}

/// One power assertion, released when it is dropped.
struct Assertion(IOPMAssertionID);

impl Assertion {
    /// Asks macOS for the assertion.
    fn take() -> Result<Self, PlatformError> {
        let kind = CFString::from_static_str(KIND);
        let name = CFString::from_static_str(NAME);
        let mut id: IOPMAssertionID = kIOPMNullAssertionID;
        // SAFETY: both strings live for the whole call, and `id` is a valid pointer to the one id the call writes.
        let status =
            unsafe { IOPMAssertionCreateWithName(Some(&kind), kIOPMAssertionLevelOn, Some(&name), &raw mut id) };
        if status != kIOReturnSuccess {
            return Err(PlatformError::Failed {
                context: "keep awake",
                message: format!("macOS refused the power assertion (IOReturn {status:#010x})"),
            });
        }
        Ok(Self(id))
    }
}

impl Drop for Assertion {
    fn drop(&mut self) {
        let status = IOPMAssertionRelease(self.0);
        if status != kIOReturnSuccess {
            tracing::warn!(status, "the power assertion was not released");
        }
    }
}

/// Takes the assertion for the calling thread (`on`) or releases it. A thread that holds it keeps the one it has.
pub(super) fn set_thread_awake(on: bool) -> Result<(), PlatformError> {
    HELD.with_borrow_mut(|held| {
        if !on {
            *held = None;
        } else if held.is_none() {
            *held = Some(Assertion::take()?);
        }
        Ok(())
    })
}

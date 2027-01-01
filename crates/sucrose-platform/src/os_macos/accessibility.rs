//! Accessibility on macOS (D-13): whether macOS lets Sucrose ask another application what it shows, the question about
//! that, and the one thing Sucrose reads through it, the role and subrole of the Finder's focused window. The five
//! functions are those of Apple's documented C interface (HIServices), declared here by hand (06-CONTEXT D-65 (10)), as
//! `display.rs` does for one. Nothing here presses, sets or posts anything, and no title or text of any application is
//! read: the one thing set is how long a call of this process may wait.

use std::{
    ptr::{self, NonNull},
    time::Instant,
};

use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};

use crate::foreground_mac::{FinderAnswer, time_left};

/// The errors of Accessibility this file tells apart (AXError.h): success, a call that failed, a call that was not
/// answered and an attribute without a value.
const SUCCESS: i32 = 0;
const FAILURE: i32 = -25_200;
const CANNOT_COMPLETE: i32 = -25_204;
const NO_VALUE: i32 = -25_212;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    /// `Boolean AXIsProcessTrusted(void)`: whether this process may use Accessibility. It asks nobody.
    fn AXIsProcessTrusted() -> u8;

    /// `Boolean AXIsProcessTrustedWithOptions(CFDictionaryRef options)`: the same answer; with the option
    /// [`kAXTrustedCheckOptionPrompt`] true, macOS also shows its question where this process is not trusted.
    fn AXIsProcessTrustedWithOptions(options: Option<&CFDictionary>) -> u8;

    /// The key of the option that asks for the question. A constant of the framework.
    static kAXTrustedCheckOptionPrompt: Option<&'static CFString>;

    /// `AXUIElementRef AXUIElementCreateApplication(pid_t pid)`: the element that stands for an application. The caller
    /// owns the result (Create rule). It sends nothing to the application.
    fn AXUIElementCreateApplication(pid: libc::pid_t) -> Option<NonNull<CFType>>;

    /// `AXError AXUIElementCopyAttributeValue(AXUIElementRef element, CFStringRef attribute, CFTypeRef *value)`: asks
    /// the element's application for one attribute. The caller owns the value it writes (Copy rule).
    fn AXUIElementCopyAttributeValue(element: &CFType, attribute: &CFString, value: *mut *const CFType) -> i32;

    /// `AXError AXUIElementSetMessagingTimeout(AXUIElementRef element, float timeoutInSeconds)`: how long a call of
    /// this process about this element waits for its answer; 0 is the system's own limit.
    fn AXUIElementSetMessagingTimeout(element: &CFType, timeout: f32) -> i32;
}

/// Whether macOS lets Sucrose use Accessibility now. A read only; any thread.
pub(super) fn trusted() -> bool {
    // SAFETY: a function without arguments that only reads what macOS allows this process. `Boolean` of CoreFoundation
    // is an unsigned byte, read as one.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Shows macOS's question about Accessibility where Sucrose may not use it; macOS answers at once with what holds and
/// the person decides later in System Settings. Called only after the person pressed the button for it (D-13).
pub(super) fn ask() {
    // SAFETY: a constant of the framework, set before any code of the process runs and never written again.
    let Some(prompt) = (unsafe { kAXTrustedCheckOptionPrompt }) else {
        tracing::warn!("macOS has no option to ask for Accessibility");
        return;
    };
    let options = CFDictionary::from_slices(&[prompt], &[CFBoolean::new(true)]);
    // SAFETY: a live dictionary of one CFString key and one CFBoolean value, which the call only reads.
    let _ = unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
}

/// The role and subrole of the focused window of the Finder, whose process is `pid`. All calls together wait a quarter
/// second at the most, however the Finder hangs ([`time_left`]). Any thread.
pub(super) fn focused_window(pid: libc::pid_t) -> FinderAnswer {
    let started = Instant::now();
    // SAFETY: any process id is allowed; the result is null or an element that the caller owns (Create rule).
    let Some(finder) = (unsafe { AXUIElementCreateApplication(pid) }) else {
        return FinderAnswer::Error(FAILURE);
    };
    // SAFETY: a non-null result of a Create function, owned and released when this is dropped.
    let finder = unsafe { CFRetained::from_raw(finder) };
    let window = match attribute(&finder, "AXFocusedWindow", started) {
        Ok(window) => window,
        Err(answer) => return answer,
    };
    let role = match attribute(&window, "AXRole", started) {
        Ok(role) => role,
        Err(answer) => return answer,
    };
    let Some(role) = text(&role) else {
        return FinderAnswer::Error(FAILURE);
    };
    // The desktop has no subrole.
    let subrole = match attribute(&window, "AXSubrole", started) {
        Ok(subrole) => text(&subrole),
        Err(FinderAnswer::TooLate) => return FinderAnswer::TooLate,
        Err(_) => None,
    };
    FinderAnswer::Focused { role, subrole }
}

/// One attribute of `element`, asked with what is left of the look that started at `started`.
fn attribute(element: &CFType, name: &'static str, started: Instant) -> Result<CFRetained<CFType>, FinderAnswer> {
    let Some(limit) = time_left(started.elapsed()) else {
        return Err(FinderAnswer::TooLate);
    };
    // SAFETY: a live element; the limit is above 0. The element an answer brought needs its own.
    let set = unsafe { AXUIElementSetMessagingTimeout(element, limit.as_secs_f32()) };
    if set != SUCCESS {
        // Without its limit the call could wait for seconds, so it is not made.
        return Err(FinderAnswer::Error(set));
    }
    let name = CFString::from_static_str(name);
    let mut value: *const CFType = ptr::null();
    // SAFETY: a live element and a live CFString; `value` is writable and null, and the call writes nothing or an object
    // that the caller owns (Copy rule).
    let error = unsafe { AXUIElementCopyAttributeValue(element, &name, &raw mut value) };
    match error {
        SUCCESS => {
            let Some(value) = NonNull::new(value.cast_mut()) else {
                return Err(FinderAnswer::Error(NO_VALUE));
            };
            // SAFETY: a non-null result of a Copy function, owned and released when this is dropped.
            Ok(unsafe { CFRetained::from_raw(value) })
        }
        CANNOT_COMPLETE => Err(FinderAnswer::TooLate),
        error => Err(FinderAnswer::Error(error)),
    }
}

/// `value` as a text, `None` for any other object.
fn text(value: &CFType) -> Option<String> {
    value.downcast_ref::<CFString>().map(CFString::to_string)
}

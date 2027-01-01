//! Accessibility on macOS (D-13): whether macOS lets Sucrose ask another application what it shows, and the question
//! about that. The functions are those of Apple's documented C interface (HIServices), declared here by hand
//! (06-CONTEXT D-65 (10)), as `display.rs` does for one. Nothing here presses, sets or posts anything, and no title or
//! text of any application is read.

use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    /// `Boolean AXIsProcessTrusted(void)`: whether this process may use Accessibility. It asks nobody.
    fn AXIsProcessTrusted() -> u8;

    /// `Boolean AXIsProcessTrustedWithOptions(CFDictionaryRef options)`: the same answer; with the option
    /// [`kAXTrustedCheckOptionPrompt`] true, macOS also shows its question where this process is not trusted.
    fn AXIsProcessTrustedWithOptions(options: Option<&CFDictionary>) -> u8;

    /// The key of the option that asks for the question. A constant of the framework.
    static kAXTrustedCheckOptionPrompt: Option<&'static CFString>;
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

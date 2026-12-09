//! The native error message box and the system error sound (SVC-05, D-31): what the crash dialog falls back to when its own window
//! cannot be drawn, and the sound it plays when it opens. The box has no owner window, so it is system modal (`MB_SYSTEMMODAL`),
//! as the legacy Watchdog's fallback was. No test shows it (it would put a real window on the desktop): the text conversion is a plain
//! function that the tests drive.

use windows::{
    Win32::{
        System::Diagnostics::Debug::MessageBeep,
        UI::WindowsAndMessaging::{MB_ICONERROR, MB_ICONHAND, MB_OK, MB_SYSTEMMODAL, MessageBoxW},
    },
    core::PCWSTR,
};

/// `text` as NUL-terminated UTF-16. A NUL inside the text would end the string early, so it becomes a space.
fn wide(text: &str) -> Vec<u16> {
    text.chars()
        .map(|character| if character == '\0' { ' ' } else { character })
        .collect::<String>()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

/// Shows a system modal message box with an error icon and one OK button, and returns when the person closes it. `false` when the OS
/// could not show it.
pub(crate) fn show_error_box(title: &str, text: &str) -> bool {
    let title = wide(title);
    let text = wide(text);
    // SAFETY: both buffers are NUL-terminated UTF-16 that live until the call returns; the box has no owner window (None), so
    // nothing of this process is borrowed by it.
    let answer = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR | MB_SYSTEMMODAL,
        )
    };
    answer.0 != 0
}

/// Plays the system error sound (the "hand" sound the legacy dialog played with `SystemSounds.Hand`). A failure is ignored: the sound
/// is a courtesy.
pub(crate) fn error_sound() {
    // SAFETY: MessageBeep takes only a style value and no pointer.
    let _ = unsafe { MessageBeep(MB_ICONHAND) };
}

#[cfg(test)]
mod tests {
    use super::wide;

    #[test]
    fn the_text_is_nul_terminated_and_has_no_nul_inside() {
        assert_eq!(wide("ab"), vec![97, 98, 0]);
        assert_eq!(wide("a\0b"), vec![97, 32, 98, 0]);
        assert_eq!(wide(""), vec![0]);
        // A character outside the basic plane takes two code units.
        assert_eq!(wide("\u{1F600}").len(), 3);
    }
}

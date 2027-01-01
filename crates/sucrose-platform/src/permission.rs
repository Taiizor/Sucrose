//! The permissions Sucrose may need from the person, and what the OS says of each (06-61). Only an OS that asks a person
//! says anything but [`PermissionState::Granted`]; see [`crate::Platform::has_permissions`].

#[cfg(any(target_os = "macos", test))]
use std::time::Duration;

/// Something the OS lets Sucrose do only when the person allows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Listening to what the computer plays, for the spectrum of an audio-reactive theme (macOS: System Audio
    /// Recording, D-10).
    SystemAudio,
    /// Reading the keys typed in other programs, for a web wallpaper played with the keyboard (macOS: Input
    /// Monitoring, D-11).
    InputMonitoring,
    /// Asking another application which of its elements has the focus, for the exact answer to whether the desktop has
    /// it (macOS: Accessibility, D-13).
    Accessibility,
    /// Hearing the microphone, for a web wallpaper that asks for it (macOS: Microphone, D-61).
    Microphone,
    /// Seeing through the camera, for a web wallpaper that asks for it (macOS: Camera, D-61).
    Camera,
}

/// What the OS says about a [`Permission`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionState {
    /// Sucrose may.
    Granted,
    /// The person or a rule of the computer refused it.
    Denied,
    /// Nobody has been asked yet.
    NotAsked,
}

/// Whether macOS may be asked for a device whose state is `state`: nobody was asked yet, and the program has the usage
/// text (`has_text`). macOS ends a program that asks without one.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn may_ask(state: PermissionState, has_text: bool) -> bool {
    state == PermissionState::NotAsked && has_text
}

/// How long one step of [`wait_for_answer`] lasts.
#[cfg(any(target_os = "macos", test))]
const ANSWER_STEP: Duration = Duration::from_secs(1);

/// Reads `read` once a step of one second until it answers, for at most `limit` of steps; `None` when it never did.
/// `sleep` waits for one step, so a test needs no clock.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn wait_for_answer<T>(
    mut read: impl FnMut() -> Option<T>,
    mut sleep: impl FnMut(Duration),
    limit: Duration,
) -> Option<T> {
    let mut waited = Duration::ZERO;
    loop {
        if let Some(answer) = read() {
            return Some(answer);
        }
        if waited >= limit {
            return None;
        }
        sleep(ANSWER_STEP);
        waited += ANSWER_STEP;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_program_without_the_usage_text_is_refused_and_not_asked() {
        assert!(may_ask(PermissionState::NotAsked, true), "nobody was asked yet");
        assert!(
            !may_ask(PermissionState::NotAsked, false),
            "asking would end the program"
        );
        // An answer that is there is not asked for again, with a text or without.
        for state in [PermissionState::Granted, PermissionState::Denied] {
            for has_text in [false, true] {
                assert!(!may_ask(state, has_text), "{state:?} {has_text}");
            }
        }
    }

    #[test]
    fn an_answer_is_waited_for_step_by_step_and_not_for_ever() {
        let waited = Cell::new(Duration::ZERO);
        let reads = Cell::new(0_u32);
        let wait = |answers_at: u32, limit: u64| {
            waited.set(Duration::ZERO);
            reads.set(0);
            wait_for_answer(
                || {
                    reads.set(reads.get() + 1);
                    (reads.get() >= answers_at).then_some(reads.get())
                },
                |step| waited.set(waited.get() + step),
                Duration::from_secs(limit),
            )
        };

        // An answer that is there is taken at once, without a wait.
        assert_eq!(wait(1, 120), Some(1));
        assert_eq!(waited.get(), Duration::ZERO);
        // The first answer ends the wait, one step a second.
        assert_eq!(wait(4, 120), Some(4));
        assert_eq!(waited.get(), Duration::from_secs(3));
        // The last read comes at the limit itself.
        assert_eq!(wait(121, 120), Some(121));
        assert_eq!(waited.get(), Duration::from_secs(120));
        // After the limit nothing is read any more.
        assert_eq!(wait(u32::MAX, 120), None);
        assert_eq!((reads.get(), waited.get()), (121, Duration::from_secs(120)));
        assert_eq!(wait(2, 0), None);
        assert_eq!((reads.get(), waited.get()), (1, Duration::ZERO));
    }
}

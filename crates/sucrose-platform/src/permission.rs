//! The permissions Sucrose may need from the person, and what the OS says of each (06-61). Only an OS that asks a person
//! says anything but [`PermissionState::Granted`]; see [`crate::Platform::has_permissions`].

/// Something the OS lets Sucrose do only when the person allows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Listening to what the computer plays, for the spectrum of an audio-reactive theme (macOS: System Audio
    /// Recording, D-10).
    SystemAudio,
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

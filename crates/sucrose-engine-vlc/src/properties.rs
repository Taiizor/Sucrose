//! The libVLC property set (PROP-05) and how its values reach the player (PROP-02).
//!
//! A Gif or Video theme on libVLC has the legacy `VlcProperties` set (`onlyVlc`, `saturation`, `hue`, `brightness`, `contrast`,
//! `gamma`, `speed`, `mute`) with the D-06 `volume` after `mute`, or the theme's own `SucroseProperties.json` when it has
//! one. The legacy app acts on these keys only (`SE.VlcPlayer/Helper/Properties.cs`): the five picture controls go to
//! libVLC's adjust filter on a -100..100 scale mapped around a pivot, `speed` to the rate, `mute` to the mute. Any
//! other key does nothing, so no key of a theme reaches a libVLC option string (T-04-161). Values are clamped to the legacy
//! ranges and are never logged.
//!
//! `volume` and `mute` are not the player's: libVLC's volume is the Windows audio session's level (plan 04-74), so
//! the renderer's audio controller carries them on the sessions and mutes with libVLC's audio track, never a session
//! (D-045). [`VlcApplier`] reports them as [`Applied::carried`].
//!
//! Nothing here loads libVLC: the player is a [`VlcSink`], so every rule is tested with a stub.

use std::{ffi::c_uint, path::Path, sync::OnceLock};

use sucrose_core::properties::{
    Control, ControlKind, PROPERTIES_FILE, PropertiesError, SucroseProperties, parse_properties, read_properties,
};

use crate::sys;

/// The legacy range of the five picture controls and of `speed`: the editor's slider is -100..100 (legacy `MapWithPivot`
/// clamps to it before it maps).
const SOURCE_MIN: f32 = -100.0;
const SOURCE_MAX: f32 = 100.0;

/// The lowest and highest playback speed the legacy comment allows ("Speed is already in correct range (0.25 - 5.0)").
pub const SPEED_MIN: f64 = 0.25;
pub const SPEED_MAX: f64 = 5.0;

/// One option of libVLC's adjust filter that a picture control sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Adjust {
    /// `contrast`: 0.0 to 2.0, neutral 1.0.
    Contrast,
    /// `brightness`: 0.0 to 2.0, neutral 1.0.
    Brightness,
    /// `hue`: -180 to 180, neutral 0.
    Hue,
    /// `saturation`: 0.0 to 3.0, neutral 1.0.
    Saturation,
    /// `gamma`: 0.01 to 10.0, neutral 1.0 (the legacy source notes that this filter "is not working?"; it is kept).
    Gamma,
}

impl Adjust {
    /// libVLC's `libvlc_video_adjust_option_t` for this option.
    #[must_use]
    pub const fn option(self) -> c_uint {
        match self {
            Self::Contrast => sys::libvlc_video_adjust_option_t_libvlc_adjust_Contrast as c_uint,
            Self::Brightness => sys::libvlc_video_adjust_option_t_libvlc_adjust_Brightness as c_uint,
            Self::Hue => sys::libvlc_video_adjust_option_t_libvlc_adjust_Hue as c_uint,
            Self::Saturation => sys::libvlc_video_adjust_option_t_libvlc_adjust_Saturation as c_uint,
            Self::Gamma => sys::libvlc_video_adjust_option_t_libvlc_adjust_Gamma as c_uint,
        }
    }

    /// The value libVLC shows with no change.
    #[must_use]
    pub const fn neutral(self) -> f32 {
        match self {
            Self::Hue => 0.0,
            _ => 1.0,
        }
    }
}

/// The legacy built-in libVLC set with the D-06 `volume` slider right after `mute`.
///
/// # Panics
/// Never for the file in this build: a test parses it, so an invalid set cannot ship.
#[must_use]
pub fn builtin_set() -> &'static SucroseProperties {
    static SET: OnceLock<SucroseProperties> = OnceLock::new();
    SET.get_or_init(|| {
        parse_properties(include_str!("properties-vlc.json"))
            .expect("the embedded built-in property set is valid JSON (a test parses it)")
    })
}

/// The legacy `MapWithPivot`, in the same single precision: `value` clamped to the source range, then mapped linearly on each
/// side of the source pivot (0) to the target range around the target pivot.
fn map_with_pivot(value: f32, target_min: f32, target_max: f32, target_pivot: f32) -> f32 {
    let value = value.clamp(SOURCE_MIN, SOURCE_MAX);
    if value >= 0.0 {
        target_pivot + (value / SOURCE_MAX * (target_max - target_pivot))
    } else {
        target_pivot + (value / SOURCE_MIN * (target_min - target_pivot))
    }
}

/// The adjust option and value a picture control of key `key` sets for the control value `value` (-100..100, 0 neutral), by
/// the legacy mapping of `SE.VlcPlayer/Helper/Properties.cs`: saturation 0..3 around 1, hue -180..180 around 0, brightness
/// 0..2 around 1, contrast 0..2 around 1, gamma 0.01..10 around 1. `None` for any other key (compared as the exact ASCII
/// name, as the legacy `switch` does) and for a value that is not a number.
#[must_use]
pub fn adjust_value(key: &str, value: f64) -> Option<(Adjust, f32)> {
    if !value.is_finite() {
        return None;
    }
    let value = value as f32;
    Some(match key {
        "saturation" => (Adjust::Saturation, map_with_pivot(value, 0.0, 3.0, 1.0)),
        "hue" => (Adjust::Hue, map_with_pivot(value, -180.0, 180.0, 0.0)),
        "brightness" => (Adjust::Brightness, map_with_pivot(value, 0.0, 2.0, 1.0)),
        "contrast" => (Adjust::Contrast, map_with_pivot(value, 0.0, 2.0, 1.0)),
        "gamma" => (Adjust::Gamma, map_with_pivot(value, 0.01, 10.0, 1.0)),
        _ => return None,
    })
}

/// The playback rate a `speed` value asks for, held inside [`SPEED_MIN`, `SPEED_MAX`]; `None` for a value that is not a number.
#[must_use]
pub fn speed_value(value: f64) -> Option<f64> {
    value.is_finite().then(|| value.clamp(SPEED_MIN, SPEED_MAX))
}

/// What one control leads to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    /// A picture control: this adjust option gets this value.
    Adjust(Adjust, f32),
    /// `speed`: the playback rate.
    Speed(f64),
    /// `volume` or `mute`: the audio controller carries them on the audio sessions, the player does nothing.
    Carried,
    /// A label, button or file dropdown: the legacy app skips them without a word.
    Ignored,
    /// A key the legacy app has no case for, or a value that is no number or bool: nothing is set.
    NotApplied,
}

/// What a control of key `key` leads to, by the legacy rules: only the fixed keys act, and a control of the wrong kind for its
/// key (a text box named `brightness`) sets nothing.
#[must_use]
pub fn command(key: &str, control: &Control) -> Command {
    if matches!(
        control.kind,
        ControlKind::Label { .. } | ControlKind::Button { .. } | ControlKind::Filedropdown { .. }
    ) {
        return Command::Ignored;
    }
    let number = match &control.kind {
        ControlKind::Slider { value, .. } | ControlKind::Numberbox { value, .. } => Some(*value),
        _ => None,
    };
    match key {
        "saturation" | "hue" | "brightness" | "contrast" | "gamma" => number
            .and_then(|value| adjust_value(key, value))
            .map_or(Command::NotApplied, |(adjust, value)| Command::Adjust(adjust, value)),
        "speed" => number.and_then(speed_value).map_or(Command::NotApplied, Command::Speed),
        "volume" if number.is_some() => Command::Carried,
        "mute" if matches!(control.kind, ControlKind::Checkbox { .. }) => Command::Carried,
        _ => Command::NotApplied,
    }
}

/// The set's volume (0 to 100, 100 without one) and mute (off without one), which the audio controller starts from.
#[must_use]
pub fn level_values(set: &SucroseProperties) -> (f64, bool) {
    let (mut volume, mut muted) = (100.0, false);
    for (key, control) in &set.list {
        match (key.as_str(), &control.kind) {
            ("volume", ControlKind::Slider { value, .. } | ControlKind::Numberbox { value, .. })
                if value.is_finite() =>
            {
                volume = value.clamp(0.0, 100.0);
            }
            ("mute", ControlKind::Checkbox { value }) => muted = *value,
            _ => {}
        }
    }
    (volume, muted)
}

/// A control from its legacy JSON object text, read with the rules of a property file.
///
/// # Errors
/// A short reason when the text is no JSON object or no control; it never quotes the text.
pub fn control_from_json(key: &str, json: &str) -> Result<Control, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|_| "the text is not JSON".to_owned())?;
    if !value.is_object() {
        return Err("a control is a JSON object".to_owned());
    }
    let document = serde_json::json!({ "PropertyList": { key: value } });
    let mut properties = parse_properties(&document.to_string()).map_err(|_| "the text is not a control".to_owned())?;
    properties
        .list
        .pop()
        .map(|(_, control)| control)
        .ok_or_else(|| "the text is not a control".to_owned())
}

/// The set a wallpaper starts from: its working copy when it has a readable one, else the theme's own
/// `SucroseProperties.json`, else the built-in set. A file that cannot be read is logged once and the next source plays, so a
/// broken file never stops a wallpaper. A theme file with no control gives an empty set.
#[must_use]
pub fn start_set(working_copy: Option<&Path>, theme_dir: &Path) -> SucroseProperties {
    start_set_reporting(working_copy, theme_dir).0
}

/// [`start_set`] and whether the set came from the working copy (not from the theme's file or the built-in set).
#[must_use]
pub fn start_set_reporting(working_copy: Option<&Path>, theme_dir: &Path) -> (SucroseProperties, bool) {
    if let Some(copy) = working_copy {
        match read_properties(copy) {
            Ok(properties) => {
                tracing::info!("properties from working copy");
                return (properties, true);
            }
            Err(error) => {
                tracing::warn!(%error, "the working copy of the libVLC properties cannot be read, its source is used");
            }
        }
    }
    let set = match read_properties(&theme_dir.join(PROPERTIES_FILE)) {
        Ok(properties) => properties,
        Err(PropertiesError::Missing(_)) => builtin_set().clone(),
        Err(error) => {
            tracing::warn!(%error, "the theme's own property file cannot be read, the built-in libVLC set is used");
            builtin_set().clone()
        }
    };
    (set, false)
}

/// What an apply did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Applied {
    /// How many writes libVLC took.
    pub written: usize,
    /// The writes the player refused: the key and the reason (never the value).
    pub failed: Vec<(String, String)>,
    /// The keys no case of the legacy app acts on: nothing was set.
    pub not_applied: Vec<String>,
    /// The keys the audio controller carries (`volume`, `mute`).
    pub carried: Vec<String>,
    /// How many writes of [`VlcApplier::replace_set`] put a picture control or the speed back to neutral before the new set.
    pub restored: usize,
}

impl Applied {
    fn merge(&mut self, other: Self) {
        self.written += other.written;
        self.restored += other.restored;
        self.failed.extend(other.failed);
        self.not_applied.extend(other.not_applied);
        self.carried.extend(other.carried);
    }
}

/// Where the picture and speed writes go: the player.
pub trait VlcSink {
    /// Sets one option of the adjust filter (the player enables the filter on the first one).
    ///
    /// # Errors
    /// The player's reason for refusing (it never contains more than the option).
    fn set_adjust(&self, adjust: Adjust, value: f32) -> Result<(), String>;
    /// Sets the playback speed of the set; the player keeps it across a rebuilt media and a Heavy resume.
    ///
    /// # Errors
    /// The player's reason for refusing.
    fn set_set_speed(&self, speed: f64) -> Result<(), String>;
}

/// The picture controls [`VlcApplier::replace_set`] puts back to neutral, with the key each one is named by in a report.
const NEUTRAL_ORDER: [(&str, Adjust); 5] = [
    ("contrast", Adjust::Contrast),
    ("brightness", Adjust::Brightness),
    ("hue", Adjust::Hue),
    ("saturation", Adjust::Saturation),
    ("gamma", Adjust::Gamma),
];

/// Applies controls to a [`VlcSink`] by the legacy rules.
#[derive(Debug, Default, Clone, Copy)]
pub struct VlcApplier;

impl VlcApplier {
    /// Applies one control: a key with no legacy case is logged by name and sets nothing, a write the player refuses is
    /// logged and reported and changes nothing else. The value is never logged.
    pub fn apply(&self, sink: &dyn VlcSink, key: &str, control: &Control) -> Applied {
        let mut applied = Applied::default();
        let result = match command(key, control) {
            Command::Adjust(adjust, value) => sink.set_adjust(adjust, value),
            Command::Speed(speed) => sink.set_set_speed(speed),
            Command::Carried => {
                applied.carried.push(key.to_owned());
                return applied;
            }
            Command::Ignored => return applied,
            Command::NotApplied => {
                tracing::info!(property = %key, "property not applied");
                applied.not_applied.push(key.to_owned());
                return applied;
            }
        };
        match result {
            Ok(()) => applied.written += 1,
            Err(message) => {
                tracing::warn!(property = %key, %message, "libVLC refused a property");
                applied.failed.push((key.to_owned(), message));
            }
        }
        applied
    }

    /// Applies every control of `set` in its order.
    pub fn apply_set(&self, sink: &dyn VlcSink, set: &SucroseProperties) -> Applied {
        let mut applied = Applied::default();
        for (key, control) in &set.list {
            applied.merge(self.apply(sink, key, control));
        }
        applied
    }

    /// Replaces the running set with `set` on a Use in place (D-050): every picture control goes back to neutral and the
    /// set speed to 1.0 first, so a value only the previous set wrote does not stay, then `set` is applied in its order. A
    /// refused write is named in [`Applied::failed`] by its key and never by value; the neutral writes count in
    /// [`Applied::restored`], not in [`Applied::written`].
    pub fn replace_set(&self, sink: &dyn VlcSink, set: &SucroseProperties) -> Applied {
        let mut applied = Applied::default();
        for (name, adjust) in NEUTRAL_ORDER {
            match sink.set_adjust(adjust, adjust.neutral()) {
                Ok(()) => applied.restored += 1,
                Err(message) => {
                    tracing::warn!(property = %name, %message, "libVLC refused a property");
                    applied.failed.push((name.to_owned(), message));
                }
            }
        }
        match sink.set_set_speed(1.0) {
            Ok(()) => applied.restored += 1,
            Err(message) => {
                tracing::warn!(property = "speed", %message, "libVLC refused a property");
                applied.failed.push(("speed".to_owned(), message));
            }
        }
        applied.merge(self.apply_set(sink, set));
        applied
    }
}

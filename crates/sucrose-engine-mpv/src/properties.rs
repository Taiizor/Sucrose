//! The mpv property set (PROP-05, PROP-02): the legacy keys with the D-06 volume and the legacy apply rules.

use std::{path::Path, sync::OnceLock};

use sucrose_core::properties::{Control, SucroseProperties, parse_properties};

/// The mpv properties a theme can never set.
pub const REFUSED_PROPERTIES: &[&str] = &[];

/// A property name that was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The name as written.
    pub name: String,
}

/// What an apply did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Applied {
    /// Writes that succeeded.
    pub written: usize,
    /// Writes mpv refused: the name and mpv's message.
    pub failed: Vec<(String, String)>,
    /// Names that were refused.
    pub refused: Vec<String>,
}

/// Where property writes go.
pub trait PropertySink {
    /// Sets one property.
    ///
    /// # Errors
    /// mpv's message.
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
}

/// Holds the levels.
#[derive(Debug)]
pub struct PropertyApplier;

impl PropertyApplier {
    /// New applier.
    #[must_use]
    pub fn new(_global: u8) -> Self {
        Self
    }

    /// Sets the global level.
    ///
    /// # Errors
    /// mpv's message.
    pub fn set_global(&self, _sink: &dyn PropertySink, _volume: u8) -> Result<(), String> {
        Ok(())
    }

    /// Applies one control.
    #[must_use]
    pub fn apply(&self, _sink: &dyn PropertySink, _key: &str, _control: &Control) -> Applied {
        Applied::default()
    }

    /// Applies a set.
    #[must_use]
    pub fn apply_set(&self, _sink: &dyn PropertySink, _set: &SucroseProperties) -> Applied {
        Applied::default()
    }
}

/// The built-in set.
///
/// # Panics
/// Never.
#[must_use]
pub fn builtin_set() -> &'static SucroseProperties {
    static EMPTY: OnceLock<SucroseProperties> = OnceLock::new();
    EMPTY.get_or_init(|| parse_properties("{}").expect("valid"))
}

/// Whether a name is refused.
#[must_use]
pub fn is_refused(_name: &str) -> bool {
    false
}

/// The mpv writes of a control.
///
/// # Errors
/// [`Refused`].
pub fn mpv_commands(_key: &str, _control: &Control) -> Result<Vec<(String, String)>, Refused> {
    Ok(Vec::new())
}

/// The played level.
#[must_use]
pub fn effective_level(_global: u8, _set_volume: u8, _muted: bool) -> u8 {
    0
}

/// A control from its JSON text.
///
/// # Errors
/// Why it is not a control.
pub fn control_from_json(key: &str, json: &str) -> Result<Control, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    if !value.is_object() {
        return Err("a control is a JSON object".to_owned());
    }
    let document = serde_json::json!({ "PropertyList": { key: value } });
    let mut properties = parse_properties(&document.to_string())?;
    properties
        .list
        .pop()
        .map(|(_, control)| control)
        .ok_or_else(|| "no control".to_owned())
}

/// The set a wallpaper starts from.
#[must_use]
pub fn start_set(_working_copy: Option<&Path>, _theme_dir: &Path) -> SucroseProperties {
    builtin_set().clone()
}

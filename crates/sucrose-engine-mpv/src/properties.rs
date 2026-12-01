//! The mpv property set (PROP-05) and how its values reach the player (PROP-02).
//!
//! A Gif or Video theme on mpv has the legacy `MpvProperties` set (the keys are raw mpv property names) with the D-06
//! `volume` after `mute`, or the theme's own `SucroseProperties.json` when it has one. Values are applied with the
//! legacy rules of `SE.MpvPlayer/Helper/Properties.cs`, once at the start and again for every live change.
//!
//! Security change against the legacy app: a key that names an mpv property that writes files, loads code or opens a
//! channel is refused ([`REFUSED_PROPERTIES`]); the legacy app set any name a theme wrote (D-017).
//!
//! Nothing here loads libmpv: the player is a [`PropertySink`], so every rule is tested with a stub.

use std::{
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
};

use sucrose_core::properties::{
    Control, ControlKind, PROPERTIES_FILE, PropertiesError, SucroseProperties, parse_properties, read_properties,
};

/// The mpv properties a theme or a working copy can never set: they write files, read files, load code or scripts, open
/// a control channel or read more configuration. Compared in lower case, without a list suffix (`-append`, `-add`, `-pre`,
/// `-set`, `-clr`, `-remove`, `-toggle`) and without an `options/` path in front.
pub const REFUSED_PROPERTIES: &[&str] = &[
    "stream-record",
    "stream-dump",
    "record-file",
    "screenshot-directory",
    "screenshot-template",
    "input-ipc-server",
    "input-ipc-client",
    "input-conf",
    "input-commands",
    "script",
    "scripts",
    "script-opts",
    "load-scripts",
    "config",
    "config-dir",
    "include",
    "log-file",
    "watch-later-directory",
    // The mpv 0.36+ names of the screenshot and watch-later directory options.
    "screenshot-dir",
    "watch-later-dir",
    "write-filename-in-watch-later-config",
    "save-position-on-quit",
    "use-filedir-conf",
    "ytdl",
    "ytdl-path",
    "ytdl-raw-options",
    "ytdl-format",
    "glsl-shaders",
    "glsl-shader",
    "gpu-shader-cache-dir",
    "icc-cache-dir",
    "cache-dir",
    "demuxer-cache-dir",
    "cache-on-disk",
    "vo",
    "vo-image-outdir",
    "ao",
    "terminal",
    // Filters: libavfilter graphs can write files and the vapoursynth filter runs a script.
    "vf",
    "af",
    "lavfi-complex",
    // Writes a statistics file.
    "dump-stats",
    // Reads a file of input commands.
    "input-file",
    // Read local files; the singular forms are mpv's aliases of the plural lists, which is_refused does not map.
    "sub-file",
    "sub-files",
    "audio-file",
    "audio-files",
    "external-file",
    "external-files",
    // mpv's alias of aid, which the engine owns (the sound role); is_refused does not map aliases.
    "audio",
    // Found by the sweep of tests/deny_list.rs: every other option the pinned libmpv marks as taking a file path
    // (playlists, search paths, device paths, certificates and keys, LUTs, ICC profiles, fonts, chapters, history and
    // the encoder output `o`). The maintainer confirmed refusing them all on 2026-12-01 (04-CONTEXT D-31).
    "playlist",
    "cover-art-files",
    "sub-file-paths",
    "audio-file-paths",
    "watch-history-path",
    "ordered-chapters-files",
    "chapters-file",
    "dvd-device",
    "dvda-device",
    "bluray-device",
    "bluray-key-file",
    "cookies-file",
    "tls-ca-file",
    "tls-cert-file",
    "tls-key-file",
    "sub-ass-styles",
    "sub-fonts-dir",
    "osd-fonts-dir",
    "ao-pcm-file",
    "icc-profile",
    "lut",
    "image-lut",
    "target-lut",
    "o",
    // Applies a configuration profile, which can hold any option above.
    "profile",
];

/// Properties the engine owns: the sound role (a follower of a Duplicate group stays silent, Phase 2 D-02) and the
/// window the player is embedded in. A set cannot change them.
const ENGINE_OWNED: &[&str] = &["aid", "wid"];

/// The suffixes mpv puts after a list option's name.
const LIST_SUFFIXES: &[&str] = &["-append", "-add", "-pre", "-set", "-clr", "-remove", "-toggle"];

/// The paths in front of an option name that read or write the option itself.
const OPTION_PATHS: &[&str] = &["options/", "file-local-options/"];

/// A property name that was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The name as it was written.
    pub name: String,
}

/// What an apply did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Applied {
    /// How many writes mpv took.
    pub written: usize,
    /// How many names a set replacement put back to the value mpv reported before the applier first wrote them.
    pub restored: usize,
    /// The writes mpv refused: the property name and mpv's message (never the value, it can be a password).
    pub failed: Vec<(String, String)>,
    /// The names that were refused and never set.
    pub refused: Vec<String>,
}

impl Applied {
    fn merge(&mut self, other: Self) {
        self.written += other.written;
        self.restored += other.restored;
        self.failed.extend(other.failed);
        self.refused.extend(other.refused);
    }
}

/// Where property writes go: the player. A name mpv does not know or a value it cannot parse is an error that changes
/// nothing else.
pub trait PropertySink {
    /// Sets one property, the name exactly as written.
    ///
    /// # Errors
    /// mpv's description of why it refused (it never contains the value).
    fn set(&self, name: &str, value: &str) -> Result<(), String>;

    /// Reads one property as text, when the player can say. The default cannot, so nothing is put back for a name it
    /// wrote.
    fn get(&self, _name: &str) -> Option<String> {
        None
    }
}

/// The legacy built-in mpv set with the D-06 `volume` slider right after `mute`.
///
/// # Panics
/// Never for the file in this build: a test parses it, so an invalid set cannot ship.
#[must_use]
pub fn builtin_set() -> &'static SucroseProperties {
    static SET: OnceLock<SucroseProperties> = OnceLock::new();
    SET.get_or_init(|| {
        parse_properties(include_str!("properties-mpv.json"))
            .expect("the embedded built-in property set is valid JSON (a test parses it)")
    })
}

/// Whether `name` names a property a set can never set ([`REFUSED_PROPERTIES`] and the properties the engine owns).
#[must_use]
pub fn is_refused(name: &str) -> bool {
    let mut base = name.to_ascii_lowercase();
    for path in OPTION_PATHS {
        if let Some(rest) = base.strip_prefix(path) {
            base = rest.to_owned();
            break;
        }
    }
    for suffix in LIST_SUFFIXES {
        if let Some(rest) = base.strip_suffix(suffix) {
            base = rest.to_owned();
            break;
        }
    }
    REFUSED_PROPERTIES.contains(&base.as_str()) || ENGINE_OWNED.contains(&base.as_str())
}

/// The mpv writes (name, value) that a control of key `key` leads to, by the legacy rules: a slider or numberbox sets a
/// number inside its bounds (`scale-blur` also sets the three other blurs), a textbox, colorpicker or passwordbox its
/// text, a checkbox `yes` or `no` (`sid`: `auto` or `no`), a dropdown its index when the chosen item's text is a
/// number and the lower-cased text otherwise. A label, button, file dropdown or unknown type sets nothing. The name is
/// passed exactly as written.
///
/// # Errors
/// [`Refused`] when the name is one of [`REFUSED_PROPERTIES`]; nothing is set then.
pub fn mpv_commands(key: &str, control: &Control) -> Result<Vec<(String, String)>, Refused> {
    if is_refused(key) {
        return Err(Refused { name: key.to_owned() });
    }
    let one = |value: String| vec![(key.to_owned(), value)];
    Ok(match &control.kind {
        ControlKind::Slider { min, max, value, .. } => {
            let Some(value) = bounded(*value, *min, *max) else {
                return Ok(Vec::new());
            };
            let text = number(value);
            let mut writes = one(text.clone());
            if key == "scale-blur" {
                for other in ["cscale-blur", "dscale-blur", "tscale-blur"] {
                    writes.push((other.to_owned(), text.clone()));
                }
            }
            writes
        }
        ControlKind::Numberbox { min, max, value, .. } => {
            bounded(*value, *min, *max).map_or_else(Vec::new, |value| one(number(value)))
        }
        ControlKind::Textbox { value } | ControlKind::Colorpicker { value } | ControlKind::Passwordbox { value } => {
            one(value.clone())
        }
        ControlKind::Checkbox { value } => one(match (key == "sid", *value) {
            (true, true) => "auto",
            (false, true) => "yes",
            (_, false) => "no",
        }
        .to_owned()),
        ControlKind::Dropdown { value, items, .. } => {
            let text = usize::try_from(*value)
                .ok()
                .and_then(|index| items.get(index))
                .map_or("", String::as_str);
            if text.is_empty() {
                Vec::new()
            } else if text.trim().parse::<i64>().is_ok() {
                one(value.to_string())
            } else {
                one(text.to_lowercase())
            }
        }
        ControlKind::Label { .. }
        | ControlKind::Button { .. }
        | ControlKind::Filedropdown { .. }
        | ControlKind::Unknown { .. } => Vec::new(),
    })
}

/// `value` held inside `min` and `max`; `None` for a value that is not a number.
fn bounded(value: f64, min: f64, max: f64) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    Some(if min.is_finite() && max.is_finite() && min <= max {
        value.clamp(min, max)
    } else {
        value
    })
}

/// A number as mpv gets it: no trailing `.0`, no `-0`.
fn number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        value.to_string()
    }
}

/// The level mpv plays at: the wallpaper volume (the global level, 0 to 100) times the set's volume over 100, rounded;
/// 0 while muted (D-06).
#[must_use]
pub fn effective_level(global: u8, set_volume: u8, muted: bool) -> u8 {
    if muted {
        return 0;
    }
    let product = u32::from(global.min(100)) * u32::from(set_volume.min(100));
    u8::try_from((product + 50) / 100).unwrap_or(100)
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
/// `SucroseProperties.json`, else the built-in set. A file that cannot be read is logged once and the next source plays,
/// so a broken file never stops a wallpaper. A theme file with no control gives an empty set.
#[must_use]
pub fn start_set(working_copy: Option<&Path>, theme_dir: &Path) -> SucroseProperties {
    start_set_reporting(working_copy, theme_dir).0
}

/// [`start_set`] that also says whether the set came from the working copy (`true`) or from the theme's file or the
/// built-in set (`false`).
#[must_use]
pub fn start_set_reporting(working_copy: Option<&Path>, theme_dir: &Path) -> (SucroseProperties, bool) {
    if let Some(copy) = working_copy {
        match read_properties(copy) {
            Ok(properties) => {
                tracing::info!("properties from working copy");
                return (properties, true);
            }
            Err(error) => {
                tracing::warn!(%error, "the working copy of the mpv properties cannot be read, its source is used")
            }
        }
    }
    let set = match read_properties(&theme_dir.join(PROPERTIES_FILE)) {
        Ok(properties) => properties,
        Err(PropertiesError::Missing(_)) => builtin_set().clone(),
        Err(error) => {
            tracing::warn!(%error, "the theme's own property file cannot be read, the built-in mpv set is used");
            builtin_set().clone()
        }
    };
    (set, false)
}

/// The three levels the played volume is made of.
#[derive(Debug, Clone, Copy)]
struct Levels {
    /// The wallpaper volume of the settings (0 to 100).
    global: u8,
    /// The set's `volume` slider (0 to 100).
    set_volume: u8,
    /// The set's `mute`.
    muted: bool,
}

impl Levels {
    /// The levels of a set that has not spoken yet: its volume is 100 and it is not muted.
    fn fresh(global: u8) -> Self {
        Self {
            global: global.min(100),
            set_volume: 100,
            muted: false,
        }
    }
}

/// Everything the applier's one mutex guards: the levels and the names written so far.
#[derive(Debug)]
struct ApplierState {
    levels: Levels,
    /// The names written, in first-write order, with the value the sink reported just before that first write (`None`
    /// when it could not say). Never replaced, so going back to an earlier theme puts back the player's own values.
    written: Vec<(String, Option<String>)>,
}

/// Applies controls to a [`PropertySink`] and keeps the volume the set and the settings make together.
#[derive(Debug)]
pub struct PropertyApplier {
    state: Mutex<ApplierState>,
}

impl PropertyApplier {
    /// An applier for a wallpaper whose settings volume is `global`; the set's volume is 100 and unmuted until it says
    /// otherwise.
    #[must_use]
    pub fn new(global: u8) -> Self {
        Self {
            state: Mutex::new(ApplierState {
                levels: Levels::fresh(global),
                written: Vec::new(),
            }),
        }
    }

    /// The wallpaper volume of the settings changed: the player plays the new level times the set's volume.
    ///
    /// # Errors
    /// mpv's message when it refuses the level.
    pub fn set_global(&self, sink: &dyn PropertySink, volume: u8) -> Result<(), String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let levels = &mut state.levels;
        levels.global = volume.min(100);
        sink.set(
            "volume",
            &effective_level(levels.global, levels.set_volume, levels.muted).to_string(),
        )
    }

    /// Applies one control: a refused name is logged once and never set, a write mpv refuses is logged and reported and
    /// changes nothing else. `volume` and `mute` of the set combine with the wallpaper volume instead of replacing it.
    pub fn apply(&self, sink: &dyn PropertySink, key: &str, control: &Control) -> Applied {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        apply_locked(&mut state, sink, key, control)
    }

    /// Applies every control of `set` in its order.
    pub fn apply_set(&self, sink: &dyn PropertySink, set: &SucroseProperties) -> Applied {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        apply_set_locked(&mut state, sink, set)
    }

    /// Replaces the running set with the next theme's, without a restart. The names the previous set wrote and the new
    /// one does not are put back first, in the order they were first written, to the value the player reported before
    /// the applier first wrote them; then the set's volume starts again from 100 and unmuted, the new set is applied in
    /// its file order and the effective volume is written last. One lock covers the whole run, so a live change waits
    /// for it and its writes never interleave with these. A name whose earlier value the player could not report is
    /// named in [`Applied::failed`] and nothing is invented for it.
    pub fn replace_set(&self, sink: &dyn PropertySink, set: &SucroseProperties) -> Applied {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut applied = Applied::default();
        let wanted: Vec<String> = set
            .list
            .iter()
            .filter_map(|(key, control)| mpv_commands(key, control).ok())
            .flatten()
            .map(|(name, _)| name)
            .collect();
        for (name, earlier) in std::mem::take(&mut state.written) {
            if wanted.contains(&name) {
                // The new value wins; the earlier one stays recorded for a later replacement.
                state.written.push((name, earlier));
                continue;
            }
            let Some(value) = earlier else {
                tracing::warn!(property = %name, "no earlier value to put back");
                applied.failed.push((name, "no earlier value to put back".to_owned()));
                continue;
            };
            match sink.set(&name, &value) {
                Ok(()) => applied.restored += 1,
                Err(message) => {
                    // Only the name and mpv's message: the value can be a password.
                    tracing::warn!(property = %name, %message, "mpv refused putting a property back");
                    applied.failed.push((name.clone(), message));
                    state.written.push((name, Some(value)));
                }
            }
        }
        state.levels = Levels::fresh(state.levels.global);
        applied.merge(apply_set_locked(&mut state, sink, set));
        let levels = state.levels;
        let level = effective_level(levels.global, levels.set_volume, levels.muted);
        write(&mut applied, sink, "volume", &level.to_string());
        applied
    }
}

/// Applies one control with the state already locked.
fn apply_locked(state: &mut ApplierState, sink: &dyn PropertySink, key: &str, control: &Control) -> Applied {
    let mut applied = Applied::default();
    let commands = match mpv_commands(key, control) {
        Ok(commands) => commands,
        Err(refused) => {
            tracing::warn!(property = %refused.name, "an mpv property that writes files, loads code or opens a channel is refused");
            applied.refused.push(refused.name);
            return applied;
        }
    };
    match &control.kind {
        ControlKind::Slider { min, max, value, .. } if key == "volume" => {
            if let Some(value) = bounded(*value, *min, *max) {
                state.levels.set_volume = rounded_level(value);
            }
        }
        ControlKind::Checkbox { value } if key == "mute" => state.levels.muted = *value,
        _ => {}
    }
    for (name, value) in commands {
        if key == "volume" && name == "volume" {
            continue;
        }
        write_recorded(state, &mut applied, sink, &name, &value);
    }
    if key == "volume" || key == "mute" {
        let levels = state.levels;
        let level = effective_level(levels.global, levels.set_volume, levels.muted);
        write(&mut applied, sink, "volume", &level.to_string());
    }
    applied
}

/// Applies every control of `set` in its order with the state already locked.
fn apply_set_locked(state: &mut ApplierState, sink: &dyn PropertySink, set: &SucroseProperties) -> Applied {
    let mut applied = Applied::default();
    for (key, control) in &set.list {
        applied.merge(apply_locked(state, sink, key, control));
    }
    applied
}

/// [`write`] that first reads the player's value of a name the applier has not written yet, and keeps it when the write
/// took (a refused write changed nothing, so there is nothing to put back).
fn write_recorded(state: &mut ApplierState, applied: &mut Applied, sink: &dyn PropertySink, name: &str, value: &str) {
    let earlier = (!state.written.iter().any(|(known, _)| known == name)).then(|| sink.get(name));
    let failed_before = applied.failed.len();
    write(applied, sink, name, value);
    if let Some(earlier) = earlier
        && applied.failed.len() == failed_before
    {
        state.written.push((name.to_owned(), earlier));
    }
}

/// A number held in 0 to 100 as a level.
fn rounded_level(value: f64) -> u8 {
    // The value is inside 0..=100 after the clamp, so the cast cannot truncate or change sign.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let level = value.round().clamp(0.0, 100.0) as u8;
    level
}

fn write(applied: &mut Applied, sink: &dyn PropertySink, name: &str, value: &str) {
    match sink.set(name, value) {
        Ok(()) => applied.written += 1,
        Err(message) => {
            // Only the name and mpv's message: the value can be a password.
            tracing::warn!(property = %name, %message, "mpv refused a property");
            applied.failed.push((name.to_owned(), message));
        }
    }
}

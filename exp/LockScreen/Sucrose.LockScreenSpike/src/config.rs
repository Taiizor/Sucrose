//! The spike's switch: a small JSON file in the admin-only data folder (pure code, no OS calls except the clock).
//!
//! `{ "enabled": true, "valid_until": 1767225600 }`: the DLL does nothing unless `enabled` is true and `valid_until`
//! (Unix seconds) lies in the future but not further than [`MAX_WINDOW_SECS`] ahead. That is the dead-man timer: the
//! installer writes `now + 30 minutes`, so the DLL turns inert on its own even when nothing else works. A missing,
//! unreadable or malformed file means disarmed. The JSON is read by hand (no serde) because the file has two fields.

use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The dead-man window the installer writes: 30 minutes.
pub const DEAD_MAN_SECS: u64 = 30 * 60;

/// The furthest `valid_until` the DLL accepts, measured from now. A value beyond it counts as disarmed, so a typo or a
/// hand-edited year 2100 cannot keep the provider active.
pub const MAX_WINDOW_SECS: u64 = 2 * 60 * 60;

/// The largest config file the DLL reads.
const MAX_FILE_BYTES: u64 = 4096;

/// The parsed switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpikeConfig {
    /// The master switch.
    pub enabled: bool,
    /// The dead-man time: Unix seconds after which the DLL is inert.
    pub valid_until: u64,
}

impl SpikeConfig {
    /// True when the switch is on and `now` lies before `valid_until`, which itself is at most [`MAX_WINDOW_SECS`] ahead.
    #[must_use]
    pub fn is_armed(&self, now: u64) -> bool {
        self.enabled && now < self.valid_until && self.valid_until - now <= MAX_WINDOW_SECS
    }

    /// The JSON text the installer writes.
    #[must_use]
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"enabled\": {},\n  \"valid_until\": {}\n}}\n",
            self.enabled, self.valid_until
        )
    }
}

/// True when `config` exists and is armed at `now`; a missing config is disarmed.
#[must_use]
pub fn is_armed(config: Option<&SpikeConfig>, now: u64) -> bool {
    config.is_some_and(|config| config.is_armed(now))
}

/// The current time in Unix seconds (0 when the clock is before 1970).
#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// The raw token that follows `"key":` in a flat JSON object, up to the next `,`, `}` or white space.
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let at = text.find(&needle)?;
    let rest = text[at + needle.len()..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| c == ',' || c == '}' || c.is_whitespace())
        .unwrap_or(rest.len());
    let token = &rest[..end];
    (!token.is_empty()).then_some(token)
}

/// Parses the config text; `None` when a field is missing or has the wrong type.
#[must_use]
pub fn parse(text: &str) -> Option<SpikeConfig> {
    let enabled = match field(text, "enabled")? {
        "true" => true,
        "false" => false,
        _ => return None,
    };
    let valid_until = field(text, "valid_until")?.parse::<u64>().ok()?;
    Some(SpikeConfig { enabled, valid_until })
}

/// Parses the config from `reader` (an opened file); `None` when it holds more than the size limit, is not UTF-8 or is
/// malformed.
pub fn read_from(reader: impl Read) -> Option<SpikeConfig> {
    let mut text = String::new();
    reader.take(MAX_FILE_BYTES + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    parse(&text)
}

/// Reads and parses the config file; `None` when it is missing, too large, unreadable or malformed.
#[must_use]
pub fn load(path: &Path) -> Option<SpikeConfig> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    parse(&std::fs::read_to_string(path).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_file_parses_and_round_trips() {
        let config = parse("{ \"enabled\": true, \"valid_until\": 1800 }").expect("valid");
        assert_eq!(
            config,
            SpikeConfig {
                enabled: true,
                valid_until: 1800
            }
        );
        assert_eq!(parse(&config.to_json()), Some(config));
    }

    #[test]
    fn a_missing_field_or_a_wrong_type_is_disarmed() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("{ \"enabled\": true }"), None);
        assert_eq!(parse("{ \"valid_until\": 5 }"), None);
        assert_eq!(parse("{ \"enabled\": \"yes\", \"valid_until\": 5 }"), None);
        assert_eq!(parse("{ \"enabled\": true, \"valid_until\": -5 }"), None);
        assert_eq!(parse("{ \"enabled\": true, \"valid_until\": 1.5 }"), None);
        assert_eq!(parse("not json at all"), None);
    }

    #[test]
    fn arming_needs_the_switch_a_future_time_and_a_short_window() {
        let on = SpikeConfig {
            enabled: true,
            valid_until: 1000 + DEAD_MAN_SECS,
        };
        assert!(on.is_armed(1000));
        assert!(on.is_armed(1000 + DEAD_MAN_SECS - 1));
        assert!(!on.is_armed(1000 + DEAD_MAN_SECS), "the timer has run out");
        assert!(!SpikeConfig { enabled: false, ..on }.is_armed(1000));
        let far = SpikeConfig {
            enabled: true,
            valid_until: 1000 + MAX_WINDOW_SECS + 1,
        };
        assert!(!far.is_armed(1000), "a window beyond the maximum is disarmed");
        let edge = SpikeConfig {
            enabled: true,
            valid_until: 1000 + MAX_WINDOW_SECS,
        };
        assert!(edge.is_armed(1000));
    }

    #[test]
    fn no_config_is_disarmed() {
        assert!(!is_armed(None, 1000));
        assert!(is_armed(
            Some(&SpikeConfig {
                enabled: true,
                valid_until: 2000
            }),
            1000
        ));
    }

    #[test]
    fn a_reader_is_parsed_up_to_the_size_limit() {
        let config = SpikeConfig {
            enabled: true,
            valid_until: 1800,
        };
        assert_eq!(read_from(config.to_json().as_bytes()), Some(config));
        let padded = format!("{}{}", config.to_json(), " ".repeat(MAX_FILE_BYTES as usize));
        assert_eq!(read_from(padded.as_bytes()), None, "a file over the limit is disarmed");
    }

    #[test]
    fn a_missing_file_loads_as_none() {
        let path = std::env::temp_dir().join(format!("spike-config-missing-{}.json", std::process::id()));
        assert_eq!(load(&path), None);
    }
}

//! The consent gate and the installation ID (D-42, D-43, issue #213).
//!
//! Until the person has answered the data question (`General.ConsentAnswered`) nothing is posted and no crash report is
//! written or sent, whatever the two switches say. Every caller asks the two gates here ([`may_send_statistics`],
//! [`may_write_reports`]); none reads the switches itself. The installation ID is a random version 4 GUID the service creates
//! once ([`settle_at_start`]); it is derived from nothing on the computer and is never logged.

use std::{
    hash::{BuildHasher, Hasher, RandomState},
    time::{SystemTime, UNIX_EPOCH},
};

use sucrose_config::{model::Settings, store::LoadOutcome};
use sucrose_http::soferity::{ZERO_GUID, is_guid_text};

use crate::settings_host::SettingsHost;

/// What [`settle_at_start`] changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartFix {
    /// A new installation ID was made (none was stored, or the stored text was not a lower-case GUID).
    pub id_created: bool,
    /// The settings were migrated from the C# files with both data switches off, which counts as an answer (P2).
    pub answered_from_classic: bool,
}

impl StartFix {
    /// Whether the settings changed.
    pub const fn changed(self) -> bool {
        self.id_created || self.answered_from_classic
    }
}

/// Whether a Download, Search, Online or Analytic post may be sent: the person has answered and Share Usage Statistics is on.
#[must_use]
pub const fn may_send_statistics(settings: &Settings) -> bool {
    settings.general.consent_answered && settings.general.telemetry_data
}

/// Whether a crash report may be written or sent: the person has answered and error reporting is on.
#[allow(
    dead_code,
    reason = "the crash-report writer of 05-59 asks it; until then only its tests do"
)]
#[must_use]
pub const fn may_write_reports(settings: &Settings) -> bool {
    settings.general.consent_answered && settings.general.exception_data
}

/// Makes the installation ID when there is none and decides whether a migrated C# file already answered the question.
///
/// A stored ID that is not a lower-case GUID in the "D" form, or is the all-zero GUID, is replaced. A start whose settings were
/// just migrated from the C# files (`LoadOutcome::Migrated`) with both data switches off counts as answered, because the C# app
/// defaulted both on, so "off" was a choice (P2); any other migrated combination, and every other kind of start, is asked.
pub fn settle_at_start(settings: &mut Settings, outcome: LoadOutcome) -> StartFix {
    let id_created = !is_installation_id(&settings.general.installation_id);
    if id_created {
        settings.general.installation_id = new_installation_id();
    }
    let answered_from_classic = outcome == LoadOutcome::Migrated
        && !settings.general.consent_answered
        && !settings.general.telemetry_data
        && !settings.general.exception_data;
    if answered_from_classic {
        settings.general.consent_answered = true;
    }
    StartFix {
        id_created,
        answered_from_classic,
    }
}

/// Replaces the installation ID with a new random one and returns it (`PortalRequest::NewInstallationId`, D-43). The old ID is gone;
/// the next request reads the new one. When the settings cannot be saved the old ID stays and the error is the sentence for the log.
///
/// # Errors
///
/// The sentence of the failed save.
pub fn replace_installation_id(host: &mut SettingsHost) -> Result<String, String> {
    let id = new_installation_id();
    let stored = id.clone();
    host.update(move |settings| settings.general.installation_id = stored)?;
    Ok(id)
}

/// Whether `text` can be kept as an installation ID: a GUID in the "D" form, lower case, not all zero.
fn is_installation_id(text: &str) -> bool {
    is_guid_text(text) && text != ZERO_GUID && !text.bytes().any(|byte| byte.is_ascii_uppercase())
}

/// A new random installation ID: a version 4 GUID in the "D" form, lower case.
///
/// The bytes come from two values of std's randomly keyed `RandomState` (each key set is new per call), mixed with the process id and
/// the time so two calls never agree; no crate is added and nothing of the computer is read.
#[must_use]
pub fn new_installation_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut bytes = [0_u8; 16];
    for (index, half) in bytes.chunks_mut(8).enumerate() {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.write_u128(nanos);
        hasher.write_usize(index);
        half.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = |range: std::ops::Range<usize>| {
        bytes[range]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    format!(
        "{}-{}-{}-{}-{}",
        hex(0..4),
        hex(4..6),
        hex(6..8),
        hex(8..10),
        hex(10..16)
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const ALL_OUTCOMES: [LoadOutcome; 4] = [
        LoadOutcome::Loaded,
        LoadOutcome::RestoredFromBackup,
        LoadOutcome::Migrated,
        LoadOutcome::Defaults,
    ];

    #[test]
    fn a_fresh_settings_file_gets_one_installation_id_that_a_second_start_keeps() {
        let mut settings = Settings::default();
        assert_eq!(settings.general.installation_id, "");

        let first = settle_at_start(&mut settings, LoadOutcome::Defaults);
        assert!(first.id_created);
        assert!(is_installation_id(&settings.general.installation_id));
        let id = settings.general.installation_id.clone();

        let second = settle_at_start(&mut settings, LoadOutcome::Loaded);
        assert!(!second.changed(), "a second start changes nothing");
        assert_eq!(settings.general.installation_id, id, "and keeps the same ID");
    }

    #[test]
    fn the_installation_id_is_a_version_4_guid_in_the_d_form() {
        let mut seen = HashSet::new();
        for _ in 0..1000 {
            let id = new_installation_id();
            assert_eq!(id.len(), 36, "{id}");
            assert!(
                id.bytes()
                    .enumerate()
                    .all(|(index, byte)| if matches!(index, 8 | 13 | 18 | 23) {
                        byte == b'-'
                    } else {
                        byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
                    }),
                "lower-case hex in the D form: {id}"
            );
            assert_eq!(id.as_bytes()[14], b'4', "the version nibble: {id}");
            assert!(
                matches!(id.as_bytes()[19], b'8' | b'9' | b'a' | b'b'),
                "the variant: {id}"
            );
            assert_ne!(id, ZERO_GUID);
            assert!(seen.insert(id), "every ID is different");
        }
        // A stored value that is not such a GUID is replaced, a good one is kept.
        for bad in ["x", "", ZERO_GUID, "4F2A9C1E-7B3D-4A68-8E15-0C9D2B7A6F31"] {
            let mut settings = Settings::default();
            settings.general.installation_id = bad.to_owned();
            assert!(
                settle_at_start(&mut settings, LoadOutcome::Loaded).id_created,
                "{bad:?}"
            );
            assert!(is_installation_id(&settings.general.installation_id));
        }
        let mut settings = Settings::default();
        settings.general.installation_id = "4f2a9c1e-7b3d-4a68-8e15-0c9d2b7a6f31".to_owned();
        assert!(!settle_at_start(&mut settings, LoadOutcome::Loaded).id_created);
    }

    #[test]
    fn nothing_is_sent_or_written_before_the_consent_answer() {
        let mut settings = Settings::default();
        settings.general.telemetry_data = true;
        settings.general.exception_data = true;
        assert!(!may_send_statistics(&settings));
        assert!(!may_write_reports(&settings));

        settings.general.consent_answered = true;
        assert!(may_send_statistics(&settings));
        assert!(may_write_reports(&settings));

        settings.general.telemetry_data = false;
        assert!(!may_send_statistics(&settings), "answered but the switch is off");
        assert!(may_write_reports(&settings));
        settings.general.exception_data = false;
        assert!(!may_write_reports(&settings));
    }

    #[test]
    fn a_migrated_classic_file_with_both_switches_off_counts_as_answered() {
        let mut off = Settings::default();
        let fix = settle_at_start(&mut off, LoadOutcome::Migrated);
        assert!(fix.answered_from_classic);
        assert!(off.general.consent_answered);

        for (telemetry, exception) in [(true, false), (false, true), (true, true)] {
            let mut settings = Settings::default();
            settings.general.telemetry_data = telemetry;
            settings.general.exception_data = exception;
            let fix = settle_at_start(&mut settings, LoadOutcome::Migrated);
            assert!(!fix.answered_from_classic, "{telemetry} {exception}");
            assert!(!settings.general.consent_answered, "one switch on stays unanswered");
        }
    }

    #[test]
    fn a_fresh_file_with_both_switches_off_stays_unanswered() {
        for outcome in ALL_OUTCOMES {
            if outcome == LoadOutcome::Migrated {
                continue;
            }
            let mut settings = Settings::default();
            let fix = settle_at_start(&mut settings, outcome);
            assert!(!fix.answered_from_classic, "{outcome:?}");
            assert!(!settings.general.consent_answered, "{outcome:?} is asked");
        }
    }
}

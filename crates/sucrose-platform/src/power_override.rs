//! The pure side of the Stay Awake override (05-84, D-065): the machine-wide `powercfg /requestsoverride` entries that tell
//! Windows to ignore the display and system requests of the web engines' processes.
//!
//! The legacy app ran one elevated command over the WebView2 and CefSharp process names whenever the user turned Stay Awake
//! on or off. Here the elevated process ([`crate::ElevatedVerb::PowerOverrideAdd`] and
//! [`crate::ElevatedVerb::PowerOverrideRemove`]) takes no name and no argument from its command line: the names are the
//! constants of [`OVERRIDE_PROCESSES`], and the work goes through [`OverrideStore`], which the Windows registry and
//! `powercfg.exe` implement in `os_windows/power_override.rs` and the tests implement in memory. So the rules run, and are tested,
//! on every OS:
//!
//! - an override is written only for a name that has none, and is recorded under [`RECORD_KEY`] as it is written;
//! - a name that has an override Sucrose did not record is left alone and not recorded;
//! - a name that is recorded is not written again;
//! - the removal takes away exactly the recorded overrides, then their records, then the key when it is empty;
//! - a process that is not elevated touches nothing, not even a read.

use crate::userinit::{EXIT_DONE, EXIT_NOT_ELEVATED, EXIT_REGISTRY};

/// The processes whose requests Windows is told to ignore while Stay Awake is off. They stand for the two names of the legacy
/// `Power.cs` (`SMMRP.WebViewFullName` and `SMMRP.CefSharpFullName`): `msedgewebview2.exe` is the same, and `sucrose.exe` takes the
/// place of `CefSharp.BrowserSubprocess.exe` because CEF runs inside `sucrose.exe` (D-036). An override covers every process of that name, so
/// while it is in place Windows also ignores the requests of the service and its renderers, and those of every WebView2 host of the
/// machine.
pub const OVERRIDE_PROCESSES: [&str; 2] = ["sucrose.exe", "msedgewebview2.exe"];

/// The request types the override applies to, as the legacy command wrote them: the display and the system.
pub const REQUESTS: &str = "DISPLAY SYSTEM";

/// The machine-wide key under HKLM (64-bit view) where Sucrose records each override it wrote: one string value per process name,
/// holding the request types written.
pub const RECORD_KEY: &str = r"Software\Sucrose\PowerOverride";

/// Why the store could not read, write or remove an override or its record.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OverrideError {
    /// A registry call or the `powercfg.exe` call failed.
    #[error("{context} failed with code {code}")]
    Failed {
        /// What was being done.
        context: &'static str,
        /// The OS error code, or the exit code of `powercfg.exe`.
        code: i32,
    },
}

/// The overrides of the machine and Sucrose's record of the ones it wrote, as [`add_recorded`] and [`remove_recorded`] use them.
pub trait OverrideStore {
    /// Whether an override exists for the process `name`, whoever wrote it.
    ///
    /// # Errors
    /// [`OverrideError::Failed`] when the answer cannot be read.
    fn existing(&mut self, name: &str) -> Result<bool, OverrideError>;
    /// The process names Sucrose recorded, in the order of the record.
    ///
    /// # Errors
    /// [`OverrideError::Failed`] when the record cannot be read.
    fn recorded(&mut self) -> Result<Vec<String>, OverrideError>;
    /// Writes the override of `name` for the request types `requests`.
    ///
    /// # Errors
    /// [`OverrideError::Failed`] when the override was not written.
    fn set_override(&mut self, name: &str, requests: &str) -> Result<(), OverrideError>;
    /// Removes the override of `name`.
    ///
    /// # Errors
    /// [`OverrideError::Failed`] when the override was not removed.
    fn clear_override(&mut self, name: &str) -> Result<(), OverrideError>;
    /// Records that Sucrose wrote the override of `name`.
    ///
    /// # Errors
    /// [`OverrideError::Failed`] when the record was not written.
    fn record(&mut self, name: &str, requests: &str) -> Result<(), OverrideError>;
    /// Removes the record of `name`; a record that is not there is success.
    ///
    /// # Errors
    /// [`OverrideError::Failed`] when the record was not removed.
    fn unrecord(&mut self, name: &str) -> Result<(), OverrideError>;
    /// Removes [`RECORD_KEY`] when it holds no value; a key that is not there is success.
    ///
    /// # Errors
    /// [`OverrideError::Failed`] when the key could not be read or removed.
    fn remove_record_key_if_empty(&mut self) -> Result<(), OverrideError>;
}

/// The arguments of `powercfg.exe` for the override of `name`: `/requestsoverride PROCESS <name> <requests...>` with the request
/// types as separate arguments, or without them (`None`) to remove the override. Nothing is joined into one string, so no
/// shell and no quoting is involved.
#[must_use]
pub fn powercfg_arguments(name: &str, requests: Option<&str>) -> Vec<String> {
    let mut arguments = vec!["/requestsoverride".to_owned(), "PROCESS".to_owned(), name.to_owned()];
    if let Some(requests) = requests {
        arguments.extend(requests.split_whitespace().map(str::to_owned));
    }
    arguments
}

/// The work of `power-override-add`: writes and records the override of each name of [`OVERRIDE_PROCESSES`] that is neither
/// recorded nor already overridden by someone else. Returns the exit code ([`EXIT_DONE`], [`EXIT_REGISTRY`] or
/// [`EXIT_NOT_ELEVATED`]); a process that is not elevated touches nothing.
pub fn add_recorded(elevated: bool, store: &mut impl OverrideStore) -> u8 {
    if !elevated {
        return EXIT_NOT_ELEVATED;
    }
    let Ok(recorded) = store.recorded() else {
        return EXIT_REGISTRY;
    };
    for name in OVERRIDE_PROCESSES {
        if is_recorded(&recorded, name) {
            continue;
        }
        match store.existing(name) {
            // Someone else's override: not ours to write over, record or remove.
            Ok(true) => continue,
            Ok(false) => {}
            Err(_) => return EXIT_REGISTRY,
        }
        // The record comes first, so an override of Sucrose's own is never left without one.
        if store.record(name, REQUESTS).is_err() {
            return EXIT_REGISTRY;
        }
        if store.set_override(name, REQUESTS).is_err() {
            let _ = store.unrecord(name);
            let _ = store.remove_record_key_if_empty();
            return EXIT_REGISTRY;
        }
    }
    EXIT_DONE
}

/// The work of `power-override-remove` (and the uninstaller's machine step): removes the override of each recorded name of
/// [`OVERRIDE_PROCESSES`], then its record, then [`RECORD_KEY`] when it is empty. An override that was not recorded stays.
/// Returns the exit code like [`add_recorded`].
pub fn remove_recorded(elevated: bool, store: &mut impl OverrideStore) -> u8 {
    if !elevated {
        return EXIT_NOT_ELEVATED;
    }
    let Ok(recorded) = store.recorded() else {
        return EXIT_REGISTRY;
    };
    let mut removed_any = false;
    let mut failed = false;
    // Only the constant names are ever passed on, whatever the record holds: a value somebody added to the key is not a name
    // to hand to powercfg. A name whose override cannot be removed keeps its record, so a later run can finish.
    for name in OVERRIDE_PROCESSES {
        if !is_recorded(&recorded, name) {
            continue;
        }
        if store.clear_override(name).is_err() || store.unrecord(name).is_err() {
            failed = true;
            continue;
        }
        removed_any = true;
    }
    if removed_any && store.remove_record_key_if_empty().is_err() {
        failed = true;
    }
    if failed { EXIT_REGISTRY } else { EXIT_DONE }
}

/// Whether the record holds the process `name` (registry value names ignore ASCII case).
fn is_recorded(recorded: &[String], name: &str) -> bool {
    recorded.iter().any(|entry| entry.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// A machine in memory: the overrides (name to request types), the record under [`RECORD_KEY`], whether that key
    /// exists, and every call, in order.
    #[derive(Default)]
    struct Fake {
        overrides: BTreeMap<String, String>,
        record: BTreeMap<String, String>,
        key_present: bool,
        calls: Vec<String>,
        /// A call that fails: its text as it appears in [`Fake::calls`].
        fail_on: Option<String>,
    }

    impl Fake {
        fn with_override(mut self, name: &str, requests: &str) -> Self {
            self.overrides.insert(name.to_owned(), requests.to_owned());
            self
        }

        fn with_record(mut self, name: &str) -> Self {
            self.record.insert(name.to_owned(), REQUESTS.to_owned());
            self.key_present = true;
            self
        }

        fn step(&mut self, call: String) -> Result<(), OverrideError> {
            let fails = self.fail_on.as_deref() == Some(call.as_str());
            self.calls.push(call);
            if fails {
                Err(OverrideError::Failed {
                    context: "fake",
                    code: 5,
                })
            } else {
                Ok(())
            }
        }

        /// The calls that changed the machine.
        fn writes(&self) -> Vec<&String> {
            self.calls
                .iter()
                .filter(|call| !call.starts_with("existing") && !call.starts_with("recorded"))
                .collect()
        }
    }

    impl OverrideStore for Fake {
        fn existing(&mut self, name: &str) -> Result<bool, OverrideError> {
            self.step(format!("existing {name}"))?;
            Ok(self.overrides.contains_key(name))
        }

        fn recorded(&mut self) -> Result<Vec<String>, OverrideError> {
            self.step("recorded".to_owned())?;
            Ok(self.record.keys().cloned().collect())
        }

        fn set_override(&mut self, name: &str, requests: &str) -> Result<(), OverrideError> {
            self.step(format!("set {name} {requests}"))?;
            self.overrides.insert(name.to_owned(), requests.to_owned());
            Ok(())
        }

        fn clear_override(&mut self, name: &str) -> Result<(), OverrideError> {
            self.step(format!("clear {name}"))?;
            self.overrides.remove(name);
            Ok(())
        }

        fn record(&mut self, name: &str, requests: &str) -> Result<(), OverrideError> {
            self.step(format!("record {name}"))?;
            self.record.insert(name.to_owned(), requests.to_owned());
            self.key_present = true;
            Ok(())
        }

        fn unrecord(&mut self, name: &str) -> Result<(), OverrideError> {
            self.step(format!("unrecord {name}"))?;
            self.record.remove(name);
            Ok(())
        }

        fn remove_record_key_if_empty(&mut self) -> Result<(), OverrideError> {
            self.step("remove key".to_owned())?;
            if self.record.is_empty() {
                self.key_present = false;
            }
            Ok(())
        }
    }

    #[test]
    fn add_writes_and_records_both_names_when_none_exists() {
        let mut store = Fake::default();

        assert_eq!(add_recorded(true, &mut store), EXIT_DONE);

        for name in OVERRIDE_PROCESSES {
            assert_eq!(store.overrides.get(name).map(String::as_str), Some(REQUESTS), "{name}");
            assert_eq!(store.record.get(name).map(String::as_str), Some(REQUESTS), "{name}");
            let recorded = store.calls.iter().position(|call| *call == format!("record {name}"));
            let written = store
                .calls
                .iter()
                .position(|call| *call == format!("set {name} {REQUESTS}"));
            assert!(
                recorded < written,
                "the record is made before the override is written, so an override of Sucrose's is never unrecorded: {:?}",
                store.calls
            );
        }
    }

    #[test]
    fn an_override_sucrose_did_not_write_is_left_alone_and_not_recorded() {
        let mut store = Fake::default().with_override("msedgewebview2.exe", "DISPLAY");

        assert_eq!(add_recorded(true, &mut store), EXIT_DONE);

        assert_eq!(
            store.overrides.get("msedgewebview2.exe").map(String::as_str),
            Some("DISPLAY"),
            "the foreign override keeps its value"
        );
        assert!(!store.record.contains_key("msedgewebview2.exe"), "and is not recorded");
        assert_eq!(
            store.overrides.get("sucrose.exe").map(String::as_str),
            Some(REQUESTS),
            "the other name is written"
        );
        assert!(store.record.contains_key("sucrose.exe"));
        // Nor does the removal take the foreign one away.
        assert_eq!(remove_recorded(true, &mut store), EXIT_DONE);
        assert!(store.overrides.contains_key("msedgewebview2.exe"));
        assert!(!store.overrides.contains_key("sucrose.exe"));
    }

    #[test]
    fn a_second_add_writes_nothing_new() {
        let mut store = Fake::default();
        assert_eq!(add_recorded(true, &mut store), EXIT_DONE);
        store.calls.clear();

        assert_eq!(add_recorded(true, &mut store), EXIT_DONE);

        assert!(store.writes().is_empty(), "nothing is written twice: {:?}", store.calls);
        assert_eq!(store.overrides.len(), 2);
        assert_eq!(store.record.len(), 2);
    }

    #[test]
    fn remove_takes_away_exactly_the_recorded_overrides() {
        let mut store = Fake::default()
            .with_override("sucrose.exe", REQUESTS)
            .with_override("msedgewebview2.exe", REQUESTS)
            .with_override("other.exe", "DISPLAY")
            .with_record("sucrose.exe")
            .with_record("msedgewebview2.exe");

        assert_eq!(remove_recorded(true, &mut store), EXIT_DONE);

        assert_eq!(store.overrides.keys().collect::<Vec<_>>(), ["other.exe"]);
        assert!(store.record.is_empty(), "every record is gone");
        assert!(!store.key_present, "and the key with them");
    }

    #[test]
    fn remove_with_no_record_changes_nothing() {
        let mut store = Fake::default()
            .with_override("sucrose.exe", "DISPLAY")
            .with_override("msedgewebview2.exe", REQUESTS);

        assert_eq!(remove_recorded(true, &mut store), EXIT_DONE);

        assert!(store.writes().is_empty(), "nothing is changed: {:?}", store.calls);
        assert_eq!(store.overrides.len(), 2, "an override nobody recorded stays");
    }

    #[test]
    fn an_unelevated_run_writes_nothing() {
        let mut store = Fake::default()
            .with_override("sucrose.exe", REQUESTS)
            .with_record("sucrose.exe");

        assert_eq!(add_recorded(false, &mut store), EXIT_NOT_ELEVATED);
        assert_eq!(remove_recorded(false, &mut store), EXIT_NOT_ELEVATED);

        assert!(store.calls.is_empty(), "not even a read: {:?}", store.calls);
        assert_eq!(store.overrides.len(), 1);
        assert_eq!(store.record.len(), 1);
    }

    #[test]
    fn add_add_remove_leaves_no_override_and_no_record() {
        let mut store = Fake::default();

        assert_eq!(add_recorded(true, &mut store), EXIT_DONE);
        assert_eq!(add_recorded(true, &mut store), EXIT_DONE);
        assert_eq!(remove_recorded(true, &mut store), EXIT_DONE);

        assert!(store.overrides.is_empty());
        assert!(store.record.is_empty());
        assert!(!store.key_present);
        // And a further removal changes nothing.
        store.calls.clear();
        assert_eq!(remove_recorded(true, &mut store), EXIT_DONE);
        assert!(store.writes().is_empty(), "{:?}", store.calls);
    }

    #[test]
    fn a_failed_write_takes_its_record_back_and_stops() {
        let mut store = Fake {
            fail_on: Some(format!("set sucrose.exe {REQUESTS}")),
            ..Fake::default()
        };

        assert_eq!(add_recorded(true, &mut store), EXIT_REGISTRY);

        assert!(store.overrides.is_empty());
        assert!(
            store.record.is_empty(),
            "no record for an override that was not written"
        );
    }

    #[test]
    fn a_failed_removal_keeps_its_record_so_a_retry_can_finish() {
        let mut store = Fake::default()
            .with_override("sucrose.exe", REQUESTS)
            .with_override("msedgewebview2.exe", REQUESTS)
            .with_record("sucrose.exe")
            .with_record("msedgewebview2.exe");
        store.fail_on = Some("clear sucrose.exe".to_owned());

        assert_eq!(remove_recorded(true, &mut store), EXIT_REGISTRY);

        assert!(store.record.contains_key("sucrose.exe"), "the record stays");
        assert!(store.overrides.contains_key("sucrose.exe"));
        assert!(
            !store.overrides.contains_key("msedgewebview2.exe"),
            "the other name was still removed"
        );
        assert!(store.key_present, "the key stays while a record is left");

        store.fail_on = None;
        assert_eq!(remove_recorded(true, &mut store), EXIT_DONE);
        assert!(store.overrides.is_empty() && store.record.is_empty() && !store.key_present);
    }

    #[test]
    fn a_record_of_a_name_that_is_not_ours_is_never_acted_on() {
        let mut store = Fake::default()
            .with_override("other.exe", REQUESTS)
            .with_record("other.exe");

        assert_eq!(remove_recorded(true, &mut store), EXIT_DONE);

        assert!(store.writes().is_empty(), "{:?}", store.calls);
        assert!(store.overrides.contains_key("other.exe"));
    }

    #[test]
    fn powercfg_gets_separate_arguments_and_no_shell() {
        assert_eq!(
            powercfg_arguments("sucrose.exe", Some(REQUESTS)),
            ["/requestsoverride", "PROCESS", "sucrose.exe", "DISPLAY", "SYSTEM"]
        );
        assert_eq!(
            powercfg_arguments("msedgewebview2.exe", None),
            ["/requestsoverride", "PROCESS", "msedgewebview2.exe"]
        );
    }

    #[test]
    fn the_names_are_the_two_the_legacy_command_mapped() {
        assert_eq!(OVERRIDE_PROCESSES, ["sucrose.exe", "msedgewebview2.exe"]);
        assert_eq!(REQUESTS, "DISPLAY SYSTEM");
        assert_eq!(RECORD_KEY, r"Software\Sucrose\PowerOverride");
    }
}

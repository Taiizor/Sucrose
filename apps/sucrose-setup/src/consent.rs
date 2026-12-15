//! The consent answer of the installer (SVC-05, SVC-06, D-42).
//!
//! The setup window asks once whether error reports and usage statistics may be sent (05-88) and stores the answer here, before
//! the first start of the service: `General.ConsentAnswered` becomes `true` with the chosen `General.ExceptionData` and
//! `General.TelemetryData`, so the Portal does not ask again. The installer is the one writer of `Setting/Sucrose.json` besides the
//! service, it writes only these three keys, and only after every Sucrose process was stopped, so the service is never a concurrent
//! writer (D-032's one exception). A silent install stores nothing: the Portal asks at its first start (D-42).

use std::path::Path;

use sucrose_config::store::{Store, StoreError};

/// What the person chose in the setup window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsentChoice {
    /// Error reports may be written and sent (`General.ExceptionData`).
    pub error_reporting: bool,
    /// Usage statistics may be sent (`General.TelemetryData`).
    pub usage_statistics: bool,
}

/// Why the answer was not stored.
#[derive(Debug, thiserror::Error)]
pub enum ConsentError {
    /// The settings file cannot be opened or written.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The name of the settings folder inside the data folder.
const SETTING_FOLDER: &str = "Setting";

/// Stores `choice` in the settings of the data folder `data_dir` (`<data_dir>\Setting\Sucrose.json`). When no `Sucrose.json` exists
/// yet and `legacy_data_dir` names the C# data folder, its `Setting` files are migrated first, so the answer is added to the person's
/// own settings and the service's own migration at its first start finds the file ready. The caller passes both folders: a test a
/// temp folder, the setup the data folder of the user and of the C# app.
///
/// # Errors
/// [`ConsentError::Store`] when the settings file cannot be opened or written (a file of a newer build is kept as it is).
pub fn store(data_dir: &Path, legacy_data_dir: Option<&Path>, choice: ConsentChoice) -> Result<(), ConsentError> {
    let legacy_setting = legacy_data_dir.map(|legacy| legacy.join(SETTING_FOLDER));
    let legacy = legacy_setting.as_deref().zip(legacy_data_dir);
    let (mut settings, _) = Store::open(&data_dir.join(SETTING_FOLDER), legacy)?;
    settings.update(|settings| {
        settings.general.consent_answered = true;
        settings.general.exception_data = choice.error_reporting;
        settings.general.telemetry_data = choice.usage_statistics;
    })?;
    tracing::info!("setup consent stored");
    Ok(())
}

/// What the window's answer means for the install: `Some(choice)` is stored, and a silent install (`silent`) or a window that was not
/// answered (`picked` is `None`) stores nothing, so the Portal asks at its first start. Returns whether anything was stored.
///
/// # Errors
/// [`ConsentError::Store`] as [`store`].
pub fn store_answer(
    data_dir: &Path,
    legacy_data_dir: Option<&Path>,
    silent: bool,
    picked: Option<ConsentChoice>,
) -> Result<bool, ConsentError> {
    match picked {
        Some(choice) if !silent => store(data_dir, legacy_data_dir, choice).map(|()| true),
        _ => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::*;

    /// A scratch folder below the workspace's `target` that starts empty and is removed on drop; never a path of the real profile.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("target")
                .join("consent-tests")
                .join(format!("{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn read(data: &Path) -> sucrose_config::model::Settings {
        let (store, _) = Store::open(&data.join("Setting"), None).expect("the settings open");
        store.settings().clone()
    }

    #[test]
    fn a_stored_choice_is_what_the_service_reads_as_answered() {
        for (error_reporting, usage_statistics) in [(true, false), (false, true), (true, true), (false, false)] {
            let scratch = Scratch::new("answered");
            let data = scratch.0.join("data");

            store(
                &data,
                None,
                ConsentChoice {
                    error_reporting,
                    usage_statistics,
                },
            )
            .expect("stored");

            // The fields `settle_at_start`, `may_write_reports` and `may_send_statistics` of the service read.
            let settings = read(&data);
            assert!(settings.general.consent_answered);
            assert_eq!(settings.general.exception_data, error_reporting);
            assert_eq!(settings.general.telemetry_data, usage_statistics);
        }
    }

    #[test]
    fn a_classic_settings_folder_is_migrated_before_the_answer_is_stored() {
        let scratch = Scratch::new("classic");
        let data = scratch.0.join("data");
        let legacy = scratch.0.join("legacy");
        fs::create_dir_all(legacy.join("Setting")).expect("a classic folder");
        let classic = r#"{"Properties":{"Culture":"TR","TelemetryData":true,"ExceptionData":true}}"#;
        fs::write(legacy.join("Setting").join("General.json"), classic).expect("a classic file");

        store(
            &data,
            Some(&legacy),
            ConsentChoice {
                error_reporting: false,
                usage_statistics: true,
            },
        )
        .expect("stored");

        let settings = read(&data);
        assert_eq!(
            settings.general.culture.as_deref(),
            Some("TR"),
            "the classic setting is carried over"
        );
        assert!(settings.general.consent_answered);
        assert!(
            !settings.general.exception_data,
            "the answer wins over the classic value"
        );
        assert!(settings.general.telemetry_data);
        assert_eq!(
            fs::read_to_string(legacy.join("Setting").join("General.json")).expect("still there"),
            classic,
            "the classic files are only read"
        );
    }

    #[test]
    fn a_silent_install_stores_nothing() {
        let scratch = Scratch::new("silent");
        let data = scratch.0.join("data");
        let choice = ConsentChoice {
            error_reporting: true,
            usage_statistics: true,
        };

        assert!(
            !store_answer(&data, None, true, Some(choice)).expect("silent"),
            "a silent install stores nothing"
        );
        assert!(
            !store_answer(&data, None, false, None).expect("unanswered"),
            "an unanswered window stores nothing"
        );
        assert!(!data.exists(), "no file or folder was made");

        assert!(store_answer(&data, None, false, Some(choice)).expect("answered"));
        assert!(read(&data).general.consent_answered);
    }
}

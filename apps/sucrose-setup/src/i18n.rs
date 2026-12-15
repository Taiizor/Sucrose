//! Localization of the setup window (D-07, D-015): the OS UI language when it is one of the 25, else English, with no picker.
//!
//! Every user-visible text is a key: `Setup.*` keys of `locales/setup.en.yml` (new in Round E; the other 24 languages come in
//! 05-94..05-97) and the legacy `Undo.*` keys the `setup` target of `cargo xtask localize` imports for the 25 languages. The window
//! holds its language itself ([`Texts`]), so nothing here depends on a process-wide locale and the tests run side by side.

use gpui_kit::{App, base::LayoutDirection};
use sucrose_core::language::{Direction, Language};

/// The `Setup.*` keys the window uses; `setup.en.yml` holds exactly these (test `the_required_keys_are_the_keys_of_the_english_file`).
pub const REQUIRED_KEYS: &[&str] = &[
    "Setup.WindowTitle",
    "Setup.Close",
    "Setup.Stop",
    "Setup.Start.Classic.Title",
    "Setup.Start.Classic.Body",
    "Setup.Start.Classic.Notice",
    "Setup.Start.Classic.Primary",
    "Setup.Start.Older.Title",
    "Setup.Start.Older.Body",
    "Setup.Start.Older.Primary",
    "Setup.Start.Same.Title",
    "Setup.Start.Same.Body",
    "Setup.Start.Same.Primary",
    "Setup.Start.Permission",
    "Setup.Start.RuntimeNotice",
    "Setup.Consent.Title",
    "Setup.Consent.Body",
    "Setup.Consent.ReportData",
    "Setup.Consent.ReportData.Description",
    "Setup.Consent.ReportData.Hint",
    "Setup.Consent.StatisticsData",
    "Setup.Consent.StatisticsData.Description",
    "Setup.Consent.StatisticsData.Hint",
    "Setup.Consent.SearchText",
    "Setup.Consent.Note",
    "Setup.Consent.PolicyTitle",
    "Setup.Consent.Continue",
    "Setup.Progress.Installing",
    "Setup.Progress.Updating",
    "Setup.Progress.Preparing",
    "Setup.Progress.AlmostDone",
    "Setup.Stage.Closing",
    "Setup.Stage.Unpacking",
    "Setup.Stage.Checking",
    "Setup.Stage.ReplacingClassic",
    "Setup.Stage.MovingStartup",
    "Setup.Stage.Shortcuts",
    "Setup.Stage.Finishing",
    "Setup.Stage.Runtime",
    "Setup.Done.Title",
    "Setup.Done.Body",
    "Setup.Done.Warnings",
    "Setup.Done.Start",
    "Setup.Error.Title",
    "Setup.Error.Body",
    "Setup.Error.Detail",
    "Setup.Error.TryAgain",
    "Setup.Error.Copy",
    "Setup.Error.Damaged",
    "Setup.Error.AlreadyRunning",
    "Setup.Error.Incomplete",
    "Setup.Error.Package",
    "Setup.Error.Files",
    "Setup.Error.Processes",
    "Setup.Error.RolledBack",
    "Setup.Error.PermissionRefused",
    "Setup.Error.StartupUnreadable",
    "Setup.Error.RuntimeRefused",
    "Setup.Error.RuntimeFailed",
    "Setup.Uninstall.Title",
    "Setup.Uninstall.ChoiceDelete",
    "Setup.Uninstall.ChoiceKeep",
    "Setup.Uninstall.KeepSettings",
    "Setup.Uninstall.DeleteSettings",
    "Setup.Uninstall.KeepSucrose",
    "Setup.Uninstall.PermissionNote",
    "Setup.Uninstall.Removing",
    "Setup.Uninstall.Removed",
    "Setup.Uninstall.Close",
    "Setup.Uninstall.NotInstalled.Title",
    "Setup.Uninstall.NotInstalled.Body",
    "Setup.Uninstall.Failed.Title",
    "Setup.Uninstall.Failed.Body",
    "Setup.Uninstall.EntryLeft.Title",
    "Setup.Uninstall.EntryLeft.Body",
    "Setup.Uninstall.CopyEntry",
];

/// The start of a left-to-right embedding: a value (a version, a path) keeps its own direction inside a right-to-left sentence.
const LRE: char = '\u{202A}';
/// The end of an embedding.
const PDF: char = '\u{202C}';

/// The language of the OS UI language name `os` (`tr-TR`, `de_DE`): one of the 25, else English.
#[must_use]
pub fn language_for(os: Option<&str>) -> Language {
    Language::effective(None, os).0
}

/// The text of `key` in `locale`; the key itself when no language has it.
#[must_use]
pub fn tr_in(locale: &str, key: &str) -> String {
    rust_i18n::t!(key, locale = locale).into_owned()
}

/// The text of `key` in `locale` with its `%{name}` placeholders filled from `args`; in a right-to-left layout each value is an
/// embedded left-to-right run.
#[must_use]
pub fn tr_with_in(locale: &str, key: &str, args: &[(&str, &str)], rtl: bool) -> String {
    let mut text = tr_in(locale, key);
    for (name, value) in args {
        let value = if rtl {
            format!("{LRE}{value}{PDF}")
        } else {
            (*value).to_owned()
        };
        text = text.replace(&format!("%{{{name}}}"), &value);
    }
    text
}

/// The language of the window: its texts and its layout direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Texts {
    language: Language,
}

impl Texts {
    /// The texts of `language`.
    #[must_use]
    pub const fn new(language: Language) -> Self {
        Self { language }
    }

    /// The language.
    #[must_use]
    pub const fn language(&self) -> Language {
        self.language
    }

    /// Whether the layout is mirrored (Arabic, Hebrew).
    #[must_use]
    pub fn rtl(&self) -> bool {
        self.language.direction() == Direction::Rtl
    }

    /// The text of `key`.
    #[must_use]
    pub fn tr(&self, key: &str) -> String {
        tr_in(self.language.locale(), key)
    }

    /// The text of `key` with its placeholders filled.
    #[must_use]
    pub fn tr_with(&self, key: &str, args: &[(&str, &str)]) -> String {
        tr_with_in(self.language.locale(), key, args, self.rtl())
    }
}

/// The text of `key` in the language set by [`apply_os_language`] (English before that).
#[must_use]
pub fn tr(key: &str) -> String {
    tr_in(&rust_i18n::locale(), key)
}

/// [`tr`] with its placeholders filled.
#[must_use]
pub fn tr_with(key: &str, args: &[(&str, &str)]) -> String {
    let locale = rust_i18n::locale();
    let rtl = Language::from_code(&locale.to_ascii_uppercase()).is_some_and(|language| language.direction().is_rtl());
    tr_with_in(&locale, key, args, rtl)
}

/// Makes the language of the OS UI language name `os` the language of the application: the layout direction of every window (Arabic
/// and Hebrew mirror) and the locale of [`tr`]; returns it.
pub fn apply_os_language(os: Option<String>, cx: &mut App) -> Language {
    let language = language_for(os.as_deref());
    rust_i18n::set_locale(language.locale());
    apply_direction(language, cx);
    tracing::info!(code = language.locale(), direction = ?language.direction(), "setup language applied");
    language
}

/// Sets the layout direction of the windows of `cx` to the one of `language`.
pub fn apply_direction(language: Language, cx: &mut App) {
    match language.direction() {
        Direction::Ltr => LayoutDirection::Ltr,
        Direction::Rtl => LayoutDirection::Rtl,
    }
    .set_global(cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use sucrose_core::language::{ALL, Direction, ENGLISH};

    use super::*;

    fn locales() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")
    }

    #[test]
    fn the_os_language_picks_one_of_25_else_english() {
        assert_eq!(language_for(Some("tr-TR")).code(), "TR");
        assert_eq!(language_for(Some("de_DE")).code(), "DE");
        assert_eq!(language_for(Some("ja")).code(), "JA");
        assert_eq!(language_for(Some("nn-NO")).code(), "NB", "Norwegian maps to Bokmal");
        for rtl in ["ar-SA", "he-IL", "iw"] {
            assert_eq!(language_for(Some(rtl)).direction(), Direction::Rtl, "{rtl}");
        }
        for ltr in ["en-US", "fr-FR", "ru-RU"] {
            assert_eq!(language_for(Some(ltr)).direction(), Direction::Ltr, "{ltr}");
        }
        for none in [None, Some("xx-YY"), Some(""), Some("tlh")] {
            assert_eq!(language_for(none), ENGLISH, "{none:?} is English");
        }
    }

    #[test]
    fn every_required_key_resolves_in_english() {
        for key in REQUIRED_KEYS {
            let text = tr_in("en", key);
            assert!(
                !text.is_empty() && text != *key,
                "{key} has an English text, got {text:?}"
            );
        }
    }

    #[test]
    fn the_required_keys_are_the_keys_of_the_english_file() {
        let text = fs::read_to_string(locales().join("setup.en.yml")).expect("the English file");
        let in_file: BTreeSet<String> = text
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .filter_map(|line| {
                line.strip_prefix('"')
                    .and_then(|rest| rest.split_once("\": "))
                    .map(|(key, _)| key.to_owned())
            })
            .collect();
        let required: BTreeSet<String> = REQUIRED_KEYS.iter().map(|key| (*key).to_owned()).collect();
        assert_eq!(in_file, required, "setup.en.yml and REQUIRED_KEYS list the same keys");
    }

    #[test]
    fn every_language_resolves_the_required_keys() {
        let mut checked = 0;
        for language in ALL {
            // A language without its setup.<xx>.yml is not a failure until its translation plan (05-94..05-97).
            if !locales().join(format!("setup.{}.yml", language.locale())).is_file() {
                continue;
            }
            checked += 1;
            for key in REQUIRED_KEYS {
                let text = tr_in(language.locale(), key);
                assert!(!text.is_empty() && text != *key, "{}: {key} resolves", language.code());
            }
        }
        assert!(checked >= 1, "English has its file");
    }

    #[test]
    fn the_legacy_undo_keys_resolve_in_every_language_that_has_them() {
        // The Undo.* keys come in through the setup localize target (05-88 task 2); the check holds once the files exist.
        for language in ALL {
            if !locales().join(format!("legacy.{}.yml", language.locale())).is_file() {
                continue;
            }
            for key in ["Undo.QuestionTitle", "Undo.QuestionMessage", "Undo.QuestionDescription"] {
                let text = tr_in(language.locale(), key);
                assert!(text != key, "{}: {key}", language.code());
            }
        }
    }

    #[test]
    fn placeholders_are_filled_and_values_are_embedded_in_a_right_to_left_layout() {
        let plain = tr_with_in(
            "en",
            "Setup.Start.Older.Body",
            &[("old", "1.2.3.4"), ("new", "1.2.3.5")],
            false,
        );
        assert_eq!(plain, "Updates Sucrose from 1.2.3.4 to 1.2.3.5.");
        let mirrored = tr_with_in(
            "en",
            "Setup.Start.Older.Body",
            &[("old", "1.2.3.4"), ("new", "1.2.3.5")],
            true,
        );
        assert!(mirrored.contains("\u{202A}1.2.3.4\u{202C}"), "{mirrored:?}");
        assert!(!mirrored.contains("%{"), "{mirrored:?}");
    }
}

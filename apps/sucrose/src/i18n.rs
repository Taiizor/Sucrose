//! The service's own language (UI-06, D-24): the tray menu and the tooltip are labelled from the small locale set in
//! `locales/` (the legacy Launcher texts of the 25 languages and the service's own keys), never from the Portal's strings.
//!
//! The locale of rust-i18n is a process-wide setting, which the parallel tests of this crate would share; a test build
//! keeps it per thread instead, the rest of the module is the same.

use sucrose_config::model::Settings;
use sucrose_core::{
    language::{Direction, Language, Source},
    settings::RuleCondition,
};

/// The language the service labels its texts in now, as its lowercase locale code; English before the first [`apply`].
#[cfg(not(test))]
static APPLIED: std::sync::Mutex<&'static str> = std::sync::Mutex::new("en");

#[cfg(test)]
thread_local! {
    static APPLIED: std::cell::Cell<&'static str> = const { std::cell::Cell::new("en") };
}

/// The locale the texts are looked up in now.
pub fn locale() -> &'static str {
    #[cfg(not(test))]
    {
        *APPLIED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    #[cfg(test)]
    {
        APPLIED.with(std::cell::Cell::get)
    }
}

/// The direction the language applied now is written in: right to left for Arabic and Hebrew (D-23). English before the
/// first [`apply`].
pub fn direction() -> Direction {
    Language::from_code(locale()).map_or(Direction::Ltr, |language| language.direction())
}

/// The language the stored `General.Culture` and the OS UI language lead to, and where it came from (a stored code outside
/// the 25 counts as unset).
pub fn effective(settings: &Settings, os: Option<&str>) -> (Language, Source) {
    Language::effective(settings.general.culture.as_deref(), os)
}

/// Whether the settings and the OS language lead to another language than the one applied now.
pub fn language_changed(settings: &Settings, os: Option<&str>) -> bool {
    effective(settings, os).0.locale() != locale()
}

/// Makes `language` the language of every text of the service and logs it. `source` says where the choice came from.
pub fn apply(language: Language, source: Source) {
    #[cfg(not(test))]
    {
        *APPLIED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = language.locale();
    }
    #[cfg(test)]
    APPLIED.with(|applied| applied.set(language.locale()));
    tracing::info!(code = language.locale(), source = %source, "service language applied");
}

/// The text of `key` in the language applied now; a key the language has no text for reads in English.
pub fn tr(key: &str) -> String {
    text(key, locale())
}

/// The text of `key` in `locale`, with the English text standing in for a missing one.
fn text(key: &str, locale: &str) -> String {
    rust_i18n::t!(key, locale = locale).into_owned()
}

/// The text of `key` with each `%{name}` filled from `values`.
pub fn tr_with(key: &str, values: &[(&str, &str)]) -> String {
    fill(tr(key), values)
}

/// `template` with each `%{name}` replaced by its value; a name without a value stays as written.
fn fill(template: String, values: &[(&str, &str)]) -> String {
    values.iter().fold(template, |text, (name, value)| {
        text.replace(&format!("%{{{name}}}"), value)
    })
}

/// The key of the name of `condition`, the rule the tray tooltip names while it holds the wallpaper. The English text of
/// the key is the condition's legacy row title.
pub fn condition_key(condition: RuleCondition) -> &'static str {
    match condition {
        RuleCondition::Lock => "Service.Condition.Lock",
        RuleCondition::Focus => "Service.Condition.Focus",
        RuleCondition::Sleep => "Service.Condition.Sleep",
        RuleCondition::Memory => "Service.Condition.Memory",
        RuleCondition::Remote => "Service.Condition.Remote",
        RuleCondition::Battery => "Service.Condition.Battery",
        RuleCondition::Console => "Service.Condition.Console",
        RuleCondition::Graphic => "Service.Condition.Graphic",
        RuleCondition::Network => "Service.Condition.Network",
        RuleCondition::Session => "Service.Condition.Session",
        RuleCondition::Virtual => "Service.Condition.Virtual",
        RuleCondition::Processor => "Service.Condition.Processor",
        RuleCondition::FullScreen => "Service.Condition.FullScreen",
        RuleCondition::ScreenSaver => "Service.Condition.ScreenSaver",
        RuleCondition::BatterySaver => "Service.Condition.BatterySaver",
    }
}

/// The English text of `key`, for a test that must not depend on the language another test applied.
#[cfg(test)]
pub fn english(key: &str) -> String {
    text(key, sucrose_core::language::ENGLISH.locale())
}

#[cfg(test)]
mod tests {
    use sucrose_core::language::{ALL, ENGLISH};

    use super::*;

    /// Every key the service asks for, so a language file that lost one is caught.
    const KEYS: &[&str] = &[
        "Launcher.OpenText",
        "Launcher.CloseText",
        "Launcher.ExitText",
        "Launcher.TrayText",
        "Launcher.WallCloseText",
        "Launcher.WallReloadText",
        "Launcher.WallChangeText",
        "Launcher.WallOpenText",
        "Launcher.SettingText",
        "Launcher.ReportText",
        "Launcher.CreateLogText",
        "Launcher.OpenReportText",
        "Launcher.SaveDialogTitle",
        "Launcher.SaveDialogFilter",
        "Launcher.PausedText",
        "Launcher.ClosedText",
        "Launcher.WallCloseAll",
        "Launcher.WallReloadAll",
        "Launcher.WallCustomizeText",
        "Launcher.CustomizeMonitor",
        "Service.Tooltip.Playing",
        "Service.Tooltip.NoWallpaper",
        "Service.Tooltip.Failed",
        "Service.Tooltip.RendererStopped",
        "Service.Tooltip.Fallback",
        "Service.Tooltip.Rule",
        "Service.Tooltip.OpenFailed",
        "Portal.TrayIcon.ServiceNotice",
        "Portal.TrayIcon.RendererNotice",
        "Service.Reason.NoMonitor",
        "Service.Reason.NothingPlaced",
        "Service.Reason.WallpaperRemoved",
        "Service.Reason.WallpaperClosed",
        "Service.Reason.NoRendererStarted",
        "Service.Hint.CheckTheLog",
        "Service.Engine.BuiltInGif",
        "Service.Engine.BuiltInVideo",
        "Service.Engine.AppEmbedder",
    ];

    #[test]
    fn english_is_the_language_before_one_is_applied() {
        assert_eq!(locale(), "en");
        assert_eq!(tr("Launcher.OpenText"), "Open Sucrose");
    }

    #[test]
    fn applying_a_language_changes_every_text_of_this_thread() {
        // English again when the test ends, even by a panic: a single-threaded run shares the thread between tests.
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                apply(ENGLISH, Source::Default);
            }
        }
        let _restore = Restore;
        let turkish = Language::from_code("TR").expect("Turkish is one of the 25");
        apply(turkish, Source::Settings);
        assert_eq!(locale(), "tr");
        assert_ne!(tr("Launcher.OpenText"), english("Launcher.OpenText"));
        apply(ENGLISH, Source::Default);
        assert_eq!(tr("Launcher.OpenText"), "Open Sucrose");
    }

    #[test]
    fn the_direction_follows_the_applied_language_and_only_arabic_and_hebrew_are_right_to_left() {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                apply(ENGLISH, Source::Default);
            }
        }
        let _restore = Restore;
        assert_eq!(direction(), Direction::Ltr, "English before a language is applied");
        for language in ALL {
            apply(language, Source::Settings);
            let rtl = matches!(language.locale(), "ar" | "he");
            assert_eq!(direction().is_rtl(), rtl, "{}", language.locale());
        }
    }

    #[test]
    fn the_monitor_entry_of_the_customize_submenu_fills_its_number_and_title() {
        assert_eq!(
            tr_with("Launcher.CustomizeMonitor", &[("number", "2"), ("title", "Rain")]),
            "Monitor 2: Rain"
        );
    }

    #[test]
    fn every_language_resolves_every_key_the_service_uses() {
        for language in ALL {
            for key in KEYS {
                let found = text(key, language.locale());
                assert!(
                    !found.is_empty() && found != *key,
                    "{} has no text for {key}",
                    language.locale()
                );
            }
        }
    }

    #[test]
    fn every_rule_condition_has_a_key_whose_english_text_is_its_title() {
        let mut keys = std::collections::BTreeSet::new();
        for condition in RuleCondition::ORDER {
            let key = condition_key(condition);
            assert!(key.starts_with("Service.Condition."), "{key}");
            assert!(keys.insert(key), "{key} names two conditions");
            assert_eq!(english(key), condition.title(), "{key}");
            for language in ALL {
                let found = text(key, language.locale());
                assert!(
                    !found.is_empty() && found != key,
                    "{} has no text for {key}",
                    language.locale()
                );
            }
        }
        assert_eq!(keys.len(), 15);
    }

    #[test]
    fn a_key_reads_in_english_in_a_language_without_a_rust_only_file_and_in_its_own_text_in_one_with_it() {
        // D-22: English is the fallback of a missing key only. A language whose `service.<xx>.yml` exists (05-14 to
        // 05-17 write them) has a text of its own for every key; one without the file reads the English text.
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        for language in ALL {
            let locale = language.locale();
            let own = locale != "en" && folder.join(format!("service.{locale}.yml")).is_file();
            let found = text("Launcher.WallCloseAll", locale);
            if own {
                assert!(
                    !found.is_empty() && found != "Close All Wallpapers",
                    "{locale}: {found}"
                );
            } else {
                assert_eq!(found, "Close All Wallpapers", "{locale}");
            }
        }
    }

    #[test]
    fn the_hebrew_items_for_every_wallpaper_keep_the_verb_of_the_items_for_one() {
        // With more than one monitor running a wallpaper the tray shows these keys in place of Launcher.WallCloseText and
        // Launcher.WallReloadText (tray_menu.rs), so the same item must not change its verb with the monitor count. The
        // Hebrew items lead with their verb.
        let verb = |key: &str| text(key, "he").split_whitespace().next().map(str::to_owned);
        assert_eq!(verb("Launcher.WallCloseAll"), verb("Launcher.WallCloseText"));
        assert_eq!(verb("Launcher.WallReloadAll"), verb("Launcher.WallReloadText"));
    }

    #[test]
    fn the_norwegian_service_texts_name_a_wallpaper_with_the_noun_of_the_legacy_tray_items() {
        // The legacy tray items say "Bakgrunn" (launcher.nb.yml), and with more than one monitor the items for every
        // wallpaper take the place of two of them (tray_menu.rs), so the service texts use that noun and not the Portal's
        // "bakgrunnsbilde", as the German service texts keep the "Hintergrund" of their tray items (05-14).
        let noun = text("Launcher.WallCloseText", "nb")
            .split_whitespace()
            .last()
            .map(str::to_lowercase);
        assert_eq!(noun.as_deref(), Some("bakgrunn"));
        for key in KEYS {
            let found = text(key, "nb").to_lowercase();
            assert!(!found.contains("bakgrunnsbild"), "nb {key}: {found}");
        }
        for key in ["Launcher.WallCloseAll", "Launcher.WallReloadAll"] {
            let found = text(key, "nb").to_lowercase();
            assert!(found.contains("bakgrunner"), "nb {key}: {found}");
        }
    }

    #[test]
    fn placeholders_are_filled_by_name_and_a_missing_value_stays_visible() {
        assert_eq!(
            fill("%{a} and %{b}".to_owned(), &[("a", "one"), ("b", "two")]),
            "one and two"
        );
        assert_eq!(fill("%{a} and %{b}".to_owned(), &[("a", "one")]), "one and %{b}");
        assert_eq!(
            tr_with("Service.Tooltip.Playing", &[("title", "Theme")]),
            "Sucrose — playing Theme"
        );
    }

    #[test]
    fn the_language_follows_the_stored_code_then_the_os() {
        let mut settings = Settings::default();
        assert_eq!(
            effective(&settings, None).0.locale(),
            "en",
            "no code and no OS language is English"
        );
        settings.general.culture = Some("DE".to_owned());
        assert_eq!(effective(&settings, Some("tr-TR")).0.locale(), "de");
        settings.general.culture = Some("xx".to_owned());
        assert_eq!(
            effective(&settings, Some("tr-TR")).0.locale(),
            "tr",
            "an unknown code counts as unset"
        );
    }

    #[test]
    fn a_stored_code_or_the_os_language_that_differs_from_the_applied_one_is_a_change() {
        let mut settings = Settings::default();
        assert!(
            !language_changed(&settings, None),
            "English is applied and nothing else is asked for"
        );
        assert!(
            language_changed(&settings, Some("tr-TR")),
            "the OS language is another one"
        );
        settings.general.culture = Some("EN".to_owned());
        assert!(
            !language_changed(&settings, Some("tr-TR")),
            "the stored code wins over the OS"
        );
        settings.general.culture = Some("DE".to_owned());
        assert!(language_changed(&settings, None));
    }

    #[test]
    fn the_locales_folder_holds_only_locale_files() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        for entry in std::fs::read_dir(folder).expect("the locales folder exists") {
            let name = entry.expect("an entry").file_name().to_string_lossy().into_owned();
            assert!(
                (name.starts_with("launcher.") || name.starts_with("service.")) && name.ends_with(".yml"),
                "{name} is no locale file"
            );
        }
    }
}

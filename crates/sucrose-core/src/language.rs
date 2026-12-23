//! The UI languages of Sucrose (UI-06): the 25 languages of the legacy app, their own names, the direction of their
//! script and the mapping from an OS language name or a stored code to one of them (D-015, D-41).
//!
//! Pure data and string handling: the OS is asked in `sucrose-platform`, never here.

use std::fmt;

/// The horizontal direction a language is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left (Arabic and Hebrew).
    Rtl,
}

impl Direction {
    /// Whether this is [`Direction::Rtl`].
    #[must_use]
    pub fn is_rtl(self) -> bool {
        self == Self::Rtl
    }
}

/// Where the language in use came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// The language stored in the settings (`General.Culture`).
    Settings,
    /// The OS UI language.
    Os,
    /// Neither applies: English.
    Default,
}

impl fmt::Display for Source {
    /// The lowercase name the logs use: `settings`, `os` or `default`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Settings => "settings",
            Self::Os => "os",
            Self::Default => "default",
        })
    }
}

/// One of the 25 UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Language {
    code: &'static str,
    locale: &'static str,
    name: &'static str,
    direction: Direction,
}

impl Language {
    /// The stored form of the code: two uppercase letters, as the legacy `Setting/Sucrose.json` keeps it.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// The lowercase code, the name of the locale in the locale files.
    #[must_use]
    pub fn locale(&self) -> &'static str {
        self.locale
    }

    /// The language's own name, as the language list shows it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The direction the language is written in.
    #[must_use]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// The language of a stored code: one of the 25 codes, matched ignoring case and surrounding whitespace.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim();
        ALL.iter()
            .find(|language| language.code.eq_ignore_ascii_case(code))
            .copied()
    }

    /// The language of an OS language name in BCP 47 form (`tr-TR`, `zh-Hant-TW`, `pt-BR`, `nb_NO`): only the
    /// primary subtag counts, `no`, `nn` and `nb` are Norwegian (NB), the old `iw` is Hebrew and every Chinese
    /// variant, Traditional ones included, is the one Chinese language of the app (D-41).
    #[must_use]
    pub fn from_os_locale(name: &str) -> Option<Self> {
        let primary = name.trim().split(['-', '_']).next().unwrap_or_default();
        let code = match primary.to_ascii_lowercase().as_str() {
            "no" | "nn" | "nb" => "NB",
            "iw" => "HE",
            "zh" => "ZH",
            _ => primary,
        };
        Self::from_code(code)
    }

    /// The language to use and where it came from: the stored code when it is one of the 25, else the OS language when
    /// it is one of the 25, else English. A code outside the 25 is treated as unset, never as an error.
    #[must_use]
    pub fn effective(stored: Option<&str>, os: Option<&str>) -> (Self, Source) {
        if let Some(language) = stored.and_then(Self::from_code) {
            return (language, Source::Settings);
        }
        if let Some(language) = os.and_then(Self::from_os_locale) {
            return (language, Source::Os);
        }
        (ENGLISH, Source::Default)
    }
}

const fn language(code: &'static str, locale: &'static str, name: &'static str, direction: Direction) -> Language {
    Language {
        code,
        locale,
        name,
        direction,
    }
}

/// English, the fallback of every missing text.
pub const ENGLISH: Language = language("EN", "en", "English", Direction::Ltr);

/// The 25 languages in the order of the legacy language list.
pub const ALL: [Language; 25] = [
    language("AR", "ar", "العربية", Direction::Rtl),
    language("CS", "cs", "Čeština", Direction::Ltr),
    language("DA", "da", "Dansk", Direction::Ltr),
    language("DE", "de", "Deutsch", Direction::Ltr),
    language("EL", "el", "Ελληνική", Direction::Ltr),
    ENGLISH,
    language("ES", "es", "Español", Direction::Ltr),
    language("FR", "fr", "Français", Direction::Ltr),
    language("HE", "he", "עברית", Direction::Rtl),
    language("HI", "hi", "हिन्दी", Direction::Ltr),
    language("ID", "id", "Indonesia", Direction::Ltr),
    language("IT", "it", "Italiano", Direction::Ltr),
    language("JA", "ja", "日本語", Direction::Ltr),
    language("KO", "ko", "한국어", Direction::Ltr),
    language("MS", "ms", "Melayu", Direction::Ltr),
    language("NB", "nb", "Norsk", Direction::Ltr),
    language("NL", "nl", "Nederlands", Direction::Ltr),
    language("PL", "pl", "Polski", Direction::Ltr),
    language("PT", "pt", "Português", Direction::Ltr),
    language("RO", "ro", "Română", Direction::Ltr),
    language("RU", "ru", "Русский", Direction::Ltr),
    language("SV", "sv", "Svenska", Direction::Ltr),
    language("TR", "tr", "Türkçe", Direction::Ltr),
    language("UK", "uk", "Українська", Direction::Ltr),
    language("ZH", "zh", "中文", Direction::Ltr),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The legacy language list, read-only reference (the C# app is not changed).
    const LEGACY_LOCALES: &str = include_str!("../../../src/Library/Sucrose.Resources/Locales/Locale.xaml");

    #[test]
    fn all_holds_the_legacy_codes_in_the_legacy_order() {
        let codes: Vec<&str> = ALL.iter().map(Language::code).collect();
        assert_eq!(
            codes,
            "AR CS DA DE EL EN ES FR HE HI ID IT JA KO MS NB NL PL PT RO RU SV TR UK ZH"
                .split(' ')
                .collect::<Vec<_>>()
        );
        for language in ALL {
            assert_eq!(language.locale(), language.code().to_ascii_lowercase());
        }
    }

    #[test]
    fn the_own_names_equal_the_legacy_names_without_the_version_suffix() {
        for language in ALL {
            let opening = format!("x:Key=\"Locale.{}\">", language.code());
            let start = LEGACY_LOCALES
                .find(&opening)
                .unwrap_or_else(|| panic!("Locale.{} is missing in the legacy list", language.code()))
                + opening.len();
            let end = start
                + LEGACY_LOCALES[start..]
                    .find("</system:String>")
                    .expect("a closed entry");
            let legacy = LEGACY_LOCALES[start..end].trim();
            let name = legacy.rsplit_once(" (v").map_or(legacy, |(name, _)| name);
            assert_eq!(language.name(), name, "{}", language.code());
        }
    }

    #[test]
    fn every_code_round_trips_in_any_case_with_whitespace() {
        for language in ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
            assert_eq!(Language::from_code(language.locale()), Some(language));
            assert_eq!(
                Language::from_code(&format!("  {} \t", language.locale())),
                Some(language)
            );
        }
        assert_eq!(Language::from_code("tR").map(|language| language.code()), Some("TR"));
    }

    #[test]
    fn a_code_outside_the_25_is_not_a_language() {
        for code in ["", "FA", "EN-US", "xx", "T", "TUR"] {
            assert_eq!(Language::from_code(code), None, "{code:?}");
        }
    }

    #[test]
    fn only_arabic_and_hebrew_are_right_to_left() {
        let rtl: Vec<&str> = ALL
            .iter()
            .filter(|language| language.direction().is_rtl())
            .map(Language::code)
            .collect();
        assert_eq!(rtl, ["AR", "HE"]);
        assert!(!Direction::Ltr.is_rtl());
    }

    #[test]
    fn os_names_map_by_their_primary_subtag() {
        let code = |name: &str| Language::from_os_locale(name).map(|language| language.code());
        assert_eq!(code("tr-TR"), Some("TR"));
        assert_eq!(code("pt-BR"), Some("PT"));
        assert_eq!(code("en-US"), Some("EN"));
        assert_eq!(code("de"), Some("DE"));
        assert_eq!(code("ar-SA"), Some("AR"));
        assert_eq!(code("nb_NO"), Some("NB"));
        assert_eq!(code("fr_CA"), Some("FR"));
        assert_eq!(code("TR-tr"), Some("TR"));
    }

    #[test]
    fn norwegian_and_the_old_hebrew_code_map_to_the_app_languages() {
        let code = |name: &str| Language::from_os_locale(name).map(|language| language.code());
        for name in ["no", "no-NO", "nn", "nn-NO", "nb", "nb-NO"] {
            assert_eq!(code(name), Some("NB"), "{name}");
        }
        assert_eq!(code("iw"), Some("HE"));
        assert_eq!(code("iw-IL"), Some("HE"));
    }

    #[test]
    fn every_chinese_variant_is_simplified_chinese() {
        let code = |name: &str| Language::from_os_locale(name).map(|language| language.code());
        // D-41: zh-TW and zh-HK users get the one Chinese language of the app.
        for name in [
            "zh",
            "zh-CN",
            "zh-TW",
            "zh-HK",
            "zh-MO",
            "zh-SG",
            "zh-Hans-CN",
            "zh-Hant-TW",
            "zh_TW",
        ] {
            assert_eq!(code(name), Some("ZH"), "{name}");
        }
    }

    #[test]
    fn every_language_is_found_from_the_form_macos_gives() {
        // One identifier as CFLocaleCopyPreferredLanguages writes it per language, in the order of `ALL`.
        let identifiers = [
            "ar-SA",
            "cs-CZ",
            "da-DK",
            "de-DE",
            "el-GR",
            "en-US",
            "es-ES",
            "fr-FR",
            "he-IL",
            "hi-IN",
            "id-ID",
            "it-IT",
            "ja-JP",
            "ko-KR",
            "ms-MY",
            "nb-NO",
            "nl-NL",
            "pl-PL",
            "pt-BR",
            "ro-RO",
            "ru-RU",
            "sv-SE",
            "tr-TR",
            "uk-UA",
            "zh-Hans-CN",
        ];
        assert_eq!(identifiers.len(), ALL.len(), "a language has no macOS identifier here");
        for (identifier, language) in identifiers.iter().zip(ALL) {
            assert_eq!(Language::from_os_locale(identifier), Some(language), "{identifier}");
        }
        assert_eq!(
            Language::from_os_locale("zh-Hant-TW").map(|language| language.code()),
            Some("ZH")
        );
    }

    #[test]
    fn an_unknown_os_name_is_not_a_language() {
        for name in ["", "xx-YY", "fa-IR", "-", "  "] {
            assert_eq!(Language::from_os_locale(name), None, "{name:?}");
        }
    }

    #[test]
    fn effective_prefers_the_stored_code_then_the_os_then_english() {
        let code = |stored, os| {
            let (language, source) = Language::effective(stored, os);
            (language.code(), source)
        };
        assert_eq!(code(Some("TR"), Some("de-DE")), ("TR", Source::Settings));
        assert_eq!(code(Some("tr"), None), ("TR", Source::Settings));
        assert_eq!(code(None, Some("de-DE")), ("DE", Source::Os));
        assert_eq!(code(None, Some("zh-HK")), ("ZH", Source::Os));
        assert_eq!(code(None, Some("fa-IR")), ("EN", Source::Default));
        assert_eq!(code(None, None), ("EN", Source::Default));
    }

    #[test]
    fn an_unknown_stored_code_falls_to_the_os_then_english() {
        let code = |stored, os| {
            let (language, source) = Language::effective(stored, os);
            (language.code(), source)
        };
        assert_eq!(code(Some("FA"), Some("fr-FR")), ("FR", Source::Os));
        assert_eq!(code(Some("FA"), Some("fa-IR")), ("EN", Source::Default));
        assert_eq!(code(Some(""), None), ("EN", Source::Default));
    }

    #[test]
    fn source_displays_in_lowercase() {
        assert_eq!(Source::Settings.to_string(), "settings");
        assert_eq!(Source::Os.to_string(), "os");
        assert_eq!(Source::Default.to_string(), "default");
    }
}

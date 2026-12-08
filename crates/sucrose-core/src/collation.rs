//! The alphabetical order of a UI language (D-057).
//!
//! The legacy app sorted the store categories and the library titles with the culture comparison of its UI language
//! (.NET `CurrentCulture`, which runs on ICU on Windows 10 1903 and later); this is the same CLDR collation, through
//! ICU4X and its compiled data, so the order is the same on every OS.

use std::cmp::Ordering;

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::LanguageIdentifier;

/// How names compare in one UI language. Build it once for a whole sort, not per comparison.
#[derive(Debug)]
pub struct Collation {
    /// `None` only if the compiled data has no root collation either; then names compare lowercased by code point.
    collator: Option<CollatorBorrowed<'static>>,
}

impl Collation {
    /// The collation of the language `code`: a locale code of the locale files (`tr`), a stored code (`TR`) or a BCP 47
    /// name (`pt-BR`). An empty, malformed or unknown code gets the root collation of CLDR.
    #[must_use]
    pub fn new(code: &str) -> Self {
        let language = code
            .trim()
            .parse::<LanguageIdentifier>()
            .unwrap_or(LanguageIdentifier::UNKNOWN);
        let collator = Collator::try_new(CollatorPreferences::from(&language), CollatorOptions::default())
            .or_else(|_| Collator::try_new(CollatorPreferences::default(), CollatorOptions::default()))
            .ok();
        Self { collator }
    }

    /// The order of `a` and `b` in the language: letters first, then accents, then letter case, so case only decides
    /// between names that are otherwise the same. Names that are equal here keep the order the caller's stable sort
    /// or tie-break gives them.
    #[must_use]
    pub fn compare(&self, a: &str, b: &str) -> Ordering {
        match &self.collator {
            Some(collator) => collator.compare(a, b),
            None => a.to_lowercase().cmp(&b.to_lowercase()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Collation;

    fn sorted(code: &str, names: &[&str]) -> Vec<String> {
        let collation = Collation::new(code);
        let mut names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        names.sort_by(|a, b| collation.compare(a, b));
        names
    }

    #[test]
    fn turkish_puts_c_cedilla_after_c_and_s_cedilla_after_s() {
        // The 05-33 finding: in code point order every name starting with Ç or Ş came after Zaman.
        let names = [
            "Zaman",
            "Tapınak",
            "Şehirler ve Yerler",
            "Süper Kahramanlar",
            "Desenler ve Dokular",
            "Çizgi Romanlar",
            "Cadılar Bayramı",
        ];
        let expected = [
            "Cadılar Bayramı",
            "Çizgi Romanlar",
            "Desenler ve Dokular",
            "Süper Kahramanlar",
            "Şehirler ve Yerler",
            "Tapınak",
            "Zaman",
        ];
        assert_eq!(sorted("tr", &names), expected);
        assert_eq!(
            sorted("TR", &names),
            expected,
            "the stored uppercase code is the same language"
        );
    }

    #[test]
    fn turkish_puts_dotless_i_before_dotted_i() {
        // The Turkish alphabet: ... H, I, İ, J. The root order puts İlham first (İ is I with a dot, l before ş).
        let names = ["Jöle", "İlham", "Işık", "Hayvanlar"];
        assert_eq!(sorted("tr", &names), ["Hayvanlar", "Işık", "İlham", "Jöle"]);
        assert_eq!(sorted("en", &names), ["Hayvanlar", "İlham", "Işık", "Jöle"]);
    }

    #[test]
    fn czech_puts_ch_after_h_and_c_caron_after_c() {
        let names = ["Chrámy", "Čas", "Hudba", "Cesta", "Bard", "Životní Styl", "Zvířata"];
        assert_eq!(
            sorted("cs", &names),
            ["Bard", "Cesta", "Čas", "Hudba", "Chrámy", "Zvířata", "Životní Styl"]
        );
        // Without the Czech tailoring Č and Ž are C and Z with an accent and ch is c followed by h.
        assert_eq!(
            sorted("en", &names),
            ["Bard", "Čas", "Cesta", "Chrámy", "Hudba", "Životní Styl", "Zvířata"]
        );
    }

    #[test]
    fn french_sorts_accented_letters_and_ligatures_with_their_base_letters() {
        let names = [
            "Rétro",
            "Paysage",
            "Œuvres d'Art",
            "Nuages & Cieux",
            "Éducation",
            "Enfants & Dessin Animé",
            "Dynamique",
        ];
        assert_eq!(
            sorted("fr", &names),
            [
                "Dynamique",
                "Éducation",
                "Enfants & Dessin Animé",
                "Nuages & Cieux",
                "Œuvres d'Art",
                "Paysage",
                "Rétro",
            ]
        );
    }

    #[test]
    fn letter_case_only_breaks_ties_lowercase_first() {
        assert_eq!(sorted("en", &["b", "B", "A", "a"]), ["a", "A", "b", "B"]);
        assert_eq!(sorted("tr", &["Zaman", "anime", "Bard"]), ["anime", "Bard", "Zaman"]);
    }

    #[test]
    fn an_empty_or_unknown_code_uses_the_root_order() {
        let names = ["Zebra", "Çay", "cat", "apple"];
        for code in ["", "   ", "xx", "not a language!", "-", "zz-ZZ-garbage-!!"] {
            assert_eq!(sorted(code, &names), ["apple", "cat", "Çay", "Zebra"], "code {code:?}");
        }
    }
}

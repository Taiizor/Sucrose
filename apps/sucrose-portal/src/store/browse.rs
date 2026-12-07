//! The rules of the store page that need no window (STOR-03): which categories are listed, which wallpapers a category
//! shows, which of the three non-grid states an index leads to, and which cards a page asks the service for. They follow
//! the legacy `FullStorePage`: a category is listed only when it has wallpapers and, with Unsafe Content off
//! (`StoreAdult`), not all of them are adult; adult wallpapers are shown only with `StoreAdult` on.

use sucrose_ipc::portal::{MAX_STORE_NAME, StoreCardRef};
use sucrose_store::{CategoryEntry, StoreIndex, WallpaperEntry};

/// The categories the sidebar lists, in the order of the index: those with wallpapers and, with `adult` off, at least one
/// wallpaper that is not adult.
pub fn visible_categories(index: &StoreIndex, adult: bool) -> Vec<&CategoryEntry> {
    index
        .categories
        .iter()
        .filter(|category| {
            !category.wallpapers.is_empty() && (adult || category.wallpapers.iter().any(|wallpaper| !wallpaper.adult))
        })
        .collect()
}

/// The wallpapers the grid shows with their category key, in the order of the index: every category for `None`, else the
/// one named; adult wallpapers only with `adult` on.
pub fn visible_wallpapers<'a>(
    index: &'a StoreIndex,
    category: Option<&str>,
    adult: bool,
) -> Vec<(&'a str, &'a WallpaperEntry)> {
    index
        .categories
        .iter()
        .filter(|entry| category.is_none_or(|key| entry.key == key))
        .flat_map(|entry| {
            entry
                .wallpapers
                .iter()
                .filter(move |wallpaper| adult || !wallpaper.adult)
                .map(move |wallpaper| (entry.key.as_str(), wallpaper))
        })
        .collect()
}

/// The words of a search text as the legacy `SearchService` makes them: punctuation removed (`\p{P}`), lowercased, split at
/// spaces, empty words dropped. A word typed twice stays twice, as in the legacy list.
pub fn search_words(text: &str) -> Vec<String> {
    let cleaned: String = text
        .chars()
        .filter(|character| !sucrose_core::library::is_punctuation(*character))
        .collect();
    cleaned
        .to_lowercase()
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// How many of `words` appear in the text a wallpaper is searched by: its `Pattern`, or its lowercased key when it has none.
/// A word counts once when it is contained in at least one space-separated word of that text (the legacy
/// `CountMatchingWords`).
fn match_count(wallpaper: &WallpaperEntry, words: &[String]) -> usize {
    let key;
    let text = match &wallpaper.pattern {
        Some(pattern) => pattern.as_str(),
        None => {
            key = wallpaper.key.to_lowercase();
            key.as_str()
        }
    };
    words
        .iter()
        .filter(|word| text.split(' ').any(|part| part.contains(word.as_str())))
        .count()
}

/// The wallpapers a search lists, best first (the legacy `GetSortedWallpapers`): inside `category` (`None` is every one) and the
/// adult rule, only those with at least one matching word, ordered by the number of matching words, highest first, and by the
/// order of the index among equals. No words list nothing; the caller shows the plain listing for an empty search.
pub fn search<'a>(
    index: &'a StoreIndex,
    words: &[String],
    category: Option<&str>,
    adult: bool,
) -> Vec<(&'a str, &'a WallpaperEntry)> {
    let mut hits: Vec<(usize, &'a str, &'a WallpaperEntry)> = visible_wallpapers(index, category, adult)
        .into_iter()
        .filter_map(|(category, wallpaper)| {
            let matched = match_count(wallpaper, words);
            (matched > 0).then_some((matched, category, wallpaper))
        })
        .collect();
    // `sort_by_key` is stable: equal counts keep the order of the index.
    hits.sort_by_key(|hit| std::cmp::Reverse(hit.0));
    hits.into_iter()
        .map(|(_, category, wallpaper)| (category, wallpaper))
        .collect()
}

/// The wallpaper `key` of the category `category`, when the index has it.
pub fn find<'a>(index: &'a StoreIndex, category: &str, key: &str) -> Option<(&'a str, &'a WallpaperEntry)> {
    let entry = index.categories.iter().find(|entry| entry.key == category)?;
    let wallpaper = entry.wallpapers.iter().find(|wallpaper| wallpaper.key == key)?;
    Some((entry.key.as_str(), wallpaper))
}

/// What the area shows for a parsed index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexState {
    /// The index lists no wallpaper at all (also: no category): the Unknown page.
    Empty,
    /// There are wallpapers but Unsafe Content hides every one of them: the search-empty page.
    AllHidden,
    /// The sidebar and the cards.
    Grid,
}

/// The state `index` leads to with the adult setting `adult`.
pub fn index_state(index: &StoreIndex, adult: bool) -> IndexState {
    if index.categories.iter().all(|category| category.wallpapers.is_empty()) {
        IndexState::Empty
    } else if visible_wallpapers(index, None, adult).is_empty() {
        IndexState::AllHidden
    } else {
        IndexState::Grid
    }
}

/// The category to show: `selected` when the sidebar still lists it, else `None` (All).
pub fn effective_category(index: &StoreIndex, selected: Option<&str>, adult: bool) -> Option<String> {
    let key = selected?;
    visible_categories(index, adult)
        .iter()
        .any(|category| category.key == key)
        .then(|| key.to_owned())
}

/// The key of the locale text that names a category: the legacy `Portal.Category.<key without spaces>`.
pub fn category_text_key(category: &str) -> String {
    format!("Portal.Category.{}", category.replace(' ', ""))
}

/// The card the service is asked for, or `None` when a name is longer than the service accepts (`MAX_STORE_NAME` bytes): such
/// a card is shown as one whose details are missing and nothing is sent for it.
pub fn card_ref(category: &str, wallpaper: &WallpaperEntry) -> Option<StoreCardRef> {
    (category.len() <= MAX_STORE_NAME && wallpaper.key.len() <= MAX_STORE_NAME).then(|| StoreCardRef {
        category: category.to_owned(),
        key: wallpaper.key.clone(),
    })
}

#[cfg(test)]
mod tests {
    use sucrose_ipc::portal::MAX_STORE_NAME;
    use sucrose_store::{CategoryEntry, StoreIndex, WallpaperEntry, parse_index};

    use super::{
        IndexState, card_ref, category_text_key, effective_category, find, index_state, search, search_words,
        visible_categories, visible_wallpapers,
    };

    fn wallpaper(key: &str, adult: bool) -> WallpaperEntry {
        WallpaperEntry {
            key: key.to_owned(),
            size: 1,
            adult,
            live: "preview.gif".to_owned(),
            cover: "thumbnail.jpg".to_owned(),
            source: "src/Any".to_owned(),
            pattern: None,
        }
    }

    fn category(key: &str, wallpapers: Vec<WallpaperEntry>) -> CategoryEntry {
        CategoryEntry {
            key: key.to_owned(),
            wallpapers,
        }
    }

    fn index() -> StoreIndex {
        StoreIndex {
            categories: vec![
                category("Sky", vec![wallpaper("a", false), wallpaper("b", true)]),
                category("Empty", Vec::new()),
                category("Night Only", vec![wallpaper("c", true), wallpaper("d", true)]),
                category("Anime", vec![wallpaper("e", false)]),
            ],
        }
    }

    fn keys(list: &[&CategoryEntry]) -> Vec<String> {
        list.iter().map(|entry| entry.key.clone()).collect()
    }

    #[test]
    fn store_visible_categories_keep_index_order_and_drop_empty_ones() {
        assert_eq!(
            keys(&visible_categories(&index(), true)),
            ["Sky", "Night Only", "Anime"],
            "a category without wallpapers is not listed"
        );
    }

    #[test]
    fn store_visible_categories_drop_the_ones_made_only_of_adult_wallpapers_when_adult_is_off() {
        assert_eq!(keys(&visible_categories(&index(), false)), ["Sky", "Anime"]);
    }

    #[test]
    fn store_visible_wallpapers_walk_every_category_in_index_order() {
        let index = index();
        let all: Vec<(&str, &str)> = visible_wallpapers(&index, None, true)
            .into_iter()
            .map(|(category, wallpaper)| (category, wallpaper.key.as_str()))
            .collect();
        assert_eq!(
            all,
            [
                ("Sky", "a"),
                ("Sky", "b"),
                ("Night Only", "c"),
                ("Night Only", "d"),
                ("Anime", "e")
            ]
        );
    }

    #[test]
    fn store_visible_wallpapers_of_a_category_are_only_that_category() {
        let index = index();
        let sky: Vec<&str> = visible_wallpapers(&index, Some("Sky"), true)
            .into_iter()
            .map(|(_, wallpaper)| wallpaper.key.as_str())
            .collect();
        assert_eq!(sky, ["a", "b"]);
        assert!(visible_wallpapers(&index, Some("Nowhere"), true).is_empty());
    }

    #[test]
    fn store_visible_wallpapers_show_adult_ones_only_with_adult_on() {
        let index = index();
        let keys = |adult| -> Vec<String> {
            visible_wallpapers(&index, None, adult)
                .into_iter()
                .map(|(_, wallpaper)| wallpaper.key.clone())
                .collect()
        };
        assert_eq!(keys(false), ["a", "e"]);
        assert_eq!(keys(true).len(), 5);
        assert!(visible_wallpapers(&index, Some("Night Only"), false).is_empty());
    }

    #[test]
    fn store_index_state_tells_empty_from_all_hidden_from_grid() {
        assert_eq!(
            index_state(&StoreIndex { categories: Vec::new() }, true),
            IndexState::Empty
        );
        assert_eq!(
            index_state(
                &StoreIndex {
                    categories: vec![category("Sky", Vec::new())]
                },
                true
            ),
            IndexState::Empty,
            "categories without wallpapers are an empty store"
        );
        let adult_only = StoreIndex {
            categories: vec![category("Night", vec![wallpaper("c", true)])],
        };
        assert_eq!(index_state(&adult_only, false), IndexState::AllHidden);
        assert_eq!(index_state(&adult_only, true), IndexState::Grid);
        assert_eq!(index_state(&index(), false), IndexState::Grid);
    }

    #[test]
    fn store_a_selected_category_that_is_no_longer_listed_falls_back_to_all() {
        let index = index();
        assert_eq!(effective_category(&index, Some("Sky"), false).as_deref(), Some("Sky"));
        assert_eq!(
            effective_category(&index, Some("Night Only"), true).as_deref(),
            Some("Night Only")
        );
        assert_eq!(effective_category(&index, Some("Night Only"), false), None);
        assert_eq!(effective_category(&index, Some("Nowhere"), true), None);
        assert_eq!(effective_category(&index, None, true), None);
    }

    #[test]
    fn store_category_names_are_looked_up_without_spaces() {
        assert_eq!(category_text_key("Line Art"), "Portal.Category.LineArt");
        assert_eq!(category_text_key("Anime"), "Portal.Category.Anime");
    }

    #[test]
    fn store_a_card_with_a_name_the_service_refuses_is_not_asked_for() {
        let ok = wallpaper("Key", false);
        let card = card_ref("Sky", &ok).expect("a short name");
        assert_eq!((card.category.as_str(), card.key.as_str()), ("Sky", "Key"));
        let long = wallpaper(&"k".repeat(MAX_STORE_NAME + 1), false);
        assert!(card_ref("Sky", &long).is_none());
        assert!(card_ref(&"c".repeat(MAX_STORE_NAME + 1), &ok).is_none());
        let edge = wallpaper(&"k".repeat(MAX_STORE_NAME), false);
        assert!(card_ref(&"c".repeat(MAX_STORE_NAME), &edge).is_some());
    }

    fn patterned(key: &str, adult: bool, pattern: Option<&str>) -> WallpaperEntry {
        WallpaperEntry {
            pattern: pattern.map(str::to_owned),
            ..wallpaper(key, adult)
        }
    }

    fn found(list: &[(&str, &WallpaperEntry)]) -> Vec<String> {
        list.iter()
            .map(|(category, wallpaper)| format!("{category}/{}", wallpaper.key))
            .collect()
    }

    #[test]
    fn store_search_words_split_at_spaces_drop_punctuation_and_empty_words() {
        assert_eq!(search_words("  Rain,  Forest!! night "), ["rain", "forest", "night"]);
        assert!(search_words("   ").is_empty());
        assert!(search_words("?!.,").is_empty(), "only punctuation leaves no word");
        assert_eq!(
            search_words("a a"),
            ["a", "a"],
            "a word typed twice stays twice, as in the legacy list"
        );
        assert_eq!(search_words("sky-1"), ["sky1"]);
    }

    #[test]
    fn store_search_scores_the_words_a_pattern_contains_and_falls_back_to_the_key() {
        let index = StoreIndex {
            categories: vec![category(
                "Sky",
                vec![
                    patterned("One", false, Some("rain forest night")),
                    patterned("Night Sky-1", false, None),
                    patterned("Other", false, Some("sunny beach")),
                ],
            )],
        };
        let words = search_words("rain night");
        // The first has both words, the second only "night" from its lowercased key, the third none.
        assert_eq!(
            found(&search(&index, &words, None, true)),
            ["Sky/One", "Sky/Night Sky-1"]
        );
        // A word is matched inside a word of the text, not only as a whole word.
        assert_eq!(found(&search(&index, &search_words("fore"), None, true)), ["Sky/One"]);
        assert!(search(&index, &search_words("zzz"), None, true).is_empty());
        assert!(search(&index, &[], None, true).is_empty(), "no words list nothing");
    }

    #[test]
    fn store_search_orders_by_score_then_index_and_applies_the_category_and_adult_rules() {
        let index = StoreIndex {
            categories: vec![
                category(
                    "A",
                    vec![
                        patterned("a1", false, Some("tree")),
                        patterned("a2", false, Some("tree lake")),
                        patterned("a3", true, Some("tree lake")),
                    ],
                ),
                category(
                    "B",
                    vec![
                        patterned("b1", false, Some("lake")),
                        patterned("b2", false, Some("tree lake")),
                    ],
                ),
            ],
        };
        let words = search_words("tree lake");
        assert_eq!(
            found(&search(&index, &words, None, true)),
            ["A/a2", "A/a3", "B/b2", "A/a1", "B/b1"],
            "two words first, in index order, then one word"
        );
        assert_eq!(
            found(&search(&index, &words, None, false)),
            ["A/a2", "B/b2", "A/a1", "B/b1"]
        );
        assert_eq!(found(&search(&index, &words, Some("B"), true)), ["B/b2", "B/b1"]);
        assert_eq!(
            found(&search(&index, &words, None, true)),
            found(&search(&index, &words, None, true)),
            "the same query on the same index gives the same cards in the same order"
        );
    }

    #[test]
    fn store_find_names_the_wallpaper_of_a_category() {
        let index = index();
        assert_eq!(found(&[find(&index, "Anime", "e").expect("listed")]), ["Anime/e"]);
        assert!(find(&index, "Anime", "a").is_none());
        assert!(find(&index, "Nowhere", "a").is_none());
    }

    #[test]
    fn store_the_fixture_of_the_reads_parses_into_categories_with_wallpapers() {
        let text = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../crates/sucrose-store/tests/fixtures/Pattern.json"),
        )
        .expect("the fixture of the store crate");
        let index = parse_index(&text).expect("a valid index");
        assert!(!visible_categories(&index, true).is_empty());
        assert_eq!(index_state(&index, true), IndexState::Grid);
    }
}

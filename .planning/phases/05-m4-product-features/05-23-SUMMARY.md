---
phase: 05-m4-product-features
plan: 23
subsystem: store
tags: [stor-02, stor-03, ui-06, store-page, portal, gpui, sidebar, pagination, rtl, locale]
requires:
  - phase: 05-m4-product-features
    provides: "05-22 sucrose-store (parse_index, read_index, CacheLayout), PORTAL_PROTOCOL_VERSION 15 with StoreRefresh, StoreCards, StoreIndex, StoreCard; 05-21 gpui-kit 0.13 (D-056)"
provides:
  - "The Store tab in the header and the store page of the Portal (apps/sucrose-portal/src/store/): sidebar, card grid with paging, Broken, Unknown, search-empty and skeleton states"
  - "PortalSettings.store_adult and store_pagination (appended, defaults true and 30)"
  - "The legacy store prefixes (StorePage, FullStorePage, BrokenStorePage, UnknownStorePage, SearchStorePage, StoreCard, Category) imported for 25 languages; the English Round B store keys in sucrose.en.yml and REQUIRED_KEYS"
affects: [05-24, 05-25, 05-26, 05-29, 05-31, 05-32, 05-33]
plan_head_before: d942b68dc6a26af12fcdbd87c5510e9402a2b28b
plan_head_after: af9e2fff45940638adfaf3db30dbc318cb239ad6
tech-stack:
  added: []
  patterns: ["a page that holds one parsed index and one page of card details, covers through the library's ThumbCache drained and released from the atlas on every page, category and leave", "card parts shared with the library through library::card::{cover_layer, title_strip}"]
key-files:
  created:
    - apps/sucrose-portal/src/store/mod.rs
    - apps/sucrose-portal/src/store/browse.rs
    - apps/sucrose-portal/src/store/card.rs
    - apps/sucrose-portal/src/store/sidebar.rs
  modified:
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/library/grid.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/library/pagination.rs
    - apps/sucrose-portal/src/library/thumbs.rs
    - apps/sucrose-portal/Cargo.toml
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - apps/sucrose/src/settings_host.rs
    - crates/sucrose-ipc/src/portal.rs
    - xtask/src/localize.rs
    - Cargo.lock
    - docs/FEATURES.md
    - docs/GPUI.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "No new decision id: D-37 (stage), D-023 and the planner confirmation that the Portal reads the cache and makes no request are applied as written; D-057 stays free"
  - "The sidebar sorts by the localized name compared without regard to letter case (flagged assumption of the plan); no language was compared against the .NET order here"
  - "A hidden store page draws nothing and requests nothing; its parsed index stays, its covers do not"
requirements-completed: []
duration: 28 min
completed: 2026-12-07
status: complete
actuals:
  tokens: 40000
  tasks: 2
  commits: 2
coverage:
  - id: D1
    description: "The header's Store tab shows the store page and sends one StoreRefresh; the store page has no search box and no Display Preferences"
    requirement: STOR-02
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/app.rs#store_tab_opens_the_store_and_asks_for_the_index"
        status: pass
    human_judgment: false
  - id: D2
    description: "The index file the service named is parsed on the background executor; the sidebar lists All first, then the categories by localized name; a category with no wallpaper, or only adult ones with Unsafe Content off, is not listed; adult wallpapers show only with it on"
    requirement: STOR-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/store/browse.rs (store_visible_*), store/sidebar.rs (store_sidebar_*)"
        status: pass
      - kind: integration
        ref: "apps/sucrose-portal/src/store/mod.rs#store_page_lists_all_first_then_categories_by_name, store_adult_off_hides_adult_cards_and_categories_made_only_of_them"
        status: pass
    human_judgment: false
  - id: D3
    description: "The page asks the service for the cards of the shown page only, in one StoreCards request; a page, a category or a settings change asks for its own cards"
    requirement: STOR-03
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/store/mod.rs#store_cards_request_only_the_page_shown, store_an_answer_for_a_card_of_an_earlier_page_is_ignored"
        status: pass
    human_judgment: false
  - id: D4
    description: "A ready card shows its cover and its title and description (through own_direction); a card the service answered not ready shows the destructive ring and the TriangleAlert glyph with the details-missing tooltip"
    requirement: STOR-02
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/store/mod.rs#store_card_without_details_shows_the_ring, store_details_come_from_the_info_file_and_the_cover_of_the_card_folder"
        status: pass
    human_judgment: true
    rationale: "The tests prove the ring and glyph exist and which card has them; how the ring, the strip and the cover look on a real desktop is the maintainer's eye check of 05-33"
  - id: D5
    description: "Bounded memory: one parsed index replaced by a refresh, covers through the 64 image and 48 MiB cache, released from the atlas on a page change, a category change and leaving the page"
    requirement: STOR-02
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/store/mod.rs#store_covers_leave_the_atlas_when_the_page_changes (fails when the release is removed: checked by removing it once)"
        status: pass
    human_judgment: true
    rationale: "The atlas test proves the release; the Portal's real memory over repeated browsing is 05-33's M1 measurement"
  - id: D6
    description: "Broken, Unknown, search-empty and skeleton states; a reload keeps the previous grid until the new index arrives"
    requirement: STOR-02
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/store/mod.rs#store_page_shows_broken_and_unknown_with_reload_store, store_empty_index_is_unknown_and_all_adult_hidden_is_search_empty, store_page_keeps_the_grid_while_it_reloads, store_a_broken_answer_drops_the_index_and_its_sidebar"
        status: pass
    human_judgment: false
  - id: D7
    description: "The store page mirrors in Arabic and Hebrew (sidebar at the start edge, its 3 px indicator at the row's start edge) and the sidebar collapses to 56 px icons below a 1000 px window"
    requirement: UI-06
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/store/mod.rs#store_rtl_puts_the_sidebar_at_the_start_edge, store_sidebar_collapses_to_icons_below_one_thousand_pixels; theme.rs#no_physical_edges_outside_the_allow_list"
        status: pass
    human_judgment: true
    rationale: "Bounds are proven in the test window; two grid columns at 900 px and the look in Arabic and Hebrew are checked by eye in 05-33"
  - id: D8
    description: "The legacy store strings are imported for 25 languages and the English Round B store keys are in sucrose.en.yml and REQUIRED_KEYS"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "xtask localize tests (33), sucrose-portal i18n tests, cargo -q xtask localize --check (the only reports are the awaited translations)"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 23: The Store page in the Portal Summary

**The Portal's Store tab: a category sidebar (All, then localized names with Lucide icons, collapsing to icons below 1000 px) and a paged card grid read from the cache the service fills, with Broken, Unknown, search-empty and skeleton states, covers released from the GPUI atlas on every page change, and the legacy store strings in 25 languages.**

## Performance

- **Duration:** 28 min
- **Started:** 2026-12-07T17:17:00Z
- **Completed:** 2026-12-07T17:45:00Z
- **Tasks:** 2
- **Files modified:** 48 (26 of them the regenerated legacy locale files and Cargo.lock)

## Accomplishments

- The header has a Store tab after Library (`MenuStore`, tooltip `MenuStoreTip`; `MenuLibraryTip` on the Library tab). The Library and Store tabs are one `TabBar`; on the store page the search box and Display Preferences are not drawn. `PortalApp` has `TopPage { Library, Store }`, routes `StoreIndex` and `StoreCard` (05-22's placeholder arm is replaced) and the settings to the new `StoreView`.
- `StoreView`: choosing the tab sends `StoreRefresh`; the index file the service names is read with `sucrose_store::read_index` on the background executor; the sidebar and a page of `StorePagination` cards show; each page sends one `StoreCards` request with its own cards only; each answer reads the card's `SucroseInfo.json` (1 MiB cap, title cut to 200 and description to 500 characters) on the background executor; covers are decoded at card size through the library's decode queue and `ThumbCache` for the rows in view and one row ahead.
- Memory: one parsed index (replaced by a refresh), a page of small card records, covers within the library cache caps; `ThumbCache::drain` plus `atlas::release_images` on every page change, category change, reload and leave; a cover that finishes decoding for a page that is gone is released and never cached. The atlas test fails when the release is removed (checked once).
- States: first load shows a skeleton sidebar and a columns x 3 skeleton grid; a reload keeps the grid; Broken (WifiOff) and Unknown (CircleAlert) show the legacy titles, the reworded bodies and Reload Store; an index with no wallpaper is Unknown; all wallpapers hidden by Unsafe Content is the search-empty page.
- The store card reuses the library card's cover layer and title strip (now `pub(crate)`): the cover, the strip with one line each of title and description and a tooltip, no Selected pill and no monitor badges; a card the service could not load has a 2 px destructive ring and the TriangleAlert glyph in the install circle.
- The sidebar rows are 40 px with the 3 px accent indicator at the start edge, the end-edge border and the 55 % secondary surface through `theme::row` and `Mirror`; the no-physical-edges scan passes for the new files.
- Locales: the seven store prefixes are imported (`cargo xtask localize`, all 25 `legacy.*.yml`); `Portal.BrokenStorePage.DescriptionText` and `Portal.UnknownStorePage.DescriptionText` moved to `REPLACED_KEYS` and `sucrose.en.yml` (the reload sentence); the Rust-only keys `Portal.StorePage.{Reload,Categories,Install,Installing,Added,Failed,DetailsMissing,OfflineToast,InstallFailedToast,SaveFailedToast,Installed,InstalledStarted}` are in `sucrose.en.yml` and `REQUIRED_KEYS`.

## Task Commits

1. **Task 1 (tracer): the Store tab shows the store's categories and cards** - `333582d6` (feat)
2. **Task 2: the English strings, the reload sentence and the docs** - `af9e2fff` (feat)

**Plan metadata:** the docs commit that follows this SUMMARY.

_The tracer feedback gate: the Task 1 verify (localize check, the localize, store, settings_host and sucrose-ipc test runs) was run end to end after the commit and passed; the run was not human-gated, so expansion went on (Tracer verified end-to-end)._

## Files Created/Modified

- `apps/sucrose-portal/src/store/mod.rs` - `StoreView`: phases, parse and card tasks, covers, render, 15 tests (12 on a test window)
- `apps/sucrose-portal/src/store/browse.rs` - `visible_categories`, `visible_wallpapers`, `index_state`, `effective_category`, `card_ref`
- `apps/sucrose-portal/src/store/card.rs` - `StoreCardData`, `Body`, `Text`, `render_store_card`
- `apps/sucrose-portal/src/store/sidebar.rs` - the rows, the legacy icon map, names, collapse, skeleton
- `apps/sucrose-portal/src/app.rs`, `header.rs`, `main.rs` - `TopPage`, `HeaderPage`, the Store tab, the store entity and its events
- `apps/sucrose-portal/src/library/*` - the parts the store page shares (see Deviations 2)
- `apps/sucrose-portal/src/assets.rs` - the Lucide icons of the sidebar, the Store tab and the states
- `crates/sucrose-ipc/src/portal.rs`, `apps/sucrose/src/settings_host.rs` - `store_adult`, `store_pagination`
- `xtask/src/localize.rs` - the seven prefixes, two replaced keys, the keep_key tests
- `apps/sucrose-portal/locales/*`, `i18n.rs` - the strings
- `docs/FEATURES.md`, `docs/GPUI.md`, `docs/ARCHITECTURE.md` - the store page, the cover rule, the Tab selectors

## Decisions Made

None beyond the plan. The planner confirmation (the Portal reads the cache files and makes no request) is kept: `store/` has no HTTP code and `sucrose-store` is used for `read_index`, `CacheLayout` and `cache::is_plain_name` only.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The two tasks were built together; the commits split by file**
- **Found during:** Task 1 and 2
- **Issue:** the states, the ring, the RTL and atlas tests of Task 2 live in the same files as the tracer (`store/mod.rs`, `card.rs`).
- **Fix:** commit `333582d6` (Task 1) holds the page, its states and all 34 new tests, the IPC fields, the locale import and `REPLACED_KEYS`; commit `af9e2fff` (Task 2) holds the English strings, `REQUIRED_KEYS` and the docs. At `333582d6` alone the store page shows the key text for the English-only strings (their keys are added by `af9e2fff`); the tests were run on the final tree only, not on the tree of each commit.
- **Files modified:** as listed.

**2. [Rule 3 - Blocking] Parts of the library module made reachable for the store page**
- **Issue:** `library::{card, grid, pagination}` were private modules and the grid, the strip and the jump field were typed to `LibraryView`.
- **Fix:** the three modules are `pub(crate)`; `grid::{state, plan, scroll_area, Plan}` and `thumb_for` are `pub(crate)`; `pagination::jump_state` is generic over the view; `render_card`'s cover layer and title strip became `library::card::{cover_layer, title_strip}` (the library card draws the same pixels); `ThumbCache::drain` (and a test-only `values`) added with a test (`thumbs_cache_drain_returns_every_image_and_leaves_the_cache_empty`).
- **Files modified:** apps/sucrose-portal/src/library/{card,grid,mod,pagination,thumbs}.rs

**3. [Rule 3 - Blocking] The committed-locale test tolerates the awaited translations**
- **Issue:** `localize::tests::the_committed_locale_files_have_no_problem` failed as soon as the English Round B keys existed without their 24 translations, which the plan expects until 05-31 and 05-32, and the plan's verify and `cargo xtask ci` run that test.
- **Fix:** a test-only list `AWAITING_TRANSLATION` (`Portal.StorePage.`, `BrokenStorePage.`, `UnknownStorePage.`, `StoreCard.`, `ThemeReport.`) filters exactly the "is missing (a Rust-only language file has every key of the English file)" reports of those keys; `--check` still prints them. 05-31 and 05-32 empty the list.
- **Files modified:** xtask/src/localize.rs

**4. [Plan wording] One file more than the plan lists, and the tab wrapper**
- `store/sidebar.rs` is new (the plan lists `mod.rs`, `card.rs`, `browse.rs`). `header-library-tab` and `header-store-tab` are `debug_selector`s on the `Tab` elements themselves, not on wrappers: a `Tab` wrapped in a `div` leaves its `TabBar`; the old wrapper around the whole bar went. The existing mirror test (`rtl_header_mirrors`) passes unchanged. `MenuLibraryTip` is the Library tab's tooltip (the plan names only the Store tab's).

**5. [Plan wording] Strings not used yet**
- `Portal.StorePage.Categories`, `Install`, `Installing`, `Added`, `Failed` and the toast keys are in the files for 05-24..05-26 as the plan says; no code reads them yet. `Portal.StorePage.Search` is not added (the plan's list leaves it to the search plan).

**Total deviations:** 3 auto-fixed (Rule 3) plus 2 notes. **Impact:** no scope growth beyond the store page; nothing outside the plan's crates was touched except the shared `library` module parts above.

## Issues Encountered

- Clippy flagged two lines in the new code (`clone` on a `Copy` icon, a needless lifetime in a test helper); fixed before the commit.
- The first full run of the Task 1 verify failed on the xtask test described in Deviation 3; nothing else failed.

## What was run and what was only read

Run: `cargo fmt --all`; `cargo xtask ci` (fmt check, clippy over the workspace with `-D warnings`, `cargo test --workspace`): exit 0, 3210 passed, 0 failed, 132 ignored, 82 binaries (the last gate after 05-22 was 3176 passed); the Task 1 and Task 2 verify commands exactly as written in the plan (both exit 0); `cargo -q xtask localize --check` (50 `is current` lines; the only other lines are the awaited translations: 14 keys in each of the 24 Rust-only language files, among them the 2 reworded descriptions); a mutation check of the atlas test (the release removed: the test failed); `cargo build -p sucrose -p sucrose-portal` (debug).

Not run: the Portal with the real service and the real store. The Store tab can only be reached by a click, and this run synthesizes no input and adds no test-only flag, so no capture of the store page was made and no real-store read happened (the live reads are 05-22's ignored tests). The look of the page, the 900 px two-column grid, the Arabic and Hebrew rendering and the Portal's memory over repeated browsing are 05-33's eye checks and M1 measurement. Not compiled here: nothing in this plan is under a non-Windows `cfg`; the new code has no OS-specific part and the Linux and macOS clippy runs are CI's and the orchestrator's Docker check.

## Known Stubs

None. `Portal.StorePage.{Install,Installing,Added,Failed,...}` keys have no reader yet by design (05-24 to 05-26); the install circle of the card shows only the details-missing glyph.

## Threat Flags

None beyond the plan's register: T-05-47 (titles and descriptions through `own_direction`, tooltips keep the plain text, category names from the locale files with the raw key only as the fallback, drawn in its own direction) and T-05-48 (parse, read and decode on the background executor; the info file is read with a 1 MiB cap, the cover name must be a plain file name; the atlas release is tested). No new network or file surface: the Portal reads only files under the `Cache/Store` folder named by `CacheLayout`, whose card folders come from `card_dir`'s validated names.

## Names later plans rely on

- `app.rs`: `TopPage { Library, Store }`, `PortalApp.page`, `PortalApp.store`, `PortalApp::set_page`; `header.rs`: `HeaderPage(TopPage)`, `Header::set_page`; debug selectors `header-library-tab` and `header-store-tab` (on the tabs), `header-search`, `store-sidebar`, `store-content`, `store-category-selected`, `store-indicator`, `store-card-<n>`, `store-card-warning-<n>`, `store-loading`, `store-broken`, `store-unknown`, `store-search-empty`, `store-reload`.
- `store/mod.rs`: `StoreView::{new(link, layout, window, cx), set_shown, set_connected, on_index, on_card, update_settings}`; private `select_category`, `set_page`, `show_page`, `reset_page`, `ask_cards`, `release_covers`, `PageCard { category, key, cover, request, state }`, `CardState { Waiting, Missing, Ready(Details) }` (05-24 search, 05-25 previews and 05-26 install extend these); `INFO_CAP`, `TITLE_CHARS`, `DESCRIPTION_CHARS`; test helpers `store_window`, `write_index`, `write_card`, `Scratch`.
- `store/browse.rs`: `visible_categories(&StoreIndex, adult)`, `visible_wallpapers(&StoreIndex, Option<&str>, adult) -> Vec<(&str, &WallpaperEntry)>`, `index_state`, `IndexState`, `effective_category`, `category_text_key`, `card_ref`. `store/sidebar.rs`: `Item`, `items`, `icon_for`, `category_name`, `collapsed`, `width_for`, `WIDE`, `COLLAPSED`, `COLLAPSE_BELOW`, `SelectHandler`, `render`, `skeleton`. `store/card.rs`: `StoreCardData { index, body, thumb }`, `Body { Waiting, DetailsMissing, Ready(Text) }`, `Text`, `render_store_card`.
- `library`: `card::{Thumb, cover_layer, title_strip, render_skeleton_card}`, `grid::{state, plan, scroll_area, visible_rows, CONTENT_PADDING}`, `pagination::jump_state<V>`, `thumb_for`, `ThumbCache::drain`.
- IPC: `PortalSettings.store_adult`, `PortalSettings.store_pagination` (no `SettingChange` yet: the Personal rows of Round E add them).
- Locales: `PREFIXES` gained the seven store prefixes; `REPLACED_KEYS` gained `Portal.BrokenStorePage.DescriptionText` and `Portal.UnknownStorePage.DescriptionText`; `xtask/src/localize.rs` test constant `AWAITING_TRANSLATION` (05-31 and 05-32 empty it when they translate); the keys listed under Accomplishments.

## Complete rule

`requirements-completed: []`: this plan builds its part and marks nothing; STOR-02, STOR-03 and UI-06 are marked by 05-33 from these tests and its re-run (the eye checks and the M1 memory measurement of the store page are 05-33's).

## Next Phase Readiness

Ready for 05-24 (store search, the sidebar's keyboard, the search box on the store page). Nothing was pushed. `cargo deny` advisories (serde_json, pin-project-lite) were left alone as the orchestrator said.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

## Self-Check: PASSED

Files found: apps/sucrose-portal/src/store/{mod,browse,card,sidebar}.rs, the modified files above. Commits found on HEAD: 333582d6, af9e2fff. The files are LF (`git ls-files --eol` shows i/lf w/lf).

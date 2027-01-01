//! `cargo xtask localize`: the legacy XAML string resources of all 25 languages converted to rust-i18n YAML (D-015, D-20, D-24).
//!
//! The legacy Portal keeps its texts in `src/Library/Sucrose.Resources/Locales/Portal/**/Portal.*.<XX>.xaml` and in the
//! language-neutral `Portal.xaml`. The Portal crate needs the same keys in `apps/sucrose-portal/locales/legacy.<xx>.yml`
//! (lowercase codes: rust-i18n names a locale after the last dot segment of the file name). The legacy files are only
//! read, never changed, and the hand-written `sucrose.<xx>.yml` files are never touched.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sha2::{Digest, Sha256};
use sucrose_core::language;

use crate::app_bundle::INFO_TEXTS;
use crate::workspace_root;

/// What one conversion target reads and writes: the legacy resource folders, the key filter and the output folder.
/// The Portal and the service each have one; every target shares the converter below.
struct Target {
    /// The name `--target` takes.
    name: &'static str,
    /// Folders of the legacy resources, relative to the workspace root.
    roots: &'static [&'static str],
    /// Language-neutral legacy files (no language code in the name) whose keys every language of the target gets.
    neutral: &'static [&'static str],
    /// File stem of the generated files of the target (`legacy` for `legacy.<xx>.yml`).
    generated: &'static str,
    /// Folder of the generated locale files, relative to the workspace root.
    out_dir: &'static str,
    /// Key prefixes that belong to the target; every other legacy key stays out.
    prefixes: &'static [&'static str],
    /// Single keys that belong to the target and have no common prefix.
    exact: &'static [&'static str],
    /// Legacy keys the target words differently: left out of the generated files and defined in the hand-written
    /// `sucrose.<xx>.yml` instead, so no key is defined in two files.
    replaced: &'static [&'static str],
    /// File stem of the hand-written files of the target (`sucrose` for `sucrose.<xx>.yml`), next to the generated ones.
    rust_only: &'static str,
    /// The review list of the target's machine translations, relative to the workspace root (outside the locale folder,
    /// because rust-i18n embeds every `*.yml` below it as a locale).
    review: &'static str,
    /// A committed file of extracted legacy texts that is read as one more source beside the XAML roots (Round F, 05-117: the
    /// lock screen strings of the unmerged C# branch), relative to the workspace root; none for a target without one.
    branch: Option<&'static str>,
}

/// Key prefixes of the Portal's UI-SPEC String Inventory; every other legacy key (store, wallpaper cycling, ...) stays out.
const PREFIXES: &[&str] = &[
    "Portal.MainWindow.",
    "Portal.EmptyLibraryPage.",
    "Portal.SearchLibraryPage.",
    "Portal.LibraryCard.",
    "Portal.Pagination.",
    // The store page (Round B): its stages, the card and the category names with their icon map.
    "Portal.StorePage.",
    "Portal.FullStorePage.",
    "Portal.BrokenStorePage.",
    "Portal.UnknownStorePage.",
    "Portal.SearchStorePage.",
    "Portal.StoreCard.",
    // The theme report dialog (Round B, STOR-05).
    "Portal.ThemeReport.",
    // The Theme Review and Delete Theme dialogs (Round C, THEM-03).
    "Portal.ThemeReview.",
    "Portal.ThemeDelete.",
    // The Theme Import dialog (Round C, THEM-04).
    "Portal.ThemeImport.",
    // The Create Theme dialog (Round C, THEM-01).
    "Portal.ThemeCreate.",
    // The Edit Theme dialog (Round C, THEM-02).
    "Portal.ThemeEdit.",
    // The Theme Sharing dialog (Round C, THEM-05): the export now, the store publishing lines for 05-49.
    "Portal.ThemeShare.",
    "Portal.Category.",
    "Portal.TrayIcon.",
    "Portal.OtherHelp.",
    "Portal.OtherAbout.",
    "Portal.GeneralSettingPage.",
    "Portal.PersonalSettingPage.",
    "Portal.PerformanceSettingPage.",
    "Portal.WallpaperSettingPage.",
    "Portal.DisplayPreferences.",
    // The Wallpaper Cycling dialog (Round D, SVC-01): the legacy rows plus the Rust-only keys of the same prefix.
    "Portal.WallpaperCycling.",
    "Portal.OtherSettingPage.",
    // The System page (Round D, SVC-07, SVC-08): the legacy rows and descriptions plus the Rust-only keys of the same prefix.
    "Portal.SystemSettingPage.",
    "Portal.Area.",
    "Portal.Enum.",
    "Portal.Quoting",
    "Property.",
    // The crash dialog (Round D, SVC-05, D-31): the legacy Watchdog window title, error and stack trace lines.
    "Watchdog.",
    // The Lock Screen dialog (Round F, DESK-10): the legacy texts of the unmerged C# branch (see `LOCK_SCREEN_REV`) plus the Rust-only
    // keys of the same prefix. The card item `Portal.LibraryCard.MenuLockScreen` is under the Portal.LibraryCard. prefix above.
    "Portal.ThemeLockScreen.",
];
/// Single keys of the Portal's String Inventory that have no common prefix.
/// The Update window's title is the one legacy key of the Update resources the Portal uses (Round E, 05-81).
const EXACT_KEYS: &[&str] = &["Portal.Release", "Portal.Copyright", "Update.WindowTitle"];
/// Legacy keys whose English text the Portal words differently (Phase 3: the corrupt themes go to the system bin, not
/// away for good). They are left out of the generated files and defined in the Portal's hand-written `sucrose.en.yml`
/// instead, so no key is defined in two files.
const REPLACED_KEYS: &[&str] = &[
    "Portal.PersonalSettingPage.Delete.Description",
    "Portal.PersonalSettingPage.Delete.DeleteHint",
    // The Performance page's counter hint says that none of the rules work without the counters; the legacy text is
    // about Web themes and the pipe-based wallpaper messages, which the rewrite does not have (D-26).
    "Portal.PerformanceSettingPage.Counter.CounterHint",
    // The editor's color picker buttons read Discard Color and Apply Color (UI-SPEC), and the unsupported-control line
    // takes its type as the named placeholder %{type}, not {0}.
    "Property.ColorPicker.Cancel",
    "Property.ColorPicker.Confirm",
    "Property.Type.NotSupport",
    // The generic "Understood" becomes "Keep Current Startup", the button of the Priority confirmation that sends
    // nothing (UI-SPEC forced-generic rule).
    "Portal.GeneralSettingPage.ApplicationStartup.Warning.Close",
    // The Broken and Unknown store pages tell the user what to do next: their texts end with the reload sentence (UI-SPEC
    // Copywriting "Store").
    "Portal.BrokenStorePage.DescriptionText",
    "Portal.UnknownStorePage.DescriptionText",
    // The report dialog's states say what happened and what to do (UI-SPEC Copywriting "Report states"), the generic Report button
    // is Send Report, and the failure line names its reason as %{reason}, not {0}.
    "Portal.ThemeReport.Reporter.Report",
    "Portal.ThemeReport.Reporter.Checking",
    "Portal.ThemeReport.Reporter.Checking.Status",
    "Portal.ThemeReport.Reporter.Checking.Error",
    "Portal.ThemeReport.Reporter.Sending",
    "Portal.ThemeReport.Reporter.Sending.Error",
    "Portal.ThemeReport.Reporter.Sending.Errored",
    "Portal.ThemeReport.Reporter.Network",
    // The card menu's Review and Find become Review Theme and Show in Folder (UI-SPEC Copywriting "Library card menu": one label
    // for every OS), the labels of the menu items.
    "Portal.LibraryCard.MenuReview",
    "Portal.LibraryCard.MenuFind",
    // Delete becomes Delete Theme (the item is the last of the menu and the dialog is named the same), and the dialog's confirm
    // button reads Move to the bin (UI-SPEC forced-generic rule: it names what happens and where the theme goes).
    "Portal.LibraryCard.MenuDelete",
    "Portal.ThemeDelete.Delete",
    // The import dialog says "don't" and says what happened for the last code (UI-SPEC "CompatibilityType texts").
    "Portal.Enum.CompatibilityType.Access",
    "Portal.Enum.CompatibilityType.UnforeseenConsequences",
    // The Create Theme dialog names its button for what it does, and the file messages end in Choose Another File (UI-SPEC
    // Copywriting "Theme Create, Edit, Review, Delete").
    "Portal.ThemeCreate.Create",
    "Portal.ThemeCreate.Creating",
    "Portal.ThemeCreate.Lock.Close",
    "Portal.ThemeCreate.Access.Close",
    "Portal.ThemeCreate.Access.Message",
    // The card menu's Edit becomes Edit Theme, and the Edit dialog's Save names what it does (UI-SPEC forced-generic rule).
    "Portal.LibraryCard.MenuEdit",
    "Portal.ThemeEdit.Save",
    // The card menu's Share becomes Share Theme; the export button is Export Theme and the blocked-export dialog closes with Close
    // (UI-SPEC forced-generic rule).
    "Portal.LibraryCard.MenuShare",
    "Portal.ThemeShare.ThemeExport",
    "Portal.ThemeShare.ThemeExport.Premium.Close",
    // The publish button is Publish Theme, the first line says Preparing to publish, the two blocked-publish buttons read Close
    // (UI-SPEC forced-generic rule), and the two lines that carry a number take it as a named placeholder, not {0}.
    "Portal.ThemeShare.ThemePublish.Publish",
    "Portal.ThemeShare.ThemePublish.Preparing",
    "Portal.ThemeShare.ThemePublish.Already.Close",
    "Portal.ThemeShare.ThemePublish.Premium.Close",
    "Portal.ThemeShare.ThemePublish.Size.Exceeded",
    "Portal.ThemeShare.ThemePublish.Upload.Errored",
    // The cycle list button reads Reset Cycle List (UI-SPEC forced-generic rule).
    "Portal.WallpaperCycling.List.Reset",
    // The System page names each button for what it does (Create Log Bundle, Clear Logs, Clear Cache, Clear Store Cache, Clear
    // Library, Back Up Settings, Restore Settings, Reset Settings) and its access warning says where to go next (UI-SPEC "System
    // page"; the copy wins over the legacy "You dont have permission...").
    "Portal.SystemSettingPage.LogTemporary.Create",
    "Portal.SystemSettingPage.LogTemporary.Delete",
    "Portal.SystemSettingPage.CacheTemporary.Start",
    "Portal.SystemSettingPage.StoreTemporary.Start",
    "Portal.SystemSettingPage.LibraryTemporary.Start",
    "Portal.SystemSettingPage.SettingBackup.Export",
    "Portal.SystemSettingPage.SettingBackup.Import",
    "Portal.SystemSettingPage.SettingReset.Start",
    "Portal.SystemSettingPage.Access.Close",
    "Portal.SystemSettingPage.Access.Message",
    // The Lock Screen dialog's primary button reads Apply to Lock Screen, not the generic Save (UI-SPEC forced-generic rule).
    "Portal.ThemeLockScreen.Save",
];

/// The Portal: its pages and the properties editor (Property.*), with the key lists above.
const PORTAL: Target = Target {
    name: "portal",
    roots: &[
        "src/Library/Sucrose.Resources/Locales/Portal",
        "src/Library/Sucrose.Resources/Locales/Property",
        // The crash dialog (Round D, SVC-05): the legacy Watchdog texts.
        "src/Library/Sucrose.Resources/Locales/Watchdog",
        // The Update window (Round E, SVC-03): the legacy window title (the exact key of EXACT_KEYS).
        "src/Library/Sucrose.Resources/Locales/Update",
    ],
    neutral: &["Portal.xaml"],
    generated: "legacy",
    out_dir: "apps/sucrose-portal/locales",
    prefixes: PREFIXES,
    exact: EXACT_KEYS,
    replaced: REPLACED_KEYS,
    rust_only: "sucrose",
    review: "apps/sucrose-portal/translation-review.yml",
    branch: Some(BRANCH_FILE),
};

/// The service: the tray menu and tooltip texts of the legacy Launcher (D-24) and the Discord presence texts of the legacy
/// Discord resources (05-66). The service has its own small locale set and never embeds the Portal's strings. The neutral
/// `Launcher.xaml` holds only icon file names, so it is not read; the neutral `Discord.xaml` holds the image keys the presence
/// sends (`LargestImage`, `SmallestImage0..36`), so it is.
const SERVICE: Target = Target {
    name: "service",
    roots: &[
        "src/Library/Sucrose.Resources/Locales/Launcher",
        "src/Library/Sucrose.Resources/Locales/Discord",
    ],
    neutral: &["Discord.xaml"],
    generated: "launcher",
    out_dir: "apps/sucrose/locales",
    prefixes: &["Launcher.", "Discord."],
    exact: &[],
    replaced: &[],
    rust_only: "service",
    review: "apps/sucrose/translation-review.yml",
    branch: None,
};

/// The setup window (Round E, 05-88): the legacy uninstaller texts (`Undo.*`, one dictionary per language) for the 25 languages. The
/// window's own texts are the Rust-only `Setup.*` keys of `setup.<xx>.yml`; the installer never embeds the Portal's strings.
const SETUP: Target = Target {
    name: "setup",
    roots: &["src/Library/Sucrose.Resources/Locales/Undo"],
    neutral: &[],
    generated: "legacy",
    out_dir: "apps/sucrose-setup/locales",
    prefixes: &["Undo."],
    exact: &[],
    replaced: &[],
    rust_only: "setup",
    review: "apps/sucrose-setup/translation-review.yml",
    branch: None,
};

/// Every target; `--target` picks one, the default is all of them.
const TARGETS: [&Target; 3] = [&PORTAL, &SERVICE, &SETUP];

/// What `--check` prints for each committed file that is out of date.
const STALE: &str = "stale: run cargo xtask localize";

/// The commit of the unmerged C# branch `lock-screen-native` whose lock screen texts the Portal imports (Round F, 05-117). The branch
/// is never checked out: the texts are read with `git show` once, by `--extract-branch-strings`, into [`BRANCH_FILE`].
const LOCK_SCREEN_REV: &str = "112de37f5c4ff9223be199a4b6e7a9f5f23ab683";
/// Where the branch keeps the Lock Screen dialog's texts, one `Portal.ThemeLockScreen.<LANG>.xaml` per language.
const LOCK_SCREEN_STRINGS: &str = "src/Library/Sucrose.Resources/Locales/Portal/Controls/ThemeLockScreen";
/// Where the branch keeps the library card's texts; only the card menu's Lock Screen item is taken from them.
const LIBRARY_CARD_STRINGS: &str = "src/Library/Sucrose.Resources/Locales/Portal/Controls/LibraryCard";
/// The key prefix of the Lock Screen dialog's legacy texts.
const LOCK_SCREEN_PREFIX: &str = "Portal.ThemeLockScreen.";
/// The card menu's Lock Screen item.
const LOCK_SCREEN_CARD_KEY: &str = "Portal.LibraryCard.MenuLockScreen";
/// How many keys the branch has per language: the 15 keys of the dialog and the card item.
const BRANCH_KEYS: usize = 16;
/// The committed file of the extracted branch texts, relative to the workspace root. CI checks out without the branch, so
/// `cargo xtask localize` reads this file and never git.
const BRANCH_FILE: &str = "xtask/data/lock-screen-native.yml";

/// What `git show <LOCK_SCREEN_REV>:<path>` prints, read from the repository at `root`.
fn git_show(root: &Path, path: &str) -> Result<String, String> {
    let spec = format!("{LOCK_SCREEN_REV}:{path}");
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", &spec])
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git show {spec} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| format!("{spec} is not UTF-8"))
}

/// The lock screen texts of one language of the pinned branch commit: every `Portal.ThemeLockScreen.*` key and the card menu item.
fn branch_strings(root: &Path, lang: &str) -> Result<BTreeMap<String, String>, String> {
    let mut found = BTreeMap::new();
    let dialog = git_show(
        root,
        &format!("{LOCK_SCREEN_STRINGS}/Portal.ThemeLockScreen.{lang}.xaml"),
    )?;
    for (key, value) in parse_xaml(dialog.trim_start_matches('\u{feff}')) {
        if key.starts_with(LOCK_SCREEN_PREFIX) {
            found.insert(key, value);
        }
    }
    let card = git_show(root, &format!("{LIBRARY_CARD_STRINGS}/Portal.LibraryCard.{lang}.xaml"))?;
    for (key, value) in parse_xaml(card.trim_start_matches('\u{feff}')) {
        if key == LOCK_SCREEN_CARD_KEY {
            found.insert(key, value);
        }
    }
    if found.len() != BRANCH_KEYS {
        return Err(format!(
            "{lang}: the branch has {} lock screen keys, expected {BRANCH_KEYS}",
            found.len()
        ));
    }
    Ok(found)
}

/// The branch file text for the given texts: a header naming the commit and the paths, then one section per language.
fn render_branch_file(all: &BTreeMap<String, BTreeMap<String, String>>) -> String {
    let mut text = format!(
        "# The lock screen texts of the unmerged C# branch lock-screen-native, commit {LOCK_SCREEN_REV}.\n\
         # Written by `cargo xtask localize --extract-branch-strings` with `git show` (nothing is checked out) from\n\
         #   {LOCK_SCREEN_STRINGS}/Portal.ThemeLockScreen.<LANG>.xaml (every key) and\n\
         #   {LIBRARY_CARD_STRINGS}/Portal.LibraryCard.<LANG>.xaml (the key {LOCK_SCREEN_CARD_KEY} only).\n\
         # `cargo xtask localize` reads this file as one more source of the portal target, so a checkout without the branch\n\
         # generates the same files. Do not edit: run the flag again.\n"
    );
    for (lang, texts) in all {
        text.push_str(&format!("{lang}:\n"));
        for (key, value) in texts {
            text.push_str(&format!("  {}: {}\n", quote(key), quote(value)));
        }
    }
    text
}

/// The sections of a branch file: language code to its key to text entries. Comments and blank lines are skipped.
fn parse_branch_file(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut all: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut section: Option<String> = None;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            if let Some(code) = line.strip_suffix(':') {
                section = Some(code.to_owned());
                all.entry(code.to_owned()).or_default();
            }
            continue;
        }
        if let (Some(code), Some((key, value))) = (&section, parse_flat_line(line)) {
            all.entry(code.clone()).or_default().insert(key, value);
        }
    }
    all
}

/// The texts of macOS's permission questions, one section per language (D-65 (11)). No [`Target`]: it has no legacy
/// source, no generated file and no review list. It lies beside xtask because the service loads every file of its own
/// locale folder.
const INFO_FILE: &str = include_str!("../locales/infoplist.yml");
/// Where [`INFO_FILE`] lies, for the reports.
const INFO_FILE_NAME: &str = "xtask/locales/infoplist.yml";

/// The texts of macOS's permission questions by language (by [`language::Language::locale`]), then by Info.plist key.
pub(crate) type InfoTexts = BTreeMap<&'static str, BTreeMap<String, String>>;

/// The texts of the questions, for every language of Sucrose.
pub(crate) fn info_texts() -> InfoTexts {
    info_texts_of(INFO_FILE)
}

/// Every language gets every key of the section `en`: its own text where its section has one that is not empty, else the
/// English one.
fn info_texts_of(text: &str) -> InfoTexts {
    let sections = parse_branch_file(text);
    let english = sections.get("en").cloned().unwrap_or_default();
    language::ALL
        .iter()
        .map(|language| {
            let own = sections.get(language.locale());
            let texts = english
                .iter()
                .map(|(key, fallback)| {
                    let text = own.and_then(|texts| texts.get(key)).filter(|text| !text.is_empty());
                    (key.clone(), text.unwrap_or(fallback).clone())
                })
                .collect();
            (language.locale(), texts)
        })
        .collect()
}

/// What is wrong with the texts of the questions: every language of Sucrose has its section, once, with every key of
/// [`INFO_TEXTS`], once, a text of its own that is not empty. The lines are read here, because [`parse_branch_file`] would
/// merge a section or a key that stands twice and drop a line it does not understand.
fn info_problems(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut section: Option<String> = None;
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(code) = line.strip_suffix(':').filter(|_| !line.starts_with(' ')) {
            if !language::ALL.iter().any(|language| language.locale() == code) {
                found.push(format!("{code}: is not a language of Sucrose"));
            }
            if sections.insert(code.to_owned(), BTreeMap::new()).is_some() {
                found.push(format!("{code}: stands twice"));
            }
            section = Some(code.to_owned());
            continue;
        }
        // A quote inside a text would end it early, so nothing may follow the closing one.
        let entry = read_quoted(line.trim_start()).and_then(|(key, rest)| {
            let (text, after) = read_quoted(rest.strip_prefix(':')?.trim_start())?;
            after.trim().is_empty().then_some((key, text))
        });
        match (&section, entry) {
            (Some(code), Some((key, value))) if line.starts_with(' ') => {
                if !INFO_TEXTS.contains(&key.as_str()) {
                    found.push(format!("{code}: {key} is not a key of the questions"));
                }
                if sections
                    .entry(code.clone())
                    .or_default()
                    .insert(key.clone(), value)
                    .is_some()
                {
                    found.push(format!("{code}: {key} stands twice"));
                }
            }
            _ => found.push(format!("line {} is not understood: {line}", number + 1)),
        }
    }
    let english = sections.get("en").cloned().unwrap_or_default();
    for language in language::ALL {
        let code = language.locale();
        let Some(texts) = sections.get(code) else {
            found.push(format!("{code}: has no section"));
            continue;
        };
        for &key in INFO_TEXTS {
            match texts.get(key) {
                None => found.push(format!("{code}: {key} is missing")),
                Some(text) if text.trim().is_empty() => found.push(format!("{code}: {key} has an empty text")),
                Some(text) if code != "en" && english.get(key) == Some(text) => {
                    found.push(format!("{code}: {key} is still the English text"));
                }
                Some(_) => {}
            }
        }
    }
    found
        .into_iter()
        .map(|problem| format!("{INFO_FILE_NAME}: {problem}"))
        .collect()
}

/// `--extract-branch-strings`: reads the lock screen texts of the 25 languages from the pinned commit and writes [`BRANCH_FILE`].
fn extract_branch_strings(root: &Path) -> Result<(), String> {
    let all = branch_texts_from_git(root)?;
    let path = root.join(BRANCH_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(&path, render_branch_file(&all)).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    println!(
        "wrote the lock screen texts of {} languages to {}",
        all.len(),
        path.display()
    );
    Ok(())
}

/// The texts of every language from the pinned commit.
fn branch_texts_from_git(root: &Path) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let mut all = BTreeMap::new();
    for language in language::ALL {
        all.insert(language.code().to_owned(), branch_strings(root, language.code())?);
    }
    Ok(all)
}

/// Extracts every `system:String` entry of a XAML resource dictionary as (key, decoded text), in file order.
fn parse_xaml(xaml: &str) -> Vec<(String, String)> {
    const TAG: &str = "<system:String";
    const CLOSE: &str = "</system:String>";
    let mut entries = Vec::new();
    let mut rest = xaml;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some(after_tag) = rest.strip_prefix(TAG) else {
            rest = &rest[1..];
            continue;
        };
        // `<system:StringList` and friends are other elements.
        if !after_tag.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/') {
            rest = after_tag;
            continue;
        }
        let Some(tag_end) = start_tag_end(after_tag) else {
            break;
        };
        let attributes = &after_tag[..tag_end];
        let body = &after_tag[tag_end + 1..];
        if attributes.ends_with('/') {
            rest = body;
            continue;
        }
        let Some(close) = body.find(CLOSE) else {
            break;
        };
        if let Some(key) = attribute(attributes, "x:Key") {
            entries.push((key, decode_entities(&body[..close])));
        }
        rest = &body[close + CLOSE.len()..];
    }
    entries
}

/// Byte index of the `>` that ends a start tag, ignoring one inside an attribute value.
fn start_tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (index, c) in tag.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            (None, '>') => return Some(index),
            _ => {}
        }
    }
    None
}

/// The decoded value of a quoted attribute in the text between a tag name and its `>`.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(found) = attributes[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        if !attributes[..at].chars().next_back().is_none_or(char::is_whitespace) {
            continue;
        }
        let Some(value) = attributes[from..].trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let value = &value[1..];
        return value.find(quote).map(|end| decode_entities(&value[..end]));
    }
    None
}

/// Decodes the XML entities XAML text may contain (named and numeric).
fn decode_entities(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        decoded.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let reference = rest
            .find(';')
            .and_then(|semi| decode_reference(&rest[1..semi]).map(|c| (c, semi)));
        if let Some((c, semi)) = reference {
            decoded.push(c);
            rest = &rest[semi + 1..];
        } else {
            // Not a reference this converter knows: keep the ampersand as it is.
            decoded.push('&');
            rest = &rest[1..];
        }
    }
    decoded.push_str(rest);
    decoded
}

/// The character a named or numeric entity (the text between `&` and `;`) stands for.
fn decode_reference(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let digits = name.strip_prefix('#')?;
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => digits.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

/// Whether a legacy key belongs to the String Inventory.
fn keep_key(target: &Target, key: &str) -> bool {
    if target.replaced.contains(&key) {
        return false;
    }
    target.prefixes.iter().any(|prefix| key.starts_with(prefix)) || target.exact.contains(&key)
}

/// The YAML file text for the given entries: a header comment, then sorted flat dotted keys as double-quoted scalars.
fn to_yaml(entries: &BTreeMap<String, String>) -> String {
    let mut yaml = String::from(
        "# Generated by `cargo xtask localize` from the legacy XAML resources. Do not edit: run the task again.\n",
    );
    for (key, value) in entries {
        yaml.push_str(&quote(key));
        yaml.push_str(": ");
        yaml.push_str(&quote(value));
        yaml.push('\n');
    }
    yaml
}

/// A YAML double-quoted scalar.
fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                quoted.push_str(&format!("\\u{:04X}", u32::from(c)));
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// Collects the English and language-neutral XAML files below `dir`, in a stable order.
fn collect_files(dir: &Path, lang: &str, neutral: &[&str], out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    entries.sort();
    let suffix = format!(".{lang}.xaml");
    for path in entries {
        if path.is_dir() {
            collect_files(&path, lang, neutral, out)?;
            continue;
        }
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if neutral.contains(&name) || name.ends_with(&suffix) {
            out.push(path);
        }
    }
    Ok(())
}

/// Reads the legacy resources of one language and builds the YAML text.
fn generate(root: &Path, target: &Target, lang: &str) -> Result<(String, usize), String> {
    let entries = entries(root, target, lang)?;
    let count = entries.len();
    Ok((to_yaml(&entries), count))
}

/// The key to text entries of one language of a target, merged from its legacy resource files and its branch file.
fn entries(root: &Path, target: &Target, lang: &str) -> Result<BTreeMap<String, String>, String> {
    let mut files = Vec::new();
    for xaml_root in target.roots {
        collect_files(&root.join(xaml_root), lang, target.neutral, &mut files)
            .map_err(|error| format!("cannot read {xaml_root}: {error}"))?;
    }
    let mut entries = BTreeMap::new();
    for file in &files {
        let text = fs::read_to_string(file).map_err(|error| format!("cannot read {}: {error}", file.display()))?;
        for (key, value) in parse_xaml(text.trim_start_matches('\u{feff}')) {
            add_entry(&mut entries, target, key, value, &file.display().to_string())?;
        }
    }
    if let Some(branch) = target.branch {
        let path = root.join(branch);
        let text = fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if let Some(texts) = parse_branch_file(&text).remove(lang) {
            for (key, value) in texts {
                add_entry(&mut entries, target, key, value, branch)?;
            }
        }
    }
    Ok(entries)
}

/// Adds one legacy text when the target keeps its key; an empty text is no translation (the key then falls back to English).
fn add_entry(
    entries: &mut BTreeMap<String, String>,
    target: &Target,
    key: String,
    value: String,
    origin: &str,
) -> Result<(), String> {
    if !keep_key(target, &key) || value.trim().is_empty() {
        return Ok(());
    }
    if let Some(previous) = entries.insert(key.clone(), value.clone())
        && previous != value
    {
        return Err(format!("{key} is defined twice with different texts ({origin})"));
    }
    Ok(())
}

/// Product and technical names that stay as they are in every language: a translation that keeps one of them (and
/// nothing else a translator would translate) is not "English left in". A name is added here in a reviewed change.
const UNTRANSLATED_NAMES: [&str; 13] = [
    "Sucrose",
    "Windows",
    "macOS",
    "Linux",
    "Discord",
    "CEF",
    "WebView2",
    "mpv",
    "libVLC",
    "Media Foundation",
    "GIF",
    "URL",
    "YouTube",
];

/// A problem found in a locale file: the key and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Problem {
    key: String,
    message: String,
}

impl Problem {
    fn new(key: &str, message: impl Into<String>) -> Self {
        Self {
            key: key.to_owned(),
            message: message.into(),
        }
    }
}

/// The legacy `{n}` and the named `%{name}` placeholders of a text, each as it is written.
fn placeholders(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let named = rest[..open].ends_with('%');
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let name = &after[..close];
        let valid = if named {
            !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        } else {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_digit())
        };
        if valid {
            found.insert(if named {
                format!("%{{{name}}}")
            } else {
                format!("{{{name}}}")
            });
            rest = &after[close + 1..];
        } else {
            rest = after;
        }
    }
    found
}

/// What is wrong with the entries of a language compared with the English ones: a key English does not have, an empty
/// text, a placeholder English has and the text lacks, or one the text has and English does not. A key the language
/// does not translate is no problem here: it falls back to English.
fn check_language(english: &BTreeMap<String, String>, other: &BTreeMap<String, String>) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (key, text) in other {
        let Some(source) = english.get(key) else {
            problems.push(Problem::new(key, "is not a key of the English file"));
            continue;
        };
        if text.trim().is_empty() {
            problems.push(Problem::new(key, "has an empty text"));
        }
        let (wanted, found) = (placeholders(source), placeholders(text));
        for missing in wanted.difference(&found) {
            problems.push(Problem::new(key, format!("lacks the placeholder {missing}")));
        }
        for extra in found.difference(&wanted) {
            problems.push(Problem::new(
                key,
                format!("has the placeholder {extra} that English does not have"),
            ));
        }
    }
    problems
}

/// The keys of the English file a language file does not define: a hand-written language file is complete (a machine
/// translation covers every key), unlike a generated one.
fn missing_keys(english: &BTreeMap<String, String>, other: &BTreeMap<String, String>) -> Vec<Problem> {
    english
        .keys()
        .filter(|key| !other.contains_key(*key))
        .map(|key| {
            Problem::new(
                key,
                "is missing (a Rust-only language file has every key of the English file)",
            )
        })
        .collect()
}

/// Whether an English text holds nothing a translator would translate: placeholders, digits, punctuation, whitespace
/// and `UNTRANSLATED_NAMES` entries.
fn translates_to_itself(text: &str) -> bool {
    let mut rest = text.to_owned();
    for placeholder in placeholders(text) {
        rest = rest.replace(&placeholder, " ");
    }
    let mut names = UNTRANSLATED_NAMES;
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in names {
        rest = rest.replace(name, " ");
    }
    !rest.chars().any(char::is_alphabetic)
}

/// The key of a Rust-only translation whose text still equals the English text (D-22: English is the fallback of a
/// missing key, never a written translation), unless one of three allowances holds: the English text has nothing to
/// translate, the legacy file of the language keeps that exact text (`kept`: a loanword the human translators
/// kept), or the key is listed under `same-as-english` in the review list (`listed`).
fn english_left(
    english: &BTreeMap<String, String>,
    other: &BTreeMap<String, String>,
    kept: &BTreeSet<String>,
    listed: &BTreeSet<String>,
    review: &str,
    lang: &str,
) -> Vec<Problem> {
    other
        .iter()
        .filter(|(key, text)| english.get(*key) == Some(*text))
        .filter(|(key, text)| !translates_to_itself(text) && !kept.contains(*text) && !listed.contains(*key))
        .map(|(key, _)| {
            Problem::new(
                key,
                format!(
                    "is still the English text; translate it, or list it under `same-as-english: {lang}:` in {review} if it must stay English"
                ),
            )
        })
        .collect()
}

/// The English texts the legacy file of a language keeps unchanged for the same key.
fn kept_in_legacy(english: &BTreeMap<String, String>, other: &BTreeMap<String, String>) -> BTreeSet<String> {
    other
        .iter()
        .filter(|(key, text)| english.get(*key) == Some(*text))
        .map(|(_, text)| text.clone())
        .collect()
}

/// The SHA-256 of a text as lowercase hex: the review list's record of the text a machine translation was written with.
fn text_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The text of a double-quoted scalar at the start of `text` and what follows it.
fn read_quoted(text: &str) -> Option<(String, &str)> {
    let body = text.strip_prefix('"')?;
    let mut chars = body.char_indices();
    let mut value = String::new();
    while let Some((index, c)) = chars.next() {
        match c {
            '"' => return Some((value, &body[index + 1..])),
            '\\' => match chars.next()?.1 {
                'n' => value.push('\n'),
                'r' => value.push('\r'),
                't' => value.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).map(|(_, digit)| digit).collect();
                    value.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => value.push(other),
            },
            c => value.push(c),
        }
    }
    None
}

/// The key and text of a flat `"key": "text"` line, or `None` for a comment, a blank line or anything else.
fn parse_flat_line(line: &str) -> Option<(String, String)> {
    let (key, rest) = read_quoted(line.trim_start())?;
    let (text, _) = read_quoted(rest.strip_prefix(':')?.trim_start())?;
    Some((key, text))
}

/// The entries of a flat locale file (the hand-written ones use the same `"key": "text"` lines as the generated ones).
fn parse_flat(text: &str) -> BTreeMap<String, String> {
    text.lines().filter_map(parse_flat_line).collect()
}

/// The hand-written file of a language of a target, or `None` when it does not exist yet.
fn read_rust_only(root: &Path, target: &Target, lang: &str) -> Result<Option<BTreeMap<String, String>>, String> {
    let path = root
        .join(target.out_dir)
        .join(format!("{}.{}.yml", target.rust_only, lang.to_lowercase()));
    match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(parse_flat(&text))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// What the review list records: per language the keys of its machine translations with the hash of the text each was
/// written with, and per language the keys that may stay English (`same-as-english`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Review {
    marks: BTreeMap<String, BTreeMap<String, String>>,
    same_as_english: BTreeMap<String, BTreeSet<String>>,
}

/// The section of the review list that holds the keys that may stay English.
const SAME_AS_ENGLISH: &str = "same-as-english";

/// Reads a review list: `<xx>:` at column 0 with `"key": "hash"` lines below it, and `same-as-english:` with `<xx>:`
/// and a list of quoted keys below it.
fn parse_review(text: &str) -> Result<Review, String> {
    let mut review = Review::default();
    let mut section = String::new();
    let mut lang = String::new();
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let bad = || format!("the review list: line {} is not understood: {line}", number + 1);
        if !line.starts_with(' ') {
            section = trimmed.strip_suffix(':').ok_or_else(bad)?.to_owned();
            lang.clear();
        } else if section == SAME_AS_ENGLISH {
            if let Some(item) = trimmed.strip_prefix("- ") {
                let (key, _) = read_quoted(item.trim()).ok_or_else(bad)?;
                if lang.is_empty() {
                    return Err(bad());
                }
                review.same_as_english.entry(lang.clone()).or_default().insert(key);
            } else {
                lang = trimmed.strip_suffix(':').ok_or_else(bad)?.to_owned();
                review.same_as_english.entry(lang.clone()).or_default();
            }
        } else {
            let (key, hash) = parse_flat_line(line).ok_or_else(bad)?;
            review.marks.entry(section.clone()).or_default().insert(key, hash);
        }
    }
    Ok(review)
}

/// The text of a review list: sorted, one line per key.
fn render_review(review: &Review) -> String {
    let mut text = String::from(
        "# Machine translations of the Rust-only strings that nobody has reviewed yet (D-22), kept by 'cargo xtask localize'\n\
         # (--review-mark <xx>, --review-clear <xx>, --review-check). No app reads this file. A language code at column 0 lists\n\
         # its keys with the SHA-256 of the text each was written with; 'same-as-english:' lists the keys that may stay English.\n",
    );
    for (lang, keys) in review.marks.iter().filter(|(_, keys)| !keys.is_empty()) {
        text.push_str(&format!("{lang}:\n"));
        for (key, hash) in keys {
            text.push_str(&format!("  {}: {}\n", quote(key), quote(hash)));
        }
    }
    if review.same_as_english.values().any(|keys| !keys.is_empty()) {
        text.push_str(&format!("{SAME_AS_ENGLISH}:\n"));
        for (lang, keys) in review.same_as_english.iter().filter(|(_, keys)| !keys.is_empty()) {
            text.push_str(&format!("  {lang}:\n"));
            for key in keys {
                text.push_str(&format!("    - {}\n", quote(key)));
            }
        }
    }
    text
}

/// The review list of a target; a missing list is an empty one.
fn read_review(root: &Path, target: &Target) -> Result<Review, String> {
    match fs::read_to_string(root.join(target.review)) {
        Ok(text) => parse_review(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Review::default()),
        Err(error) => Err(format!("cannot read {}: {error}", target.review)),
    }
}

/// What the review list says that no longer holds: `stale` keys (listed, but the file or the key is gone) fail the
/// check; `reviewed` keys (the text differs from the recorded hash, so a person changed it) are only reported.
fn review_report(
    review: &Review,
    english: &BTreeMap<String, String>,
    translations: &BTreeMap<String, BTreeMap<String, String>>,
) -> (Vec<String>, Vec<String>) {
    let (mut stale, mut reviewed) = (Vec::new(), Vec::new());
    for (lang, marks) in &review.marks {
        for (key, hash) in marks {
            match translations.get(lang).and_then(|texts| texts.get(key)) {
                None => stale.push(format!("{lang}: {key} is listed for review but no longer exists")),
                Some(text) if text_hash(text) != *hash => reviewed.push(format!("{lang}: {key}")),
                Some(_) => {}
            }
        }
    }
    for (lang, keys) in &review.same_as_english {
        for key in keys.iter().filter(|key| !english.contains_key(*key)) {
            stale.push(format!(
                "{lang}: {key} is listed under {SAME_AS_ENGLISH} but is no key of the English file"
            ));
        }
    }
    (stale, reviewed)
}

/// Every Rust-only translation of a target by language code; a language without a file is left out.
fn rust_only_translations(root: &Path, target: &Target) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let mut all = BTreeMap::new();
    for language in language::ALL.iter().filter(|language| language.code() != "EN") {
        if let Some(texts) = read_rust_only(root, target, language.code())? {
            all.insert(language.locale().to_owned(), texts);
        }
    }
    Ok(all)
}

/// All problems of the committed locale files of a target (the generated files are compared with their source by the
/// caller): placeholders and keys of every generated file against English, the key set and placeholders of every
/// Rust-only file against the English one, English left in a translation, and the review list.
fn problems(root: &Path, target: &Target) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let legacy_english = entries(root, target, "EN")?;
    for language in language::ALL.iter().filter(|language| language.code() != "EN") {
        let texts = entries(root, target, language.code())?;
        let file = format!("{}.{}.yml", target.generated, language.locale());
        found.extend(
            check_language(&legacy_english, &texts)
                .into_iter()
                .map(|problem| format!("{file}: {} {}", problem.key, problem.message)),
        );
    }
    let english = read_rust_only(root, target, "EN")?
        .ok_or_else(|| format!("{}.en.yml is missing in {}", target.rust_only, target.out_dir))?;
    let review = read_review(root, target)?;
    let translations = rust_only_translations(root, target)?;
    for (locale, texts) in &translations {
        let file = format!("{}.{locale}.yml", target.rust_only);
        let code = locale.to_uppercase();
        let kept = kept_in_legacy(&legacy_english, &entries(root, target, &code)?);
        let listed = review.same_as_english.get(locale).cloned().unwrap_or_default();
        let all = check_language(&english, texts)
            .into_iter()
            .chain(missing_keys(&english, texts))
            .chain(english_left(&english, texts, &kept, &listed, target.review, locale));
        found.extend(all.map(|problem| format!("{file}: {} {}", problem.key, problem.message)));
    }
    let (stale, reviewed) = review_report(&review, &english, &translations);
    found.extend(stale.into_iter().map(|line| format!("{}: {line}", target.review)));
    for line in reviewed {
        println!("{}: reviewed (a person changed the text): {line}", target.review);
    }
    Ok(found)
}

/// `--review-mark <xx>` (`mark` true) or `--review-clear <xx>` for one language of a target: records every key of the
/// language's Rust-only file with the hash of its text, or removes every record of the language (never the
/// `same-as-english` entries).
fn review_edit(root: &Path, target: &Target, lang: &str, mark: bool) -> Result<(), String> {
    let mut review = read_review(root, target)?;
    let locale = lang.to_lowercase();
    if mark {
        let texts = read_rust_only(root, target, lang)?
            .ok_or_else(|| format!("{}.{locale}.yml does not exist in {}", target.rust_only, target.out_dir))?;
        let marks = texts.iter().map(|(key, text)| (key.clone(), text_hash(text))).collect();
        println!("{}: {} keys of {locale} marked for review", target.review, texts.len());
        review.marks.insert(locale, marks);
    } else {
        let removed = review.marks.remove(&locale).map_or(0, |marks| marks.len());
        println!("{}: {removed} review marks of {locale} cleared", target.review);
    }
    let path = root.join(target.review);
    fs::write(&path, render_review(&review)).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// `cargo xtask localize [--lang <XX>|all] [--target portal|service] [--check | --review-check | --review-mark <xx> | --review-clear <xx> | --extract-branch-strings]`
pub fn run(args: &[String]) -> ExitCode {
    match run_inner(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The language codes a `--lang` value names: one of the 25, or all of them.
fn languages(value: &str) -> Result<Vec<&'static str>, String> {
    if value.eq_ignore_ascii_case("all") {
        return Ok(language::ALL.iter().map(language::Language::code).collect());
    }
    language::Language::from_code(value)
        .map(|language| vec![language.code()])
        .ok_or_else(|| format!("--lang: '{value}' is not one of the 25 languages (or all)"))
}

/// The generated file of a language: `<stem>.<xx>.yml` in lowercase (`legacy` for the Portal, `launcher` for the service).
fn legacy_path(root: &Path, target: &Target, lang: &str) -> PathBuf {
    root.join(target.out_dir)
        .join(format!("{}.{}.yml", target.generated, lang.to_lowercase()))
}

fn run_inner(args: &[String]) -> Result<(), String> {
    let mut lang = "all".to_owned();
    let mut target_name = None;
    let mut check = false;
    let mut review_check = false;
    let mut extract = false;
    let mut review_edits: Vec<(String, bool)> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--lang" => it.next().ok_or("--lang needs a value")?.clone_into(&mut lang),
            "--target" => target_name = Some(it.next().ok_or("--target needs a value")?.clone()),
            "--check" => check = true,
            "--review-check" => review_check = true,
            "--extract-branch-strings" => extract = true,
            flag @ ("--review-mark" | "--review-clear") => {
                let value = it.next().ok_or_else(|| format!("{flag} needs a language code"))?;
                let language = language::Language::from_code(value)
                    .filter(|language| language.code() != "EN")
                    .ok_or_else(|| format!("{flag}: '{value}' is not a translated language (English is the source)"))?;
                review_edits.push((language.code().to_owned(), flag == "--review-mark"));
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    let langs = languages(&lang)?;
    let targets: Vec<&Target> = match &target_name {
        None => TARGETS.to_vec(),
        Some(name) => vec![
            TARGETS
                .iter()
                .copied()
                .find(|target| target.name == name)
                .ok_or_else(|| format!("--target: '{name}' is not a target (portal, service)"))?,
        ],
    };
    let root = workspace_root();
    if extract {
        // Opt-in and never part of a check: it needs git and the pinned commit of the unmerged branch.
        return extract_branch_strings(&root);
    }
    if review_check || !review_edits.is_empty() {
        let mut found = Vec::new();
        for target in targets {
            for (lang, mark) in &review_edits {
                review_edit(&root, target, lang, *mark)?;
            }
            if review_check {
                let english = read_rust_only(&root, target, "EN")?
                    .ok_or_else(|| format!("{}.en.yml is missing in {}", target.rust_only, target.out_dir))?;
                let (stale, reviewed) = review_report(
                    &read_review(&root, target)?,
                    &english,
                    &rust_only_translations(&root, target)?,
                );
                found.extend(stale.into_iter().map(|line| format!("{}: {line}", target.review)));
                for line in reviewed {
                    println!("{}: reviewed (a person changed the text): {line}", target.review);
                }
            }
        }
        if !found.is_empty() {
            for line in &found {
                eprintln!("{line}");
            }
            return Err(format!("{} problem(s) in the review list", found.len()));
        }
        return Ok(());
    }
    let mut stale = 0;
    let mut other_problems = Vec::new();
    for target in targets {
        if check {
            other_problems.extend(problems(&root, target)?);
        }
        for lang in &langs {
            let (yaml, count) = generate(&root, target, lang)?;
            let path = legacy_path(&root, target, lang);
            if check {
                // A Windows checkout may have converted the file to CRLF; the content is what counts.
                let current = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
                if current == yaml {
                    println!("{} is current ({count} keys)", path.display());
                } else {
                    eprintln!("{}: {STALE}", path.display());
                    stale += 1;
                }
                continue;
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
            }
            fs::write(&path, yaml).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
            println!("wrote {count} keys to {}", path.display());
        }
    }
    // The texts of macOS's questions belong to no target, so every check reads them.
    if check {
        other_problems.extend(info_problems(INFO_FILE));
    }
    for line in &other_problems {
        eprintln!("{line}");
    }
    if stale > 0 || !other_problems.is_empty() {
        return Err(format!(
            "{stale} file(s) {STALE}; {} problem(s) in the locale files",
            other_problems.len()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "<ResourceDictionary xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\"\n    xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\"\n    xmlns:system=\"clr-namespace:System;assembly=mscorlib\">\n";

    fn pair(key: &str, text: &str) -> (String, String) {
        (key.to_owned(), text.to_owned())
    }

    #[test]
    fn parse_xaml_returns_entries_in_file_order() {
        let xaml = format!(
            "{HEADER}    <system:String x:Key=\"Portal.B\">Second</system:String>\n\n    <system:String x:Key=\"Portal.A\">First one</system:String>\n</ResourceDictionary>"
        );
        assert_eq!(
            parse_xaml(&xaml),
            vec![pair("Portal.B", "Second"), pair("Portal.A", "First one")]
        );
    }

    #[test]
    fn parse_xaml_decodes_entities_in_the_text() {
        let xaml = format!(
            "{HEADER}<system:String x:Key=\"K\">Appearance &amp; Behavior &lt;b&gt; &quot;q&quot; it&apos;s &#x2026; &#8230;</system:String>"
        );
        assert_eq!(
            parse_xaml(&xaml),
            vec![pair("K", "Appearance & Behavior <b> \"q\" it's \u{2026} \u{2026}")]
        );
    }

    #[test]
    fn decode_entities_keeps_unknown_and_unterminated_references() {
        assert_eq!(decode_entities("a &unknown; b &amp"), "a &unknown; b &amp");
        assert_eq!(decode_entities("&amp;amp;"), "&amp;");
    }

    #[test]
    fn parse_xaml_skips_self_closing_other_elements_and_comments() {
        let xaml = format!(
            "{HEADER}<!-- <system:String x:Key=\"Commented\">no</system:String> -->\n<system:String x:Key=\"Empty\" />\n<system:Boolean x:Key=\"Flag\">True</system:Boolean>\n<system:StringList x:Key=\"Other\">x</system:StringList>\n<system:String x:Key=\"Kept\">yes</system:String>"
        );
        assert_eq!(parse_xaml(&xaml), vec![pair("Kept", "yes")]);
    }

    #[test]
    fn to_yaml_sorts_keys_and_escapes_scalars() {
        let mut entries = BTreeMap::new();
        entries.insert("Portal.B".to_owned(), "say \"hi\" \\ now\nnext\ttab".to_owned());
        entries.insert("Portal.A".to_owned(), "caf\u{e9} \u{a9}".to_owned());
        let yaml = to_yaml(&entries);
        assert!(yaml.starts_with("# Generated by `cargo xtask localize"));
        assert!(!yaml.contains('\r'));
        let body: Vec<&str> = yaml.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(
            body,
            vec![
                "\"Portal.A\": \"caf\u{e9} \u{a9}\"",
                "\"Portal.B\": \"say \\\"hi\\\" \\\\ now\\nnext\\ttab\"",
            ]
        );
    }

    #[test]
    fn keep_key_drops_the_keys_phase_3_rewords() {
        assert!(keep_key(&PORTAL, "Portal.PersonalSettingPage.Delete"));
        assert!(!keep_key(&PORTAL, "Portal.PersonalSettingPage.Delete.Description"));
        assert!(!keep_key(&PORTAL, "Portal.PersonalSettingPage.Delete.DeleteHint"));
    }

    #[test]
    fn keep_key_keeps_the_store_prefixes_and_drops_the_two_texts_round_b_rewords() {
        for key in [
            "Portal.StorePage.Title",
            "Portal.FullStorePage.Title",
            "Portal.BrokenStorePage.TitleText",
            "Portal.UnknownStorePage.TitleText",
            "Portal.SearchStorePage.DescriptionText",
            "Portal.StoreCard.VersionTip",
            "Portal.Category.All",
            "Portal.Category.ArtandAbstract",
        ] {
            assert!(keep_key(&PORTAL, key), "{key} should be kept");
        }
        // The Broken and Unknown bodies end with the reload sentence, so the Portal words them itself.
        for key in [
            "Portal.BrokenStorePage.DescriptionText",
            "Portal.UnknownStorePage.DescriptionText",
        ] {
            assert!(!keep_key(&PORTAL, key), "{key} should be dropped");
        }
    }

    #[test]
    fn keep_key_keeps_the_performance_page_and_drops_the_counter_hint_phase_4_rewords() {
        assert!(keep_key(&PORTAL, "Portal.PerformanceSettingPage.Processor"));
        assert!(keep_key(&PORTAL, "Portal.PerformanceSettingPage.Counter.Description"));
        assert!(!keep_key(&PORTAL, "Portal.PerformanceSettingPage.Counter.CounterHint"));
    }

    #[test]
    fn keep_key_drops_the_startup_warning_close_label_phase_5_rewords() {
        assert!(!keep_key(
            &PORTAL,
            "Portal.GeneralSettingPage.ApplicationStartup.Warning.Close"
        ));
        // The other two keys of the warning stay as the legacy resources have them.
        assert!(keep_key(
            &PORTAL,
            "Portal.GeneralSettingPage.ApplicationStartup.Warning.Message"
        ));
        assert!(keep_key(
            &PORTAL,
            "Portal.GeneralSettingPage.ApplicationStartup.Warning.Title"
        ));
        // The service target has no replaced keys, so the name is Portal's alone.
        assert!(keep_key(&SERVICE, "Launcher.CloseText"));
    }

    #[test]
    fn keep_key_drops_the_property_keys_the_editor_words_differently() {
        assert!(!keep_key(&PORTAL, "Property.ColorPicker.Cancel"));
        assert!(!keep_key(&PORTAL, "Property.ColorPicker.Confirm"));
        assert!(!keep_key(&PORTAL, "Property.Type.NotSupport"));
        assert!(keep_key(&PORTAL, "Property.ColorPicker.Color"));
    }

    #[test]
    fn the_property_root_is_read_as_the_second_root_with_its_own_files() {
        let root = workspace_root();
        let (yaml, _) = generate(&root, &PORTAL, "EN").expect("the legacy resources are readable");
        assert!(yaml.contains(r##""Property.WindowTitle": "Sucrose Property""##));
        assert!(yaml.contains(r##""Property.RestoreTip": "Restore Default""##));
        assert!(yaml.contains(r##""Property.Localization.Mirror.VerticalHorizontal": "Vertical & Horizontal""##));
        assert!(!yaml.contains("Property.Type.NotSupport"));
        assert!(
            yaml.contains("Portal.MainWindow.Title"),
            "the Portal root is still read"
        );
    }

    #[test]
    fn keep_key_keeps_the_inventory_prefixes_only() {
        for key in [
            "Portal.MainWindow.Title",
            "Portal.GeneralSettingPage.WindowBackdrop.Title",
            "Portal.Enum.SortMode.Name",
            "Portal.Quoting0",
            "Portal.Quoting85",
            "Portal.StorePage.Title",
            "Portal.StoreCard.MenuReport",
            "Portal.Category.LineArt",
            "Portal.BrokenStorePage.TitleText",
            "Portal.Release",
            "Portal.Copyright",
            "Portal.DisplayPreferences.Title",
            "Portal.DisplayPreferences.Expander.Description",
            "Portal.WallpaperCycling.Title",
            "Property.WindowTitle",
            "Property.FileDropDown.OpenTip",
            "Property.Localization.Mirror.Vertical",
        ] {
            assert!(keep_key(&PORTAL, key), "{key} should be kept");
        }
        for key in ["Portal.LibraryPage.Title", "Portal.ReleaseNotes", "Other.Quoting0"] {
            assert!(!keep_key(&PORTAL, key), "{key} should be dropped");
        }
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
            .collect()
    }

    fn set(keys: &[&str]) -> BTreeSet<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    /// A scratch folder of this test process that starts empty and is removed on drop: two test runs at the same time,
    /// also with one shared target folder, never touch each other's files, and no run leaves a folder behind.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-localize-{}-{tag}", std::process::id()));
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

    #[test]
    fn a_scratch_folder_belongs_to_this_process_and_is_removed_on_drop() {
        let scratch = Scratch::new("drop");
        let dir = scratch.0.clone();
        let name = dir.file_name().expect("a folder name").to_string_lossy().into_owned();
        assert!(name.contains(&std::process::id().to_string()), "{name}");
        assert!(dir.is_dir());
        fs::write(dir.join("file.txt"), "x").unwrap();
        drop(scratch);
        assert!(!dir.exists(), "{name} is removed with its content");
        // A second scratch with the same tag starts empty again.
        let again = Scratch::new("drop");
        assert!(again.0.is_dir() && !again.0.join("file.txt").exists());
    }

    const TEST_TARGET: Target = Target {
        name: "test",
        roots: &["Locales"],
        neutral: &["K.xaml"],
        generated: "gen",
        out_dir: "out",
        prefixes: &["K."],
        exact: &[],
        replaced: &[],
        rust_only: "own",
        review: "out/review.yml",
        branch: None,
    };

    #[test]
    fn a_bom_rtl_text_and_numeric_entities_convert_like_a_plain_file() {
        let scratch = Scratch::new("bom");
        let root = &scratch.0;
        fs::create_dir_all(root.join("Locales")).unwrap();
        let body = format!(
            "{HEADER}<system:String x:Key=\"K.Title\">&#x627;&#1604;&#1605;&#1603;&#1578;&#1576;&#1577; &amp; {{0}}</system:String></ResourceDictionary>"
        );
        fs::write(root.join("Locales").join("K.AR.xaml"), format!("\u{feff}{body}")).unwrap();
        fs::write(root.join("Locales").join("K.HE.xaml"), &body).unwrap();
        let with_bom = entries(root, &TEST_TARGET, "AR").unwrap();
        let without = entries(root, &TEST_TARGET, "HE").unwrap();
        assert_eq!(with_bom, without);
        assert_eq!(
            with_bom["K.Title"],
            "\u{627}\u{644}\u{645}\u{643}\u{62a}\u{628}\u{629} & {0}"
        );
    }

    #[test]
    fn an_empty_text_is_dropped_so_the_key_falls_back_to_english() {
        let scratch = Scratch::new("empty");
        let root = &scratch.0;
        fs::create_dir_all(root.join("Locales")).unwrap();
        let body = format!(
            "{HEADER}<system:String x:Key=\"K.A\">  </system:String><system:String x:Key=\"K.B\">b</system:String></ResourceDictionary>"
        );
        fs::write(root.join("Locales").join("K.TR.xaml"), body).unwrap();
        assert_eq!(entries(root, &TEST_TARGET, "TR").unwrap(), map(&[("K.B", "b")]));
    }

    #[test]
    fn placeholders_finds_numbered_and_named_ones_only() {
        assert_eq!(
            placeholders("{0} of {1} in %{bin} and %{count}"),
            set(&["{0}", "{1}", "%{bin}", "%{count}"])
        );
        assert_eq!(
            placeholders("no placeholder, a { brace } and {} and %{} and {x}"),
            set(&[])
        );
        assert_eq!(placeholders("{ {0}"), set(&["{0}"]));
        assert_eq!(placeholders("unterminated {0"), set(&[]));
        assert_eq!(placeholders("{0}{0}"), set(&["{0}"]));
    }

    #[test]
    fn check_language_reports_extra_keys_empty_texts_and_placeholder_differences() {
        let english = map(&[("A", "Open {0}"), ("B", "Move to %{bin}"), ("C", "Plain")]);
        let good = map(&[("A", "{0} aç"), ("C", "Düz")]);
        assert!(
            check_language(&english, &good).is_empty(),
            "a missing key falls back to English"
        );
        let bad = map(&[("A", "aç"), ("B", "%{bin} ve %{os}"), ("C", " "), ("D", "x")]);
        let messages: Vec<String> = check_language(&english, &bad)
            .into_iter()
            .map(|problem| format!("{} {}", problem.key, problem.message))
            .collect();
        assert_eq!(
            messages,
            [
                "A lacks the placeholder {0}",
                "B has the placeholder %{os} that English does not have",
                "C has an empty text",
                "D is not a key of the English file",
            ]
        );
    }

    #[test]
    fn missing_keys_lists_the_english_keys_a_rust_only_file_lacks() {
        let english = map(&[("A", "a"), ("B", "b")]);
        assert!(missing_keys(&english, &map(&[("A", "x"), ("B", "y")])).is_empty());
        let problems = missing_keys(&english, &map(&[("A", "x")]));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].key, "B");
    }

    #[test]
    fn english_text_in_a_translation_fails_unless_allowed() {
        let english = map(&[
            ("Plain", "Open the window"),
            ("Names", "Sucrose / Windows"),
            ("Digits", "{0} / %{count} - 42"),
            ("Loan", "Video"),
            ("Listed", "Reset"),
            ("Translated", "Close"),
        ]);
        let translation = english.clone();
        let mut translated = english.clone();
        translated.insert("Translated".to_owned(), "Kapat".to_owned());
        let none = BTreeSet::new();
        let failing = |other: &BTreeMap<String, String>, kept: &BTreeSet<String>, listed: &BTreeSet<String>| {
            english_left(&english, other, kept, listed, "review.yml", "de")
                .into_iter()
                .map(|problem| problem.key)
                .collect::<Vec<_>>()
        };
        // Allowance (a): names, placeholders, digits and punctuation never fail; the rest does.
        assert_eq!(
            failing(&translation, &none, &none),
            ["Listed", "Loan", "Plain", "Translated"]
        );
        // One failing case: a translated key passes, an English one fails with the review list named.
        assert_eq!(failing(&translated, &none, &none), ["Listed", "Loan", "Plain"]);
        let message = &english_left(&english, &translation, &none, &none, "review.yml", "de")[0].message;
        assert!(
            message.contains("is still the English text") && message.contains("same-as-english: de:"),
            "{message}"
        );
        assert!(message.contains("review.yml"), "{message}");
        // Allowance (b): the legacy file of the language keeps the text (the German Video).
        assert_eq!(failing(&translated, &set(&["Video"]), &none), ["Listed", "Plain"]);
        // Allowance (c): the key is listed under same-as-english.
        assert_eq!(
            failing(&translated, &set(&["Video"]), &set(&["Listed", "Plain"])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_text_with_only_names_placeholders_digits_and_punctuation_translates_to_itself() {
        for text in [
            "Sucrose",
            "Media Foundation / libVLC",
            "{0}",
            "%{count} %{bin}",
            "1.5 - 2",
            "...",
            "mpv, CEF, GIF",
        ] {
            assert!(translates_to_itself(text), "{text}");
        }
        for text in ["Open", "Sucrose settings", "%{count} themes", "Ünicode"] {
            assert!(!translates_to_itself(text), "{text}");
        }
    }

    #[test]
    fn kept_in_legacy_collects_the_texts_a_language_left_unchanged() {
        let english = map(&[("A", "Video"), ("B", "Library"), ("C", "Home")]);
        let german = map(&[("A", "Video"), ("B", "Bibliothek")]);
        assert_eq!(kept_in_legacy(&english, &german), set(&["Video"]));
    }

    #[test]
    fn a_flat_line_reads_back_what_quote_wrote() {
        for text in [
            "plain",
            "say \"hi\" \\ now\nnext\ttab",
            "caf\u{e9} \u{a9} \u{627}",
            "tab\u{1}ctl",
            "%{bin} {0}",
        ] {
            let line = format!("{}: {}", quote("Portal.Key"), quote(text));
            assert_eq!(
                parse_flat_line(&line),
                Some(("Portal.Key".to_owned(), text.to_owned())),
                "{text:?}"
            );
        }
        assert_eq!(parse_flat_line("# a comment"), None);
        assert_eq!(parse_flat_line(""), None);
        assert_eq!(parse_flat_line("\"unterminated: \"x\""), None);
    }

    #[test]
    fn the_review_list_round_trips_and_a_missing_list_is_empty() {
        let mut review = Review::default();
        review
            .marks
            .entry("tr".to_owned())
            .or_default()
            .insert("Portal.A".to_owned(), text_hash("a"));
        review
            .marks
            .entry("de".to_owned())
            .or_default()
            .insert("Portal.B".to_owned(), text_hash("b"));
        review
            .same_as_english
            .entry("de".to_owned())
            .or_default()
            .insert("Portal.Video".to_owned());
        let text = render_review(&review);
        assert!(text.contains("\ntr:\n  \"Portal.A\": \""), "{text}");
        assert!(text.contains("\n  de:\n    - \"Portal.Video\"\n"), "{text}");
        assert_eq!(parse_review(&text).unwrap(), review);
        assert_eq!(parse_review("").unwrap(), Review::default());
        assert!(parse_review("tr:\n  not a pair\n").is_err());
        let scratch = Scratch::new("nolist");
        let root = &scratch.0;
        assert_eq!(read_review(root, &TEST_TARGET).unwrap(), Review::default());
    }

    #[test]
    fn the_hash_of_a_text_is_its_sha256_in_lowercase_hex() {
        assert_eq!(
            text_hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn review_report_tells_a_changed_text_from_a_stale_key() {
        let english = map(&[("A", "a"), ("B", "b")]);
        let translations = BTreeMap::from([("tr".to_owned(), map(&[("A", "changed by a person"), ("B", "b-tr")]))]);
        let mut review = Review::default();
        let marks = review.marks.entry("tr".to_owned()).or_default();
        marks.insert("A".to_owned(), text_hash("the machine text"));
        marks.insert("B".to_owned(), text_hash("b-tr"));
        marks.insert("Gone".to_owned(), text_hash("x"));
        review
            .marks
            .entry("fr".to_owned())
            .or_default()
            .insert("A".to_owned(), text_hash("x"));
        review
            .same_as_english
            .entry("tr".to_owned())
            .or_default()
            .insert("Removed".to_owned());
        let (stale, reviewed) = review_report(&review, &english, &translations);
        assert_eq!(reviewed, ["tr: A"]);
        assert_eq!(stale.len(), 3, "{stale:?}");
        assert!(stale.iter().any(|line| line.starts_with("tr: Gone")), "{stale:?}");
        assert!(stale.iter().any(|line| line.starts_with("fr: A")), "{stale:?}");
        assert!(stale.iter().any(|line| line.starts_with("tr: Removed")), "{stale:?}");
    }

    #[test]
    fn review_mark_and_clear_edit_one_language_and_keep_the_same_as_english_entries() {
        let scratch = Scratch::new("review");
        let root = &scratch.0;
        fs::create_dir_all(root.join("out")).unwrap();
        fs::write(
            root.join("out").join("own.tr.yml"),
            "# c\n\"K.A\": \"a-tr\"\n\"K.B\": \"b-tr\"\n",
        )
        .unwrap();
        fs::write(
            root.join("out").join("review.yml"),
            "same-as-english:\n  tr:\n    - \"K.A\"\n",
        )
        .unwrap();
        review_edit(root, &TEST_TARGET, "TR", true).unwrap();
        let review = read_review(root, &TEST_TARGET).unwrap();
        assert_eq!(
            review.marks["tr"],
            BTreeMap::from([
                ("K.A".to_owned(), text_hash("a-tr")),
                ("K.B".to_owned(), text_hash("b-tr")),
            ])
        );
        review_edit(root, &TEST_TARGET, "TR", false).unwrap();
        let review = read_review(root, &TEST_TARGET).unwrap();
        assert!(review.marks.is_empty());
        assert_eq!(review.same_as_english["tr"], set(&["K.A"]));
        assert!(
            review_edit(root, &TEST_TARGET, "DE", true).is_err(),
            "no own.de.yml yet"
        );
    }

    #[test]
    fn the_setup_target_imports_the_undo_keys() {
        let root = workspace_root();
        for language in language::ALL {
            let path = legacy_path(&root, &SETUP, language.code());
            let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let keys = parse_flat(&text);
            for key in ["Undo.QuestionTitle", "Undo.QuestionMessage", "Undo.QuestionDescription"] {
                assert!(
                    keys.get(key).is_some_and(|text| !text.trim().is_empty()),
                    "{} has {key}",
                    language.code()
                );
            }
            assert_eq!(keys.len(), 3, "{}: only the Undo keys come in", language.code());
        }
    }

    #[test]
    fn every_target_has_its_own_review_file() {
        let root = workspace_root();
        let mut seen = BTreeSet::new();
        for target in TARGETS {
            assert!(seen.insert(target.review), "{}: the review file is shared", target.name);
            assert!(
                root.join(target.review).is_file(),
                "{}: {} exists",
                target.name,
                target.review
            );
            assert!(
                read_review(&root, target).is_ok(),
                "{}: the review file reads",
                target.name
            );
        }
    }

    #[test]
    fn every_generated_language_is_a_sound_subset_of_english() {
        let root = workspace_root();
        for target in TARGETS {
            let english = entries(&root, target, "EN").unwrap();
            for language in language::ALL {
                let texts = entries(&root, target, language.code()).unwrap();
                assert!(texts.len() <= english.len(), "{} {}", target.name, language.code());
                let found = check_language(&english, &texts);
                assert!(found.is_empty(), "{} {}: {found:?}", target.name, language.code());
                assert!(
                    texts.values().all(|text| !text.trim().is_empty()),
                    "{} {}",
                    target.name,
                    language.code()
                );
            }
        }
    }

    /// The Portal keys of Round D of phase 6 that have their English text only so far: the last translation plan of the
    /// round translates them and removes this filter again. Until then a Rust-only language file of the Portal or of the
    /// setup that lacks one of these keys is expected (the app shows the English text), and `--check` still reports it.
    const AWAITING_TRANSLATION: &[&str] = &[
        // 06-58: what the Remote Desktop and Virtualization rules cover on macOS.
        "Portal.PerformanceSettingPage.RemoteHint",
        "Portal.PerformanceSettingPage.VirtualHint",
        // 06-62
        "Portal.Permission.SystemAudio.Denied",
        "Portal.Permission.Reopen",
        // 06-69
        "Portal.Permission.InputMonitoring.Info",
        "Portal.Permission.InputMonitoring.Denied",
        "Portal.Permission.Accessibility.Info",
        "Portal.Permission.Accessibility.Grant",
        "Portal.Permission.Accessibility.On",
        "Portal.Permission.RevealDesktop.Info",
        // 06-71
        "Portal.Permission.LocalNetwork.Denied",
        "Portal.Permission.Folders.Denied",
        "Portal.Permission.Folders.MoveDenied",
        "Portal.Permission.Folders.Reload",
    ];

    /// Whether `problem` is the "is missing" report of a Portal or setup translation file for a key that `awaited` lists.
    fn is_awaiting_translation(problem: &str, awaited: &[&str]) -> bool {
        let Some((file, rest)) = problem.split_once(": ") else {
            return false;
        };
        // Only the report of a missing key; any other message about the key (a placeholder, the English text) still fails.
        let Some(key) = rest.strip_suffix(" is missing (a Rust-only language file has every key of the English file)")
        else {
            return false;
        };
        let Some(code) = ["sucrose.", "setup."]
            .iter()
            .find_map(|stem| file.strip_prefix(stem))
            .and_then(|rest| rest.strip_suffix(".yml"))
        else {
            return false;
        };
        let two_letters = code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_lowercase());
        two_letters && code != "en" && awaited.iter().any(|prefix| key.starts_with(prefix))
    }

    #[test]
    fn an_awaited_translation_is_told_from_any_other_problem() {
        let awaited = ["Portal.Example.New", "Setup.Example."];
        let missing = "is missing (a Rust-only language file has every key of the English file)";
        // A translation file of the Portal or of the setup lacking a listed key, whole or by prefix, is awaited.
        for line in [
            format!("sucrose.ar.yml: Portal.Example.New {missing}"),
            format!("sucrose.zh.yml: Portal.Example.New {missing}"),
            format!("setup.zh.yml: Setup.Example.Notice {missing}"),
            format!("setup.de.yml: Portal.Example.New {missing}"),
        ] {
            assert!(is_awaiting_translation(&line, &awaited), "{line}");
        }
        // Another file, another key, another message, a language that is not one, or a line without a file part is not.
        for line in [
            format!("service.ar.yml: Portal.Example.New {missing}"),
            format!("legacy.ar.yml: Portal.Example.New {missing}"),
            format!("sucrose.en.yml: Portal.Example.New {missing}"),
            format!("setup.en.yml: Setup.Example.Notice {missing}"),
            format!("sucrose.ar.yml: Portal.LibraryPage.TryAgain {missing}"),
            "sucrose.ar.yml: Portal.Example.New has an empty text".to_owned(),
            "sucrose.ar.yml: Portal.Example.New is the English text".to_owned(),
            "sucrose.ar.yml: Portal.Example.New lacks the placeholder {0}".to_owned(),
            format!("sucrose.arx.yml: Portal.Example.New {missing}"),
            format!("sucrose.a.yml: Portal.Example.New {missing}"),
            format!("sucrose.ar.yaml: Portal.Example.New {missing}"),
            format!("Portal.Example.New {missing}"),
            format!("apps/sucrose-portal/translation-review.yml: Portal.Example.New {missing}"),
        ] {
            assert!(!is_awaiting_translation(&line, &awaited), "{line}");
        }
    }

    #[test]
    fn the_committed_locale_files_have_no_problem() {
        let root = workspace_root();
        for target in TARGETS {
            let found: Vec<String> = problems(&root, target)
                .unwrap()
                .into_iter()
                .filter(|problem| !is_awaiting_translation(problem, AWAITING_TRANSLATION))
                .collect();
            assert!(found.is_empty(), "{}: {found:?}", target.name);
        }
        assert_eq!(info_problems(INFO_FILE), Vec::<String>::new());
    }

    /// The branch file is committed and read without git (CI checks out without the branch): 25 languages with the 16 keys each, the
    /// English and Turkish texts of the Enable row, and the generated Portal files carry them (the replaced Save does not).
    #[test]
    fn the_lock_screen_keys_come_from_the_committed_branch_file() {
        let root = workspace_root();
        let text = fs::read_to_string(root.join(BRANCH_FILE)).expect("the committed branch file");
        assert!(text.contains(LOCK_SCREEN_REV), "the header names the commit");
        let all = parse_branch_file(&text);
        assert_eq!(all.len(), 25);
        for language in language::ALL {
            let texts = all
                .get(language.code())
                .unwrap_or_else(|| panic!("{} has a section", language.code()));
            assert_eq!(texts.len(), BRANCH_KEYS, "{}", language.code());
            assert!(texts.contains_key(LOCK_SCREEN_CARD_KEY), "{}", language.code());
        }
        assert_eq!(
            all["EN"]["Portal.ThemeLockScreen.EnableTitle"],
            "Set as Lock Screen Wallpaper"
        );
        assert_eq!(
            all["TR"]["Portal.ThemeLockScreen.EnableTitle"],
            "Kilit Ekran\u{131} Duvar Ka\u{11f}\u{131}d\u{131} Yap"
        );
        for lang in ["EN", "TR"] {
            let generated = entries(&root, &PORTAL, lang).unwrap();
            assert_eq!(generated.get(LOCK_SCREEN_CARD_KEY), all[lang].get(LOCK_SCREEN_CARD_KEY));
            assert!(generated.contains_key("Portal.ThemeLockScreen.EnableTitle"));
            assert!(
                !generated.contains_key("Portal.ThemeLockScreen.Save"),
                "Save is a replaced key: the Portal words it itself"
            );
        }
    }

    #[test]
    fn a_language_without_a_text_gets_the_english_one() {
        let text = "# what the file is\n\
en:\n  \"NSFirst\": \"Sucrose's first\"\n  \"NSSecond\": \"Sucrose's second\"\n\
de:\n  \"NSFirst\": \"Das erste\"\n  \"NSSecond\": \"\"\n";

        let all = info_texts_of(text);

        assert_eq!(all.len(), language::ALL.len());
        for language in language::ALL {
            let texts = &all[language.locale()];
            let first = if language.locale() == "de" {
                "Das erste"
            } else {
                "Sucrose's first"
            };
            assert_eq!(texts.len(), 2, "{}", language.locale());
            assert_eq!(texts["NSFirst"], first, "{}", language.locale());
            assert_eq!(texts["NSSecond"], "Sucrose's second", "{}", language.locale());
        }
    }

    /// Whole texts for the questions, as the file writes them: every language of Sucrose with every key.
    fn whole_info_texts() -> String {
        language::ALL
            .iter()
            .map(|language| {
                let lines: String = INFO_TEXTS
                    .iter()
                    .map(|key| format!("  \"{key}\": \"{} {key}\"\n", language.locale()))
                    .collect();
                format!("{}:\n{lines}", language.locale())
            })
            .collect()
    }

    #[test]
    fn the_info_texts_are_whole_in_every_language() {
        assert_eq!(parse_branch_file(INFO_FILE).len(), language::ALL.len());
        assert_eq!(info_problems(INFO_FILE), Vec::<String>::new());
        assert_eq!(info_problems(&whole_info_texts()), Vec::<String>::new());
    }

    #[test]
    fn a_hole_in_the_info_texts_is_a_problem() {
        let whole = whole_info_texts();
        let line = |lang: &str, key: &str| format!("  \"{key}\": \"{lang} {key}\"\n");
        let [first, second, third] = [
            "NSAudioCaptureUsageDescription",
            "NSInputMonitoringUsageDescription",
            "NSMicrophoneUsageDescription",
        ];
        // Each hole alone, with the language and, where one is meant, the key that its report has to name.
        let german = whole.find("de:\n").expect("German");
        let greek = whole.find("el:\n").expect("Greek");
        let cases: [(&str, String, &[&str]); 9] = [
            (
                "a missing language",
                format!("{}{}", &whole[..german], &whole[greek..]),
                &["de", "has no section"],
            ),
            (
                "an unknown language",
                format!("{whole}zh-Hans:\n{}", line("zh-Hans", first)),
                &["zh-Hans", "not a language"],
            ),
            ("a language twice", format!("{whole}fr:\n"), &["fr", "twice"]),
            (
                "a key twice",
                whole.replace(&line("fr", first), &line("fr", first).repeat(2)),
                &["fr", first, "twice"],
            ),
            (
                "a missing text",
                whole.replace(&line("it", second), ""),
                &["it", second, "is missing"],
            ),
            (
                "an empty text",
                whole.replace(&line("ja", third), &format!("  \"{third}\": \" \"\n")),
                &["ja", third, "empty"],
            ),
            (
                "an unknown key",
                whole.replace("ko:\n", "ko:\n  \"NSNothingUsageDescription\": \"x\"\n"),
                &["ko", "NSNothingUsageDescription", "not a key"],
            ),
            (
                "a still English text",
                whole.replace(&line("pl", first), &format!("  \"{first}\": \"en {first}\"\n")),
                &["pl", first, "English"],
            ),
            (
                "a quote that ends the text early",
                whole.replace(&line("tr", first), &format!("  \"{first}\": \"say \"this\" now\"\n")),
                &["line", "not understood"],
            ),
        ];
        for (what, text, named) in cases {
            assert_ne!(text, whole, "{what}: the hole is there");
            let found = info_problems(&text);
            assert!(
                found
                    .iter()
                    .any(|problem| named.iter().all(|part| problem.contains(part))),
                "{what}: {found:?}"
            );
        }
        assert_eq!(
            info_problems(&whole.replace("\n", "\r\n")),
            Vec::<String>::new(),
            "a CRLF checkout"
        );
    }

    #[test]
    fn a_branch_file_round_trips_through_its_text() {
        let mut texts = BTreeMap::new();
        texts.insert(
            "Portal.ThemeLockScreen.Title".to_owned(),
            "Lock \"Screen\" \\ {0}".to_owned(),
        );
        let mut all = BTreeMap::new();
        all.insert("EN".to_owned(), texts.clone());
        all.insert("TR".to_owned(), texts);
        let text = render_branch_file(&all);
        assert!(text.starts_with("# The lock screen texts"), "{text}");
        assert_eq!(parse_branch_file(&text), all);
    }

    /// Opt-in: the committed branch file is what the pinned commit holds. It needs git and the commit of the unmerged branch, so
    /// CI and `cargo test` skip it.
    #[test]
    #[ignore = "reads the pinned commit of the unmerged branch with git show"]
    fn the_committed_branch_file_equals_the_pinned_commit() {
        let root = workspace_root();
        let committed = fs::read_to_string(root.join(BRANCH_FILE)).expect("the committed branch file");
        let fresh = render_branch_file(&branch_texts_from_git(&root).expect("git show of the pinned commit"));
        assert_eq!(committed.replace("\r\n", "\n"), fresh);
    }

    /// The tray names the rule that holds a wallpaper with `Service.Condition.<X>` (the service's own file), the Portal's
    /// card tooltip and rule banner with the title of its Performance row, the legacy `Portal.PerformanceSettingPage.<X>`.
    /// Both name one rule, so in every language with a service file they are the same words, apart from case, a hyphen or a
    /// space inside a compound and the Arabic and Hebrew vowel marks the machine translations leave out. Each exception
    /// is named with its reason.
    #[test]
    fn the_tray_names_a_rule_with_the_title_of_its_performance_row() {
        const EXCEPTIONS: &[(&str, &str, &str)] = &[
            // The legacy titles of Sleep and Battery Saver are both "Energiesparmodus"; the tray tells the two apart.
            ("DE", "BatterySaver", "Akkusparmodus"),
            // The legacy title "Λειτουργία Πλήρης Οθόνης" has the nominative where Greek needs the genitive.
            ("EL", "FullScreen", "Λειτουργία πλήρους οθόνης"),
            // The legacy French title reads "Mode Plein Ècran" (a grave accent on the capital E, a typo); the tray spells it.
            ("FR", "FullScreen", "Mode Plein Écran"),
            // The legacy Japanese file holds the Italian text "Utilizzo GPU" for this row (a defect of the legacy file).
            ("JA", "Graphic", "GPU 使用率"),
        ];
        fn plain(text: &str) -> String {
            text.chars()
                .filter(|c| {
                    !matches!(
                        *c,
                        '\u{0591}'..='\u{05C7}' | '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}'
                    )
                })
                .map(|c| if c == '-' { ' ' } else { c })
                .collect::<String>()
                .to_lowercase()
        }
        let root = workspace_root();
        let mut compared = 0;
        for language in language::ALL {
            let code = language.code();
            let Some(service) = read_rust_only(&root, &SERVICE, code).unwrap() else {
                continue;
            };
            let legacy = parse_flat(&fs::read_to_string(legacy_path(&root, &PORTAL, code)).unwrap());
            for (key, name) in &service {
                let Some(condition) = key.strip_prefix("Service.Condition.") else {
                    continue;
                };
                let title = legacy
                    .get(&format!("Portal.PerformanceSettingPage.{condition}"))
                    .unwrap_or_else(|| panic!("{code}: {condition} has no Performance row"));
                match EXCEPTIONS
                    .iter()
                    .find(|(lang, rule, _)| *lang == code && *rule == condition)
                {
                    Some((_, _, kept)) => {
                        assert_eq!(name, kept, "{code} {condition}: the exception names another text")
                    }
                    None => assert_eq!(
                        plain(name),
                        plain(title),
                        "{code} {condition}: the tray says {name:?}, the Performance row {title:?}"
                    ),
                }
                compared += 1;
            }
        }
        assert!(compared >= 15, "English alone has 15 conditions");
    }

    /// The Polish status bar names the renderer processes with the noun of the Polish service texts ("moduł renderujący"),
    /// not with "silnik", the Polish word for an engine (legacy `Portal.Area.Engines` "Silniki"), so the memory breakdown
    /// keeps the engine and the renderer apart as English does. The service texts decline the noun, so stems are compared.
    #[test]
    fn the_polish_portal_names_the_renderer_with_the_word_of_the_service_texts() {
        let root = workspace_root();
        let portal = read_rust_only(&root, &PORTAL, "PL")
            .unwrap()
            .expect("sucrose.pl.yml exists");
        let service = read_rust_only(&root, &SERVICE, "PL")
            .unwrap()
            .expect("service.pl.yml exists");
        let legacy = parse_flat(&fs::read_to_string(legacy_path(&root, &PORTAL, "PL")).unwrap());
        assert!(legacy["Portal.Area.Engines"].to_lowercase().starts_with("silnik"));
        let label = portal["Portal.StatusBar.MemoryRenderer"].to_lowercase();
        assert!(
            !label.contains("silnik"),
            "the renderer label {label:?} names an engine"
        );
        for text in [
            label,
            service["Service.Reason.NoRendererStarted"].to_lowercase(),
            service["Service.Engine.BuiltInGif"].to_lowercase(),
        ] {
            assert!(text.contains("moduł") && text.contains("renderując"), "{text}");
        }
    }

    /// The generated files of every target, the Portal's and the service's, are the ones the task writes now: a file that
    /// was edited by hand, or not generated again after its source changed, fails here and so in `cargo test` and CI.
    #[test]
    fn the_committed_legacy_files_are_the_generated_ones() {
        let root = workspace_root();
        for target in TARGETS {
            for language in language::ALL {
                let (yaml, _) = generate(&root, target, language.code()).unwrap();
                let committed = fs::read_to_string(legacy_path(&root, target, language.code())).unwrap();
                assert_eq!(
                    committed.replace("\r\n", "\n"),
                    yaml,
                    "the {} target, {}: run cargo xtask localize",
                    target.name,
                    language.code()
                );
            }
        }
    }

    #[test]
    fn languages_names_one_of_the_25_or_all() {
        assert_eq!(languages("all").unwrap().len(), 25);
        assert_eq!(languages("tr").unwrap(), ["TR"]);
        assert_eq!(languages("TR").unwrap(), ["TR"]);
        assert!(languages("FA").is_err());
    }
}

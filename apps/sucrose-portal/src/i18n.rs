//! Localization helpers over rust-i18n (D-20, D-015).
//!
//! Every user-visible Portal string is a key of `locales/legacy.en.yml` (generated, legacy key names) or of
//! `locales/sucrose.en.yml` (keys new in Phase 3). Pages call these helpers; a key added later goes into
//! `sucrose.en.yml` and into [`REQUIRED_KEYS`].

use gpui_kit::base::LayoutDirection;
use gpui_kit::{App, SharedString};
use sucrose_core::language::{Direction, Language, Source};

use crate::theme::{self, Run, bidi_wrap, strip_bidi_controls};

/// The language to start in and where it came from: the stored code when it is one of the 25 languages, else the OS UI
/// language when it is one of them, else English. A stored code outside the 25 counts as unset.
pub fn start_language(stored: Option<&str>, os: Option<String>) -> (Language, Source) {
    Language::effective(stored, os.as_deref())
}

/// Makes `language` the language of every text and the layout direction of every window (Arabic and Hebrew mirror),
/// and logs it. `source` says where the choice came from.
///
/// The locale of rust-i18n is a process-wide setting, which the parallel tests of this crate would share; a test build
/// keeps it per thread instead (see [`test_log`]), the rest of the function is the same.
pub fn apply_language(language: Language, source: Source, cx: &mut App) {
    cx.set_global(AppliedLanguage(language));
    #[cfg(not(test))]
    rust_i18n::set_locale(language.locale());
    #[cfg(test)]
    test_log::set_locale(language.locale());
    let direction = language.direction();
    match direction {
        Direction::Ltr => LayoutDirection::Ltr,
        Direction::Rtl => LayoutDirection::Rtl,
    }
    .set_global(cx);
    cx.refresh_windows();
    tracing::info!(code = language.locale(), direction = ?direction, source = %source, "language applied");
}

/// The language the Portal shows now, kept as a global so a page built later starts on it.
struct AppliedLanguage(Language);

impl gpui_kit::Global for AppliedLanguage {}

/// The language applied last; English before the first [`apply_language`].
pub fn applied_language(cx: &App) -> Language {
    cx.try_global::<AppliedLanguage>()
        .map_or(sucrose_core::language::ENGLISH, |applied| applied.0)
}

/// Whether the Portal has texts for `language`: its locale is among the locales compiled into the binary. A language
/// without them cannot be applied (the UI would stay on the previous one).
pub fn language_available(language: Language) -> bool {
    #[cfg(test)]
    if test_log::lacks(language.locale()) {
        return false;
    }
    rust_i18n::available_locales!()
        .iter()
        .any(|locale| locale.as_ref() == language.locale())
}

/// The locale the texts are looked up in now.
pub fn applied_locale() -> String {
    #[cfg(test)]
    if let Some(locale) = test_log::locale() {
        return locale;
    }
    rust_i18n::locale().to_string()
}

/// The text of `key` in the locale in use.
fn lookup(key: &str) -> String {
    #[cfg(test)]
    if let Some(locale) = test_log::locale() {
        return rust_i18n::t!(key, locale = locale.as_str()).into_owned();
    }
    rust_i18n::t!(key).into_owned()
}

/// The English text of `key`: what a language that has no text for the key shows instead (the fallback of the locale files).
fn english(key: &str) -> String {
    rust_i18n::t!(key, locale = "en").into_owned()
}

/// `text` of `key` as the right-to-left layout draws it (UI-SPEC Mixed-direction text): a sentence that is the English
/// text of the key (the fallback of a language without it) is one left-to-right run, every other text one right-to-left
/// run, so a period or a number at its end stays on the side it belongs to. The runs are Unicode embeddings
/// ([`theme::bidi_wrap`]); DirectWrite ignores the isolates (`docs/GPUI.md` limit 2). A template without a letter of
/// its own is no English sentence, whatever language it was found in: it follows the layout, so the parts filled into it
/// stand in reading order. A left-to-right language is not touched.
pub(crate) fn isolate_sentence(key: &str, text: String, template: &str) -> String {
    if !theme::direction().is_rtl() {
        return text;
    }
    let run = if template == english(key) && has_own_letters(template) {
        Run::Ltr
    } else {
        Run::Rtl
    };
    bidi_wrap(&text, run)
}

/// Whether `template` has a letter of its own outside its `%{name}` placeholders. One that has none (placeholders and
/// punctuation only, such as "%{use} (%{state}): %{condition}") reads the same in every language.
fn has_own_letters(template: &str) -> bool {
    let mut rest = template;
    while let Some(start) = rest.find("%{") {
        if rest[..start].chars().any(char::is_alphabetic) {
            return true;
        }
        rest = rest[start..].split_once('}').map_or("", |(_, after)| after);
    }
    rest.chars().any(char::is_alphabetic)
}

/// A line put together outside one translated sentence (the texts of several keys with punctuation between them, a label
/// and its value) as a right-to-left layout draws it: one right-to-left run, so its parts follow each other from the
/// right, the way they are read. Without it each part is a run of its own in GPUI's left-to-right paragraph and the
/// parts stand in the reverse order. A left-to-right language is not touched. A line break ends a run, so a text of several
/// lines is wrapped line by line.
pub fn composed_line(line: &str) -> String {
    if theme::direction().is_rtl() {
        bidi_wrap(line, Run::Rtl)
    } else {
        line.to_owned()
    }
}

/// `value` as it stands inside a right-to-left sentence or line: cleaned of bidirectional controls and embedded in the
/// direction of its first letter, so a number, a size, a version, a path or a theme title never reorders what is around it
/// and cannot close the run early (T-05-04). [`tr_with`] does this to each of its values; a line built another way
/// ([`composed_line`]) uses it for the values it carries. A left-to-right language is not touched.
///
/// Not for a value that continues a Latin token of the sentence, as the version after the "v" of "v{0}": as plain digits
/// after the letter the value is one left-to-right token with it. A run of its own there gains nothing, and in a text
/// system that honours isolates an isolate after a left-to-right letter that ends a right-to-left sentence is placed on
/// the far side of that letter (UAX #9, rules N1 and N2), which would draw "26.11.22.1v".
pub fn isolated_value(value: &str) -> String {
    if theme::direction().is_rtl() {
        bidi_wrap(&strip_bidi_controls(value), Run::FirstStrong)
    } else {
        value.to_owned()
    }
}

/// The opening and closing mark of a pseudo-locale text: a clipped end shows which side was cut.
#[cfg(any(test, feature = "pseudo-locale"))]
const PSEUDO_OPEN: char = '\u{27E6}';
#[cfg(any(test, feature = "pseudo-locale"))]
const PSEUDO_CLOSE: char = '\u{27E7}';

/// `text` for the pseudo-locale build: padded with `~` to 140% of its character count (rounded up), between `⟦` and `⟧`.
/// The padding counts as part of the text, so a container that is too narrow for German shows its end mark cut off.
#[cfg(any(test, feature = "pseudo-locale"))]
fn pad_pseudo(text: &str) -> String {
    let length = text.chars().count();
    // Whole numbers only: 140% is 7 fifths, rounded up.
    let padded = (length * 7).div_ceil(5);
    let mut out = String::with_capacity(padded + 8);
    out.push(PSEUDO_OPEN);
    out.push_str(text);
    out.extend(std::iter::repeat_n('~', padded - length));
    out.push(PSEUDO_CLOSE);
    out
}

/// The text of a key in the current locale. In a right-to-left language the text is an embedded run (see
/// [`isolate_sentence`]). The pseudo-locale build (cargo feature `pseudo-locale`) shows the padded English text instead.
pub fn tr(key: &str) -> SharedString {
    #[cfg(not(feature = "pseudo-locale"))]
    let text = lookup(key);
    #[cfg(feature = "pseudo-locale")]
    let text = pad_pseudo(&english(key));
    let text = isolate_sentence(key, text.clone(), &text);
    #[cfg(test)]
    test_log::note(key, &text);
    SharedString::from(text)
}

/// The text of a key as the label of a control: without the trailing colon the legacy labels carry, otherwise what [`tr`]
/// returns.
pub fn tr_label(key: &str) -> SharedString {
    #[cfg(not(feature = "pseudo-locale"))]
    let template = lookup(key);
    #[cfg(feature = "pseudo-locale")]
    let template = english(key);
    let label = label_of(key, &template);
    #[cfg(test)]
    test_log::note(key, &label);
    SharedString::from(label)
}

/// `template`, the text of `key`, as a label. The colon goes before the text is wrapped: in a right-to-left language
/// the last character of a wrapped text is the mark that closes its run, so a colon could not be found at its end
/// afterwards. The run is still chosen by the whole text of the key, so an English fallback stays a left-to-right run.
fn label_of(key: &str, template: &str) -> String {
    let label = template.trim_end().trim_end_matches(':').trim_end();
    #[cfg(not(feature = "pseudo-locale"))]
    let label = label.to_owned();
    #[cfg(feature = "pseudo-locale")]
    let label = pad_pseudo(label);
    isolate_sentence(key, label, template)
}

/// The text of a key in the current locale as it is, without the runs [`tr`] adds in a right-to-left language: for what
/// leaves the window as plain text, such as the clipboard.
pub fn tr_plain(key: &str) -> String {
    lookup(key)
}

/// The text of a key with its `%{name}` placeholders filled from `args` (name, value). In a right-to-left language each value
/// is cleaned of bidirectional controls and embedded in the direction of its first letter, so a number, a version, a path
/// or a theme title never reorders the sentence around it (T-05-04), and the sentence is an embedded run like [`tr`]'s.
pub fn tr_with(key: &str, args: &[(&str, &str)]) -> SharedString {
    #[cfg(not(feature = "pseudo-locale"))]
    let text = lookup(key);
    #[cfg(feature = "pseudo-locale")]
    let text = english(key);
    let names: Vec<&str> = args.iter().map(|(name, _)| *name).collect();
    let values: Vec<String> = args.iter().map(|(_, value)| isolated_value(value)).collect();
    let filled = rust_i18n::replace_patterns(&text, &names, &values);
    // The padding comes after the placeholders are filled, so it is 140% of the text that is drawn.
    #[cfg(feature = "pseudo-locale")]
    let filled = pad_pseudo(&filled);
    let filled = isolate_sentence(key, filled, &text);
    #[cfg(test)]
    test_log::note(key, &filled);
    SharedString::from(filled)
}

/// What the GPUI tests read: the locale of the thread and a log of every text [`tr`] and [`tr_with`] produced. A test can
/// also take the texts of one locale away from its thread.
#[cfg(test)]
pub mod test_log {
    use std::cell::RefCell;

    thread_local! {
        static LOCALE: RefCell<Option<String>> = const { RefCell::new(None) };
        static LOG: RefCell<Option<Vec<(String, String)>>> = const { RefCell::new(None) };
        static WITHOUT: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// Gives the locale that [`without`] took away back to the thread when it is dropped.
    pub struct Without;

    impl Drop for Without {
        fn drop(&mut self) {
            WITHOUT.with(|slot| *slot.borrow_mut() = None);
        }
    }

    /// Takes the texts of `locale` away from this thread until the guard is dropped. Every locale file is compiled in,
    /// so this is how a test meets a language that cannot be applied.
    #[must_use]
    pub fn without(locale: &str) -> Without {
        WITHOUT.with(|slot| *slot.borrow_mut() = Some(locale.to_owned()));
        Without
    }

    /// Whether a test took the texts of `locale` away from this thread.
    pub fn lacks(locale: &str) -> bool {
        WITHOUT.with(|slot| slot.borrow().as_deref() == Some(locale))
    }

    /// Makes `locale` the locale of this thread only, which `apply_language` does in a test build.
    pub fn set_locale(locale: &str) {
        LOCALE.with(|slot| *slot.borrow_mut() = Some(locale.to_owned()));
    }

    /// The locale of this thread, when a test set one.
    pub fn locale() -> Option<String> {
        LOCALE.with(|slot| slot.borrow().clone())
    }

    /// Starts recording: clears the list and keeps every (key, text) pair produced from now on.
    pub fn start() {
        LOG.with(|log| *log.borrow_mut() = Some(Vec::new()));
    }

    /// The (key, text) pairs produced since [`start`], in order; the log keeps running.
    pub fn take() -> Vec<(String, String)> {
        LOG.with(|log| log.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default())
    }

    /// Records one produced text while the log runs.
    pub fn note(key: &str, text: &str) {
        LOG.with(|log| {
            if let Some(list) = log.borrow_mut().as_mut() {
                list.push((key.to_owned(), text.to_owned()));
            }
        });
    }
}

/// The text of a counted message: `key` for any count but one, `<key>One` for exactly one; `%{count}` is filled in.
pub fn tr_count(key: &str, count: usize) -> SharedString {
    tr_count_with(key, count, &[])
}

/// Like [`tr_count`], with further `%{name}` placeholders filled from `args`.
pub fn tr_count_with(key: &str, count: usize, args: &[(&str, &str)]) -> SharedString {
    let number = count.to_string();
    let mut all = vec![("count", number.as_str())];
    all.extend_from_slice(args);
    if count == 1 {
        tr_with(&format!("{key}One"), &all)
    } else {
        tr_with(key, &all)
    }
}

/// Every key the Portal uses in Phase 3: the legacy keys of the UI-SPEC String Inventory that are shown, and all new keys.
/// A test fails when one does not resolve, and when `sucrose.en.yml` has a key that is not listed here.
pub const REQUIRED_KEYS: &[&str] = &[
    // Legacy keys (legacy.en.yml).
    "Portal.Release",
    "Portal.Copyright",
    "Portal.MainWindow.Title",
    "Portal.MainWindow.MenuOther",
    "Portal.Area.Developer",
    "Portal.Area.Priority",
    "Portal.Area.Data",
    "Portal.Area.Hook",
    "Portal.OtherSettingPage.DiscordHook",
    "Portal.OtherSettingPage.DiscordHook.Description",
    "Portal.OtherSettingPage.DiscordHook.DiscordRefresh",
    "Portal.OtherSettingPage.DiscordHook.DiscordDelay",
    "Portal.OtherSettingPage.ReportData",
    "Portal.OtherSettingPage.ReportData.Description",
    "Portal.OtherSettingPage.StatisticsData",
    "Portal.OtherSettingPage.StatisticsData.Description",
    "Portal.OtherSettingPage.Agent",
    "Portal.OtherSettingPage.Agent.Description",
    "Portal.OtherSettingPage.Developer",
    "Portal.OtherSettingPage.Developer.Description",
    "Portal.OtherSettingPage.Developer.DeveloperMode",
    "Portal.OtherSettingPage.Developer.DeveloperPort",
    "Portal.OtherSettingPage.Developer.DeveloperHint",
    "Portal.MainWindow.MenuLibrary",
    "Portal.MainWindow.MenuGeneral",
    "Portal.MainWindow.MenuPersonal",
    "Portal.MainWindow.MenuBackTip",
    "Portal.MainWindow.MenuSettingTip",
    "Portal.MainWindow.MenuHelp",
    "Portal.MainWindow.MenuAbout",
    "Portal.MainWindow.MenuHelpTip",
    "Portal.MainWindow.MenuAboutTip",
    "Portal.MainWindow.SearchBoxHint",
    "Portal.MainWindow.SearchBoxTip",
    "Portal.MainWindow.MenuDarkTip",
    "Portal.MainWindow.MenuLightTip",
    "Portal.MainWindow.MenuPremiumStoreTip",
    "Portal.MainWindow.MenuOtherOptionsTip",
    "Portal.EmptyLibraryPage.TitleText",
    "Portal.EmptyLibraryPage.DescriptionText",
    "Portal.SearchLibraryPage.TitleText",
    "Portal.SearchLibraryPage.DescriptionText",
    "Portal.LibraryCard.VersionTip",
    "Portal.LibraryCard.MenuUse",
    "Portal.LibraryCard.Closed",
    "Portal.LibraryCard.Paused",
    "Portal.LibraryCard.Selected",
    "Portal.LibraryCard.Incompatible",
    "Portal.Pagination.PageJump",
    "Portal.TrayIcon.Title",
    "Portal.TrayIcon.Message",
    "Portal.TrayIcon.Close",
    "Portal.OtherHelp.Title",
    "Portal.OtherHelp.Close",
    "Portal.OtherHelp.WebPage",
    "Portal.OtherHelp.WebPage.Description",
    "Portal.OtherHelp.Documentation",
    "Portal.OtherHelp.Documentation.Description",
    "Portal.OtherHelp.Repository",
    "Portal.OtherHelp.Repository.Description",
    "Portal.OtherHelp.Discussions",
    "Portal.OtherHelp.Discussions.Description",
    "Portal.OtherHelp.Report",
    "Portal.OtherHelp.Report.Description",
    "Portal.OtherAbout.Title",
    "Portal.OtherAbout.About",
    "Portal.OtherAbout.Close",
    "Portal.OtherAbout.Update",
    "Portal.OtherAbout.Update.Notes",
    "Portal.OtherAbout.Contributors",
    "Portal.OtherAbout.TermsOfService",
    "Portal.OtherAbout.PrivacyPolicy",
    "Portal.OtherAbout.CodeOfConduct",
    "Portal.GeneralSettingPage.ApplicationLanguage",
    "Portal.GeneralSettingPage.ApplicationLanguage.Description",
    "Portal.GeneralSettingPage.ApplicationStartup",
    "Portal.GeneralSettingPage.ApplicationStartup.Description",
    "Portal.GeneralSettingPage.ApplicationStartup.Startup.None",
    "Portal.GeneralSettingPage.ApplicationStartup.Startup.Normal",
    "Portal.GeneralSettingPage.ApplicationStartup.Startup.Priority",
    "Portal.GeneralSettingPage.ApplicationStartup.Startup.Scheduler",
    "Portal.GeneralSettingPage.NotifyIcon",
    "Portal.GeneralSettingPage.NotifyIcon.Description",
    "Portal.GeneralSettingPage.NotifyIcon.Notify.Show",
    "Portal.GeneralSettingPage.NotifyIcon.Notify.Hide",
    "Portal.GeneralSettingPage.NotifyIcon.NotifyExit",
    "Portal.GeneralSettingPage.WindowBackdrop",
    "Portal.GeneralSettingPage.WindowBackdrop.Description",
    "Portal.GeneralSettingPage.WindowBackdrop.BackdropOpacity",
    "Portal.GeneralSettingPage.WindowBackdrop.BackdropStretch",
    "Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Select",
    "Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Access",
    "Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Lock",
    "Portal.GeneralSettingPage.PrivateLibrary",
    "Portal.GeneralSettingPage.PrivateLibrary.Description",
    "Portal.GeneralSettingPage.PrivateLibrary.LibraryMove",
    "Portal.GeneralSettingPage.PrivateLibrary.LibraryLocation.Empty",
    "Portal.GeneralSettingPage.PrivateLibrary.LibraryLocation.Access",
    "Portal.GeneralSettingPage.PrivateLibrary.LibraryLocation.Move",
    "Portal.PersonalSettingPage.Delete",
    "Portal.PersonalSettingPage.Preview",
    "Portal.PersonalSettingPage.Preview.Description",
    "Portal.PersonalSettingPage.Preview.LibraryPreview",
    "Portal.PersonalSettingPage.Preview.LibraryPreviewHide",
    "Portal.PersonalSettingPage.Adaptive",
    "Portal.PersonalSettingPage.Adaptive.Description",
    "Portal.PersonalSettingPage.Adaptive.AdaptiveMargin",
    "Portal.PersonalSettingPage.Adaptive.AdaptiveLayout",
    "Portal.PersonalSettingPage.Sort",
    "Portal.PersonalSettingPage.Sort.Description",
    "Portal.PersonalSettingPage.Sort.SortMode",
    "Portal.PersonalSettingPage.Sort.SortKind",
    "Portal.PersonalSettingPage.Library",
    "Portal.PersonalSettingPage.Library.Description",
    "Portal.Enum.WindowBackdropType.None",
    "Portal.Enum.WindowBackdropType.Mica",
    "Portal.Enum.WindowBackdropType.Acrylic",
    "Portal.Enum.WindowBackdropType.Tabbed",
    "Portal.Enum.Stretch.None",
    "Portal.Enum.Stretch.Fill",
    "Portal.Enum.Stretch.Uniform",
    "Portal.Enum.Stretch.UniformToFill",
    "Portal.Enum.SortModeType.Name",
    "Portal.Enum.SortModeType.Creation",
    "Portal.Enum.SortModeType.Modification",
    "Portal.Enum.SortKindType.Ascending",
    "Portal.Enum.SortKindType.Descending",
    // New in Phase 3 (sucrose.en.yml).
    "Portal.LibraryPage.LoadError.Title",
    "Portal.LibraryPage.LoadError.Body",
    "Portal.LibraryPage.TryAgain",
    "Portal.LibraryPage.ChangeLocation",
    "Portal.Pagination.Previous",
    "Portal.Pagination.Next",
    "Portal.LibraryPage.Preparing",
    "Portal.LibraryPage.CorruptMoved",
    "Portal.LibraryPage.CorruptMovedOne",
    "Portal.Bin.RecycleBin",
    "Portal.Bin.Trash",
    "Portal.Connection.Connecting",
    "Portal.Connection.Lost",
    "Portal.Connection.Failed",
    "Portal.Connection.TryAgain",
    "Portal.Connection.Unavailable",
    "Portal.LibraryCard.UseFailed",
    "Portal.LibraryCard.UnsupportedType",
    "Portal.LibraryCard.NoEngine",
    "Portal.LibraryCard.MonitorBadge",
    "Portal.LibraryCard.MonitorBadgeAll",
    "Portal.LibraryCard.MonitorBadgeAllLabel",
    "Portal.LibraryCard.MonitorBadgeMore",
    "Portal.LibraryCard.MonitorBadgeMoreOne",
    "Portal.MainWindow.MenuWallpaper",
    "Portal.Area.Extensions",
    "Portal.Area.Engines",
    "Portal.WallpaperSettingPage.GifPlayer",
    "Portal.WallpaperSettingPage.GifPlayer.Description",
    "Portal.WallpaperSettingPage.VideoPlayer",
    "Portal.WallpaperSettingPage.VideoPlayer.Description",
    "Portal.WallpaperSettingPage.UrlPlayer",
    "Portal.WallpaperSettingPage.UrlPlayer.Description",
    "Portal.WallpaperSettingPage.WebPlayer",
    "Portal.WallpaperSettingPage.WebPlayer.Description",
    "Portal.WallpaperSettingPage.YouTubePlayer",
    "Portal.WallpaperSettingPage.YouTubePlayer.Description",
    "Portal.WallpaperSettingPage.ApplicationPlayer",
    "Portal.WallpaperSettingPage.ApplicationPlayer.Description",
    "Portal.WallpaperSettingPage.ScreenLayout",
    "Portal.WallpaperSettingPage.ScreenLayout.Description",
    "Portal.WallpaperSettingPage.StretchMode",
    "Portal.WallpaperSettingPage.StretchMode.Description",
    "Portal.Enum.ScreenType.WorkingArea",
    "Portal.Enum.ScreenType.DisplayBound",
    "Portal.StatusBar.Copied",
    "Portal.StatusBar.CopyFailed",
    "Portal.StatusBar.MemoryTotal",
    "Portal.StatusBar.MemoryService",
    "Portal.StatusBar.MemoryRenderer",
    "Portal.StatusBar.MemoryPortal",
    "Portal.GeneralSettingPage.ThemeMode",
    "Portal.GeneralSettingPage.ThemeMode.Description",
    "Portal.GeneralSettingPage.ThemeMode.Light",
    "Portal.GeneralSettingPage.ThemeMode.Dark",
    "Portal.GeneralSettingPage.ThemeMode.System",
    "Portal.GeneralSettingPage.PrivateLibrary.ConfirmTitle",
    "Portal.GeneralSettingPage.PrivateLibrary.ConfirmBody",
    "Portal.GeneralSettingPage.PrivateLibrary.ConfirmLegacy",
    "Portal.GeneralSettingPage.PrivateLibrary.Confirm",
    "Portal.GeneralSettingPage.PrivateLibrary.KeepLocation",
    "Portal.GeneralSettingPage.PrivateLibrary.NoAccess",
    "Portal.GeneralSettingPage.PrivateLibrary.Nested",
    "Portal.GeneralSettingPage.PrivateLibrary.Missing",
    "Portal.GeneralSettingPage.PrivateLibrary.Busy",
    "Portal.GeneralSettingPage.PrivateLibrary.MoveFailed",
    "Portal.GeneralSettingPage.ApplicationStartup.LegacyEntry",
    "Portal.GeneralSettingPage.ApplicationStartup.Warning.Close",
    "Portal.GeneralSettingPage.ApplicationStartup.PriorityConfirmTitle",
    "Portal.GeneralSettingPage.ApplicationStartup.PriorityConfirmBody",
    "Portal.GeneralSettingPage.ApplicationStartup.PriorityConfirm",
    "Portal.GeneralSettingPage.ApplicationStartup.PriorityNote",
    "Portal.GeneralSettingPage.ApplicationStartup.DisabledByOs",
    "Portal.GeneralSettingPage.ApplicationStartup.BackgroundOff",
    "Portal.Permission.OpenSettings",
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
    "Portal.GeneralSettingPage.NotifyIcon.Mac.Title",
    "Portal.GeneralSettingPage.NotifyIcon.Mac.Description",
    "Portal.GeneralSettingPage.NotifyIcon.Mac.NotifyExit",
    "Portal.GeneralSettingPage.NotifyIcon.Mac.Hidden",
    "Portal.PerformanceSettingPage.LowPowerHint",
    "Portal.PerformanceSettingPage.RemoteHint",
    "Portal.PerformanceSettingPage.VirtualHint",
    "Portal.GeneralSettingPage.ApplicationStartup.NoEntry",
    "Portal.GeneralSettingPage.ApplicationStartup.TaskDisabled",
    "Portal.GeneralSettingPage.ApplicationStartup.NoTask",
    "Portal.GeneralSettingPage.ApplicationStartup.UacRefused",
    "Portal.GeneralSettingPage.ApplicationStartup.UacRefusedLeave",
    "Portal.GeneralSettingPage.ApplicationStartup.SchedulerFailed",
    "Portal.GeneralSettingPage.ApplicationStartup.EntryNotKept",
    "Portal.GeneralSettingPage.WindowBackdrop.RequiresWin11",
    "Portal.GeneralSettingPage.WindowBackdrop.Unavailable",
    "Portal.GeneralSettingPage.WindowBackdrop.ImageMissing",
    "Portal.PersonalSettingPage.Delete.Description",
    "Portal.PersonalSettingPage.Delete.DeleteHint",
    "Portal.Setting.SaveFailed",
    "Portal.WallpaperSettingPage.NotSupported",
    "Portal.WallpaperSettingPage.DesktopIcons.Hint",
    "Portal.WallpaperSettingPage.DesktopIcons.HintMac",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideTitle",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideBody",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideButton",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideKeep",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowTitle",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowBody",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowButton",
    "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowKeep",
    "Portal.WallpaperSettingPage.BackgroundImage.Failed",
    "Portal.WallpaperSettingPage.BackgroundImage.Aerial.Title",
    "Portal.WallpaperSettingPage.BackgroundImage.Aerial.Body",
    "Portal.WallpaperSettingPage.BackgroundImage.Aerial.TurnOn",
    "Portal.WallpaperSettingPage.BackgroundImage.Aerial.KeepOff",
    "Portal.WallpaperSettingPage.BackgroundImage.LockHint",
    "Portal.WallpaperSettingPage.BackgroundImage.PreviousUnknown",
    "Portal.WallpaperSettingPage.BackgroundImage.Failed.Os",
    "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow.Os",
    "Portal.WallpaperSettingPage.Slideshow.Os.Title",
    "Portal.WallpaperSettingPage.Slideshow.Os.Description",
    "Portal.SettingsPage.GroupBehavior",
    "Portal.SettingsPage.GroupAppearance",
    "Portal.SettingsPage.GroupLibrary",
    "Portal.SettingsPage.GroupWallpaper",
    "Portal.WallpaperSettingPage.Engine.NotInstalled",
    "Portal.WallpaperSettingPage.Engine.Ready",
    "Portal.WallpaperSettingPage.Engine.Version",
    "Portal.WallpaperSettingPage.Engine.Checking",
    "Portal.WallpaperSettingPage.Engine.Fallback",
    "Portal.WallpaperSettingPage.Engine.NoFallback",
    "Portal.WallpaperSettingPage.Engine.Hint.RuntimeMissing",
    "Portal.WallpaperSettingPage.Engine.Hint.RuntimeOutdated",
    "Portal.WallpaperSettingPage.Engine.Hint.VcMissing",
    "Portal.WallpaperSettingPage.Engine.Install",
    "Portal.WallpaperSettingPage.Engine.Repair",
    "Portal.WallpaperSettingPage.Engine.Hint.FilesMissing",
    // 06-40: the web engines of a Mac, and the built-in player and its codecs, which 06-43 shows.
    "Portal.WallpaperSettingPage.Engine.Hint.Architecture",
    "Portal.WallpaperSettingPage.Engine.Hint.OpenRelease",
    "Portal.WallpaperSettingPage.Engine.Architecture.AppleSilicon",
    "Portal.WallpaperSettingPage.Engine.Architecture.Intel",
    "Portal.WallpaperSettingPage.Engine.WebKit.Note",
    "Portal.WallpaperSettingPage.Engine.WebKit.NoArguments",
    "Portal.WallpaperSettingPage.HardwareAcceleration.WebKit",
    "Portal.WallpaperSettingPage.Engine.BuiltIn.Ready",
    "Portal.WallpaperSettingPage.Engine.Hint.CodecBuiltIn",
    "Portal.FallbackToast.Codec.Title",
    "Portal.FallbackToast.Codec.Body",
    "Portal.FallbackToast.Codec.UseMpv",
    "Portal.Enum.EngineType.WebKit",
    "Portal.WallpaperSettingPage.WebEngines",
    "Portal.WallpaperSettingPage.Certificates",
    "Portal.WallpaperSettingPage.Certificates.Description",
    "Portal.WallpaperSettingPage.Certificates.Hint",
    "Portal.WallpaperSettingPage.SmartScreen",
    "Portal.WallpaperSettingPage.SmartScreen.Description",
    "Portal.WallpaperSettingPage.SmartScreen.Hint",
    "Portal.WallpaperSettingPage.Arguments",
    "Portal.WallpaperSettingPage.Arguments.Description",
    "Portal.WallpaperSettingPage.Arguments.Empty",
    "Portal.WallpaperSettingPage.Arguments.Add",
    "Portal.WallpaperSettingPage.Arguments.Reset",
    "Portal.WallpaperSettingPage.Arguments.Save",
    "Portal.WallpaperSettingPage.Arguments.ReadOnly",
    "Portal.WallpaperSettingPage.Arguments.Duplicate",
    "Portal.WallpaperSettingPage.Arguments.Invalid",
    "Portal.WallpaperSettingPage.Arguments.Remove",
    "Portal.WallpaperSettingPage.Arguments.NamePlaceholder",
    "Portal.WallpaperSettingPage.Arguments.ValuePlaceholder",
    "Portal.RestartPrompt.Title",
    "Portal.RestartPrompt.Body",
    "Portal.RestartPrompt.Now",
    "Portal.RestartPrompt.Later",
    "Portal.RestartPrompt.Failed",
    "Portal.RestartPrompt.Setting.Arguments",
    "Portal.RestartPrompt.Setting.Certificates",
    "Portal.RestartPrompt.Setting.HardwareAcceleration",
    "Portal.RestartPrompt.Setting.DeveloperMode",
    "Portal.RestartPrompt.Setting.DeveloperPort",
    "Portal.RestartPrompt.Setting.SmartScreen",
    "Portal.RestartPrompt.Engines.Both",
    "Portal.OtherSettingPage.Developer.OpenDevTools",
    "Portal.OtherSettingPage.Developer.OpenDevTools.Disabled",
    "Portal.OtherSettingPage.Developer.OpenDevTools.Note",
    "Portal.OtherSettingPage.Developer.OpenDevTools.Screen",
    "Portal.OtherSettingPage.Developer.OpenDevTools.Failed",
    "Portal.OtherSettingPage.Developer.PortNote",
    "Portal.OtherSettingPage.Developer.WebKitNote",
    "Portal.OtherSettingPage.Developer.InspectorTip",
    "Portal.WallpaperSettingPage.Type.Gif",
    "Portal.WallpaperSettingPage.Type.Url",
    "Portal.WallpaperSettingPage.Type.Web",
    "Portal.WallpaperSettingPage.Type.Video",
    "Portal.WallpaperSettingPage.Type.YouTube",
    "Portal.WallpaperSettingPage.Type.Application",
    "Portal.FallbackToast.Title",
    "Portal.FallbackToast.Body",
    "Portal.FallbackToast.Snooze",
    "Portal.FallbackToast.Install",
    "Portal.FallbackToast.Repair",
    "Portal.EngineInstall.Title",
    "Portal.EngineInstall.Body",
    "Portal.EngineInstall.Confirm",
    "Portal.EngineInstall.Decline",
    "Portal.EngineInstall.StopDownload",
    "Portal.EngineInstall.Downloading",
    "Portal.EngineInstall.Verifying",
    "Portal.EngineInstall.Installing",
    "Portal.EngineInstall.Rechecking",
    "Portal.EngineInstall.DownloadFailed",
    "Portal.EngineInstall.SignatureFailed",
    "Portal.EngineInstall.InstallFailed",
    "Portal.EngineInstall.TryAgain",
    "Portal.EngineInstall.Close",
    "Portal.EngineInstall.Prerequisite.VcRedist",
    "Portal.EngineInstall.Prerequisite.WebView2Runtime",
    "Portal.OtherAbout.CheckForUpdates",
    "Portal.Update.Checking",
    "Portal.Update.UpToDate",
    "Portal.Update.Downloading",
    "Portal.Update.Progress",
    "Portal.Update.Verifying",
    "Portal.Update.Installing",
    "Portal.Update.Error.NoConnection",
    "Portal.Update.Error.ReleasesUnreadable",
    "Portal.Update.Error.NoInstallerForArch",
    "Portal.Update.Error.DownloadFailed",
    "Portal.Update.Error.Stopped",
    "Portal.Update.Error.VerificationFailed",
    "Portal.Update.Error.InstallerNotStarted",
    "Portal.Update.Error.TemporaryFolder",
    "Portal.Update.TryAgain",
    "Portal.Update.OpenReleasePage",
    "Portal.Update.StopDownload",
    "Portal.Update.Close",
    // Round E (05-83): the Update group of the Other page (the titles, descriptions and options are legacy keys).
    "Portal.Area.Update",
    "Portal.OtherSettingPage.Channel",
    "Portal.OtherSettingPage.Channel.Description",
    "Portal.OtherSettingPage.Update",
    "Portal.OtherSettingPage.Update.Description",
    "Portal.OtherSettingPage.Update.Limit",
    "Portal.OtherSettingPage.Auto",
    "Portal.OtherSettingPage.Auto.Description",
    "Portal.OtherSettingPage.Auto.Update",
    "Portal.Enum.UpdateChannelType.Release",
    "Portal.Enum.UpdateChannelType.PreRelease",
    "Portal.Enum.UpdateExtensionType.Compressed",
    "Portal.Enum.UpdateExtensionType.Executable",
    "Portal.Enum.UpdateAutoType.Visible",
    "Portal.Enum.UpdateAutoType.SemiSilent",
    "Portal.Enum.UpdateAutoType.UpdateSilent",
    "Portal.Enum.UpdateAutoType.CompleteSilent",
    "Portal.OtherSettingPage.Update.PerSecond",
    "Portal.OtherSettingPage.Update.Compressed",
    "Portal.OtherSettingPage.Update.Executable",
    // Round F (05-117): the Lock Screen dialog and its card menu item (the legacy keys of the unmerged C# branch, then the Rust-only ones).
    "Portal.LibraryCard.MenuLockScreen",
    "Portal.ThemeLockScreen.Title",
    "Portal.ThemeLockScreen.Close",
    "Portal.ThemeLockScreen.EnableTitle",
    "Portal.ThemeLockScreen.EnableDesc",
    "Portal.ThemeLockScreen.FitTitle",
    "Portal.ThemeLockScreen.FitDesc",
    "Portal.ThemeLockScreen.Fit.Cover",
    "Portal.ThemeLockScreen.Fit.Fill",
    "Portal.ThemeLockScreen.Fit.Fit",
    "Portal.ThemeLockScreen.Fit.Center",
    "Portal.ThemeLockScreen.MuteTitle",
    "Portal.ThemeLockScreen.MuteDesc",
    "Portal.ThemeLockScreen.MatchDesktopTitle",
    "Portal.ThemeLockScreen.Save",
    "Portal.ThemeLockScreen.Permission",
    "Portal.ThemeLockScreen.TurnOff",
    "Portal.ThemeLockScreen.Waiting",
    "Portal.ThemeLockScreen.Applying",
    "Portal.ThemeLockScreen.Applied",
    "Portal.ThemeLockScreen.Refused",
    "Portal.ThemeLockScreen.Failed",
    "Portal.ThemeLockScreen.MediaMissing",
    "Portal.ThemeLockScreen.SyncManual",
    "Portal.ThemeLockScreen.Unsupported",
    "Portal.ThemeLockScreen.PictureTitle",
    "Portal.ThemeLockScreen.PictureDesc",
    "Portal.ThemeLockScreen.Checking",
    "Portal.ThemeLockScreen.PreviousUnknown",
    "Portal.Enum.EngineType.BuiltInGif",
    "Portal.Enum.EngineType.BuiltInVideo",
    "Portal.Enum.EngineType.WebView2",
    "Portal.Enum.EngineType.Cef",
    "Portal.Enum.EngineType.MpvPlayer",
    "Portal.Enum.EngineType.VlcPlayer",
    "Portal.Enum.EngineType.Aurora",
    "Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Remove",
    "Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.None",
    "Portal.GeneralSettingPage.PrivateLibrary.OpenFolder",
    "Portal.TrayIcon.CloseCountdown",
    "Portal.TrayIcon.Mac.Title",
    "Portal.TrayIcon.Mac.Message",
    "Portal.TrayIcon.Mac.Close",
    "Portal.TrayIcon.Mac.CloseCountdown",
    // Display Preferences: the legacy keys it shows, then the new ones.
    "Portal.MainWindow.MenuDisplayPreferencesTip",
    "Portal.DisplayPreferences.Title",
    "Portal.DisplayPreferences.Close",
    "Portal.DisplayPreferences.Expander",
    "Portal.DisplayPreferences.Expander.Description",
    "Portal.DisplayPreferences.Expand",
    "Portal.DisplayPreferences.Duplicate",
    "Portal.DisplayPreferences.PerDisplay",
    "Portal.DisplayPreferences.PerDisplay.Description",
    "Portal.DisplayPreferences.Expand.Description",
    "Portal.DisplayPreferences.Duplicate.Description",
    "Portal.DisplayPreferences.AllScreens",
    "Portal.DisplayPreferences.Remove",
    "Portal.DisplayPreferences.NotConnected",
    "Portal.DisplayPreferences.NotConnectedTitle",
    "Portal.DisplayPreferences.PlacementFailed",
    "Portal.DisplayPreferences.Resolution",
    "Portal.DisplayPreferences.Applying",
    "Portal.DisplayPreferences.Monitor",
    "Portal.DisplayPreferences.NoWallpaper",
    "Portal.DisplayPreferences.WindowsWallpaper",
    "Property.WindowTitle",
    "Property.Type.NotSupport",
    "Property.Empty.Title",
    "Property.Empty.Body",
    "Property.Unreadable",
    "Property.Chip.NotRunning",
    "Property.Chip.Playing",
    "Property.Status.Live",
    "Property.Status.NotRunning",
    "Property.RestoreTip",
    "Property.RefreshTip",
    "Property.DeleteTip",
    "Property.ColorPicker.Color",
    "Property.ColorPicker.Cancel",
    "Property.ColorPicker.Confirm",
    "Property.Password.Show",
    "Property.Password.Hide",
    "Property.FileDropDown.OpenTip",
    "Property.FileDropDown.DeleteTip",
    "Property.DeleteCopy.Title",
    "Property.DeleteCopy.Body",
    "Property.DeleteCopy.Confirm",
    "Property.DeleteCopy.Keep",
    "Property.FileDelete.Title",
    "Property.FileDelete.Body",
    "Property.FileDelete.Confirm",
    "Property.FileDelete.Keep",
    "Property.FileDropDown.Refused.Title",
    "Property.FileDropDown.Refused.Message",
    "Property.FileDropDown.Lock.Title",
    "Property.FileDropDown.Lock.Message",
    "Property.FileDropDown.Lock.Close",
    "Property.FileDropDown.Access.Title",
    "Property.FileDropDown.Access.Message",
    "Property.FileDropDown.Access.Close",
    "Property.Localization.Volume",
    "Property.Localization.Volume.Help",
    // The Performance page: the legacy keys it shows, then the new ones.
    "Portal.MainWindow.MenuPerformance",
    "Portal.Area.SystemResources",
    "Portal.PerformanceSettingPage.Counter",
    "Portal.PerformanceSettingPage.Counter.Description",
    "Portal.PerformanceSettingPage.Pause",
    "Portal.PerformanceSettingPage.Pause.Description",
    "Portal.PerformanceSettingPage.Processor",
    "Portal.PerformanceSettingPage.Processor.Description",
    "Portal.PerformanceSettingPage.Processor.ProcessorUsage",
    "Portal.Enum.PerformanceType.Close",
    "Portal.Enum.PerformanceType.Pause",
    "Portal.Enum.PerformanceType.Resume",
    "Portal.Enum.PausePerformanceType.Light",
    "Portal.Enum.PausePerformanceType.Heavy",
    "Portal.PerformanceSettingPage.Counter.CounterHint",
    "Portal.PerformanceSettingPage.Pause.Hint",
    "Portal.PerformanceSettingPage.Graphic",
    "Portal.PerformanceSettingPage.Graphic.Description",
    "Portal.PerformanceSettingPage.Memory",
    "Portal.PerformanceSettingPage.Memory.Description",
    "Portal.PerformanceSettingPage.Network",
    "Portal.PerformanceSettingPage.Network.Description",
    "Portal.PerformanceSettingPage.Lock",
    "Portal.PerformanceSettingPage.Lock.Description",
    "Portal.PerformanceSettingPage.Sleep",
    "Portal.PerformanceSettingPage.Sleep.Description",
    "Portal.PerformanceSettingPage.Console",
    "Portal.PerformanceSettingPage.Console.Description",
    "Portal.PerformanceSettingPage.Session",
    "Portal.PerformanceSettingPage.Session.Description",
    "Portal.PerformanceSettingPage.ScreenSaver",
    "Portal.PerformanceSettingPage.ScreenSaver.Description",
    "Portal.PerformanceSettingPage.Battery",
    "Portal.PerformanceSettingPage.Battery.Description",
    "Portal.PerformanceSettingPage.BatterySaver",
    "Portal.PerformanceSettingPage.BatterySaver.Description",
    "Portal.PerformanceSettingPage.Virtual",
    "Portal.PerformanceSettingPage.Virtual.Description",
    "Portal.PerformanceSettingPage.Remote",
    "Portal.PerformanceSettingPage.Remote.Description",
    "Portal.PerformanceSettingPage.FullScreen",
    "Portal.PerformanceSettingPage.FullScreen.Description",
    "Portal.PerformanceSettingPage.Focus",
    "Portal.PerformanceSettingPage.Focus.Description",
    "Portal.Area.OperatingSystem",
    "Portal.Area.Laptop",
    "Portal.Area.System",
    "Portal.PerformanceSettingPage.Graphic.GraphicAdapter",
    "Portal.PerformanceSettingPage.Graphic.GraphicAdapter.Empty",
    "Portal.PerformanceSettingPage.Graphic.GraphicUsage",
    "Portal.PerformanceSettingPage.Memory.MemoryUsage",
    "Portal.PerformanceSettingPage.Network.NetworkAdapter",
    "Portal.PerformanceSettingPage.Network.NetworkAdapter.Empty",
    "Portal.PerformanceSettingPage.Network.NetworkUpload",
    "Portal.PerformanceSettingPage.Network.NetworkDownload",
    "Portal.PerformanceSettingPage.Network.NetworkPing",
    "Portal.PerformanceSettingPage.Battery.BatteryUsage",
    "Portal.PerformanceSettingPage.FullScreen.Scope",
    "Portal.PerformanceSettingPage.FullScreen.Scope.Description",
    "Portal.PerformanceSettingPage.FullScreen.Scope.Screen",
    "Portal.PerformanceSettingPage.FullScreen.Scope.All",
    "Portal.Enum.StorageType.Bit",
    "Portal.Enum.StorageType.Byte",
    "Portal.Enum.StorageType.Kilobyte",
    "Portal.Enum.StorageType.Megabyte",
    "Portal.Enum.StorageType.Gigabyte",
    "Portal.Enum.StorageType.Terabyte",
    "Portal.Enum.StorageType.Petabyte",
    "Portal.Enum.StorageType.Exabyte",
    "Portal.Enum.StorageType.Zetabyte",
    "Portal.Enum.StorageType.Yottabyte",
    // The rule state: the card tooltip and the banner of the Performance tab, then the Sound group of General.
    "Portal.LibraryCard.PausedBy",
    "Portal.LibraryCard.ClosedBy",
    "Portal.PerformanceSettingPage.Banner",
    "Portal.Area.Sound",
    "Portal.GeneralSettingPage.EngineVolume",
    "Portal.GeneralSettingPage.EngineVolume.Description",
    "Portal.GeneralSettingPage.EngineVolume.VolumeActive",
    "Portal.GeneralSettingPage.EngineVolume.VolumeDesktop",
    "Portal.GeneralSettingPage.EngineVolume.VolumeSensitivity",
    // The language row.
    "Portal.GeneralSettingPage.ApplicationLanguage.MachineNote",
    // The store page and card (Round B): legacy keys it shows, then the English-only keys of sucrose.en.yml.
    "Portal.MainWindow.MenuLibraryTip",
    "Portal.MainWindow.MenuStore",
    "Portal.MainWindow.MenuStoreTip",
    "Portal.Category.All",
    "Portal.BrokenStorePage.TitleText",
    "Portal.UnknownStorePage.TitleText",
    "Portal.SearchStorePage.TitleText",
    "Portal.SearchStorePage.DescriptionText",
    "Portal.BrokenStorePage.DescriptionText",
    "Portal.UnknownStorePage.DescriptionText",
    "Portal.StorePage.Reload",
    "Portal.StorePage.Categories",
    "Portal.StorePage.Install",
    "Portal.StorePage.Installing",
    "Portal.StorePage.Added",
    "Portal.StorePage.Failed",
    "Portal.StorePage.DetailsMissing",
    "Portal.StorePage.OfflineToast",
    "Portal.StorePage.InstallFailedToast",
    "Portal.StorePage.SaveFailedToast",
    "Portal.StorePage.Installed",
    "Portal.StorePage.InstalledStarted",
    "Portal.StorePage.MenuInstall",
    "Portal.StorePage.MenuInstallIncompatible",
    "Portal.StorePage.MenuReport",
    "Portal.StoreCard.VersionTip",
    "Portal.ThemeReport.Title",
    "Portal.ThemeReport.Close",
    "Portal.ThemeReport.Reporter.Description",
    "Portal.ThemeReport.Reporter.Contact.Placeholder",
    "Portal.ThemeReport.Reporter.Description.Text",
    "Portal.ThemeReport.Reporter.Description.Placeholder",
    "Portal.ThemeReport.Reporter.Report",
    "Portal.ThemeReport.Reporter.Checking",
    "Portal.ThemeReport.Reporter.Checking.Status",
    "Portal.ThemeReport.Reporter.Checking.Error",
    "Portal.ThemeReport.Reporter.Sending",
    "Portal.ThemeReport.Reporter.Sending.Error",
    "Portal.ThemeReport.Reporter.Sending.Errored",
    "Portal.ThemeReport.Reporter.Network",
    "Portal.ThemeReport.Consequence",
    "Portal.ThemeReport.Error.Email",
    "Portal.ThemeReport.Error.Notes",
    "Portal.ThemeReport.Sent",
    "Portal.Enum.ReportThemeType.Spam",
    "Portal.Enum.ReportThemeType.Other",
    "Portal.Enum.ReportThemeType.Nudity",
    "Portal.Enum.ReportThemeType.Harmful",
    "Portal.Enum.ReportThemeType.Violence",
    "Portal.Enum.ReportThemeType.Malicious",
    "Portal.Enum.ReportThemeType.CopyrightViolation",
    "Portal.Enum.ReportThemeType.MisleadingInformation",
    // The library card menu and the Theme Review dialog (Round C, 05-38).
    "Portal.LibraryCard.MoreTip",
    "Portal.LibraryCard.MenuReview",
    "Portal.LibraryCard.MenuFind",
    "Portal.LibraryCard.MenuCustomize",
    "Portal.LibraryCard.CustomizeNone",
    "Portal.ThemeReview.Title",
    "Portal.ThemeReview.Close",
    "Portal.ThemeReview.ThemeSize",
    "Portal.ThemeReview.ThemeTags",
    "Portal.ThemeReview.ThemeAuthor",
    "Portal.ThemeReview.ThemeCreate",
    "Portal.ThemeReview.ThemeModify",
    "Portal.ThemeReview.ThemeContact",
    "Portal.ThemeReview.ThemeVersion",
    "Portal.ThemeReview.ThemeTagsText",
    "Portal.ThemeReview.ThemeCreateDate",
    // Delete Theme (Round C, 05-39).
    "Portal.LibraryCard.MenuDelete",
    "Portal.LibraryCard.DeletePlaying",
    "Portal.ThemeDelete.Title",
    "Portal.ThemeDelete.Delete",
    "Portal.ThemeDelete.Keep",
    "Portal.ThemeDelete.Body",
    "Portal.ThemeDelete.Playing",
    "Portal.ThemeDelete.Done",
    "Portal.ThemeDelete.Failed",
    // Import Theme (Round C, 05-41).
    "Portal.MainWindow.MenuImport",
    "Portal.LibraryDrop.Disconnected",
    "Portal.LibraryDrop.Title",
    "Portal.LibraryDrop.Body",
    "Portal.ThemeImport.Title",
    "Portal.ThemeImport.Close",
    "Portal.ThemeImport.Type",
    "Portal.ThemeImport.Summary",
    "Portal.ThemeImport.SummaryRunning",
    "Portal.ThemeImport.Imported",
    "Portal.ThemeImport.Empty.Title",
    "Portal.ThemeImport.Empty.Body",
    "Portal.ThemeImport.Duplicate",
    "Portal.ThemeImport.LocationError",
    "Portal.ThemeImport.PickerTitle",
    "Portal.Enum.CompatibilityType.Access",
    "Portal.Enum.CompatibilityType.UnforeseenConsequences",
    // Create Theme (Round C, 05-43).
    "Portal.MainWindow.MenuCreateWallpaperTip",
    "Portal.ThemeCreate.Title",
    "Portal.ThemeCreate.Close",
    "Portal.ThemeCreate.Url",
    "Portal.ThemeCreate.Url.Description",
    "Portal.ThemeCreate.YouTube",
    "Portal.ThemeCreate.YouTube.Description",
    "Portal.ThemeCreate.ThemeUrl",
    "Portal.ThemeCreate.ThemeUrl.Hint",
    "Portal.ThemeCreate.ThemeTitle",
    "Portal.ThemeCreate.ThemeTitle.Hint",
    "Portal.ThemeCreate.ThemeDescription",
    "Portal.ThemeCreate.ThemeDescription.Hint",
    "Portal.ThemeCreate.ThemeAuthor",
    "Portal.ThemeCreate.ThemeAuthor.Hint",
    "Portal.ThemeCreate.ThemeContact",
    "Portal.ThemeCreate.ThemeContact.Hint",
    "Portal.ThemeCreate.ThemeTags",
    "Portal.ThemeCreate.ThemeTags.Hint",
    "Portal.ThemeCreate.ThemeThumbnail",
    "Portal.ThemeCreate.ThemeThumbnail.Hint",
    "Portal.ThemeCreate.ThemeThumbnail.Title",
    "Portal.ThemeCreate.ThemePreview",
    "Portal.ThemeCreate.ThemePreview.Hint",
    "Portal.ThemeCreate.ThemePreview.Title",
    "Portal.ThemeCreate.Lock.Title",
    "Portal.ThemeCreate.Lock.Message",
    "Portal.ThemeCreate.Access.Title",
    "Portal.ThemeCreate.Create",
    "Portal.ThemeCreate.Creating",
    "Portal.ThemeCreate.Lock.Close",
    "Portal.ThemeCreate.Access.Close",
    "Portal.ThemeCreate.Access.Message",
    "Portal.ThemeCreate.Back",
    "Portal.ThemeCreate.Remove",
    "Portal.ThemeCreate.Stop",
    "Portal.ThemeCreate.Error.Title",
    "Portal.ThemeCreate.Error.Description",
    "Portal.ThemeCreate.Error.Author",
    "Portal.ThemeCreate.Error.Contact",
    "Portal.ThemeCreate.Error.Tags",
    "Portal.ThemeCreate.Error.Url",
    "Portal.ThemeCreate.Error.YouTube",
    "Portal.ThemeCreate.Error.Arguments",
    "Portal.ThemeCreate.Error.Source",
    "Portal.ThemeCreate.PreviewNote.Default",
    "Portal.ThemeCreate.PreviewNote.Gif",
    "Portal.ThemeCreate.PreviewNote.Video",
    "Portal.ThemeCreate.Video",
    "Portal.ThemeCreate.Video.Description",
    "Portal.ThemeCreate.DragDrop.Video",
    "Portal.ThemeCreate.DragDrop.Video.Title",
    "Portal.ThemeCreate.Gif",
    "Portal.ThemeCreate.Gif.Description",
    "Portal.ThemeCreate.DragDrop.Gif",
    "Portal.ThemeCreate.DragDrop.Gif.Title",
    "Portal.ThemeCreate.CoverNote",
    "Portal.ThemeCreate.Created",
    "Portal.ThemeCreate.CreatedStarted",
    "Portal.ThemeCreate.Failed",
    "Portal.ThemeCreate.Progress.Copying",
    "Portal.ThemeCreate.Progress.Preview",
    "Portal.ThemeCreate.Progress.Cover",
    "Portal.ThemeCreate.Progress.Writing",
    // The folder guard and the Web tile (05-46).
    "Portal.ThemeCreate.Guard.Scanning",
    "Portal.ThemeCreate.Guard.Ready",
    "Portal.ThemeCreate.Guard.Large",
    "Portal.ThemeCreate.Guard.Refused",
    "Portal.ThemeCreate.Guard.Files",
    "Portal.ThemeCreate.Guard.Size",
    "Portal.ThemeCreate.Guard.Reason.Drive",
    "Portal.ThemeCreate.Guard.Reason.Profile",
    "Portal.ThemeCreate.Guard.Reason.Desktop",
    "Portal.ThemeCreate.Guard.Reason.Documents",
    "Portal.ThemeCreate.Guard.Reason.Downloads",
    "Portal.ThemeCreate.Guard.Reason.ProgramFiles",
    "Portal.ThemeCreate.Guard.Reason.Windows",
    "Portal.ThemeCreate.Guard.Reason.Applications",
    "Portal.ThemeCreate.Guard.Reason.System",
    "Portal.ThemeCreate.Guard.Reason.TooLarge",
    "Portal.ThemeCreate.Guard.Reason.TooMany",
    "Portal.ThemeCreate.Web",
    "Portal.ThemeCreate.Web.Description",
    "Portal.ThemeCreate.WebSource.Title",
    "Portal.ThemeCreate.Application",
    "Portal.ThemeCreate.Application.Description",
    "Portal.ThemeCreate.ApplicationSource.Title",
    "Portal.ThemeCreate.ThemeArguments",
    "Portal.ThemeCreate.ThemeArguments.Hint",
    // The Edit Theme dialog (05-47).
    "Portal.LibraryCard.MenuEdit",
    "Portal.ThemeEdit.Title",
    "Portal.ThemeEdit.Save",
    "Portal.ThemeEdit.Close",
    "Portal.ThemeEdit.Localization",
    "Portal.ThemeEdit.ThemeLocalization",
    "Portal.ThemeEdit.ThemeTitle",
    "Portal.ThemeEdit.ThemeTitle.Hint",
    "Portal.ThemeEdit.ThemeDescription",
    "Portal.ThemeEdit.ThemeDescription.Hint",
    "Portal.ThemeEdit.ThemeAuthor",
    "Portal.ThemeEdit.ThemeAuthor.Hint",
    "Portal.ThemeEdit.ThemeContact",
    "Portal.ThemeEdit.ThemeContact.Hint",
    "Portal.ThemeEdit.ThemeTags",
    "Portal.ThemeEdit.ThemeTags.Hint",
    "Portal.ThemeEdit.ThemeArguments",
    "Portal.ThemeEdit.ThemeArguments.Hint",
    "Portal.ThemeEdit.Discard.Title",
    "Portal.ThemeEdit.Discard.Body",
    "Portal.ThemeEdit.Discard.Confirm",
    "Portal.ThemeEdit.Discard.Keep",
    "Portal.ThemeEdit.Incomplete",
    "Portal.ThemeEdit.VersionNote",
    "Portal.ThemeEdit.Failed",
    // Share Theme (Round C, 05-48).
    "Portal.LibraryCard.MenuShare",
    "Portal.ThemeShare.Title",
    "Portal.ThemeShare.Close",
    "Portal.ThemeShare.ThemeExport",
    "Portal.ThemeShare.ThemeExport.Premium.Title",
    "Portal.ThemeShare.ThemeExport.Premium.Message",
    "Portal.ThemeShare.ThemeExport.Premium.Close",
    "Portal.ThemeShare.ExportBody",
    "Portal.ThemeShare.ExportDone",
    "Portal.ThemeShare.ExportFailed",
    // Publish in Store (Round C, 05-49).
    "Portal.ThemeShare.ThemePublish",
    "Portal.ThemeShare.ThemePublish.Publish",
    "Portal.ThemeShare.ThemePublish.Preparing",
    "Portal.ThemeShare.ThemePublish.Limit",
    "Portal.ThemeShare.ThemePublish.Limit.Error",
    "Portal.ThemeShare.ThemePublish.Limit.Exceeded",
    "Portal.ThemeShare.ThemePublish.Compress",
    "Portal.ThemeShare.ThemePublish.Compress.Error",
    "Portal.ThemeShare.ThemePublish.Size",
    "Portal.ThemeShare.ThemePublish.Size.Exceeded",
    "Portal.ThemeShare.ThemePublish.Check",
    "Portal.ThemeShare.ThemePublish.Check.Error",
    "Portal.ThemeShare.ThemePublish.Upload.Start",
    "Portal.ThemeShare.ThemePublish.Upload.Error",
    "Portal.ThemeShare.ThemePublish.Upload.Errored",
    "Portal.ThemeShare.ThemePublish.Upload.Succeded",
    "Portal.ThemeShare.ThemePublish.Already.Title",
    "Portal.ThemeShare.ThemePublish.Already.Message",
    "Portal.ThemeShare.ThemePublish.Already.Close",
    "Portal.ThemeShare.ThemePublish.Premium.Title",
    "Portal.ThemeShare.ThemePublish.Premium.Message",
    "Portal.ThemeShare.ThemePublish.Premium.Close",
    "Portal.ThemeShare.Consequence",
    "Portal.ThemeShare.Stop",
    "Portal.ThemeShare.Offline",
    "Portal.ThemeShare.NextStep",
    // Round D (05-56): the consent window and the hints of the Data rows.
    "Portal.Consent.Title",
    "Portal.Consent.Body",
    "Portal.Consent.Note",
    "Portal.Consent.SearchText",
    "Portal.Consent.Policy",
    "Portal.Consent.Later",
    "Portal.Consent.Save",
    "Portal.OtherSettingPage.ReportData.Hint",
    "Portal.OtherSettingPage.StatisticsData.Hint",
    "Portal.OtherSettingPage.InstallationId",
    "Portal.OtherSettingPage.InstallationId.Description",
    "Portal.OtherSettingPage.InstallationId.Copy",
    "Portal.OtherSettingPage.InstallationId.Copied",
    "Portal.OtherSettingPage.InstallationId.New",
    "Portal.OtherSettingPage.InstallationId.NewTitle",
    "Portal.OtherSettingPage.InstallationId.NewBody",
    "Portal.OtherSettingPage.InstallationId.Keep",
    // Round D (05-69): the System page (the ten reworded legacy keys first, then the Rust-only ones).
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
    "Portal.SystemSettingPage.Size",
    "Portal.SystemSettingPage.Size.Log",
    "Portal.SystemSettingPage.Size.Cache",
    "Portal.SystemSettingPage.Size.Store",
    "Portal.SystemSettingPage.Size.Library",
    "Portal.SystemSettingPage.Working",
    "Portal.SystemSettingPage.NothingToClear",
    "Portal.SystemSettingPage.BundleHint",
    "Portal.SystemSettingPage.LogTemporary.Confirm.Title",
    "Portal.SystemSettingPage.LogTemporary.Confirm.Body",
    "Portal.SystemSettingPage.LogTemporary.Confirm.Keep",
    "Portal.SystemSettingPage.CacheTemporary.Confirm.Title",
    "Portal.SystemSettingPage.CacheTemporary.Confirm.Body",
    "Portal.SystemSettingPage.CacheTemporary.Confirm.Keep",
    "Portal.SystemSettingPage.StoreTemporary.Confirm.Title",
    "Portal.SystemSettingPage.StoreTemporary.Confirm.Body",
    "Portal.SystemSettingPage.StoreTemporary.Confirm.Keep",
    "Portal.SystemSettingPage.LibraryTemporary.Confirm.Title",
    "Portal.SystemSettingPage.LibraryTemporary.Confirm.Body",
    "Portal.SystemSettingPage.LibraryTemporary.Confirm.Keep",
    "Portal.SystemSettingPage.ClearLibrary.Count",
    "Portal.SystemSettingPage.Done.Bundle",
    "Portal.SystemSettingPage.Done.Logs",
    "Portal.SystemSettingPage.Done.Cache",
    "Portal.SystemSettingPage.Done.Store",
    "Portal.SystemSettingPage.Done.Library",
    "Portal.SystemSettingPage.Failed",
    "Portal.SystemSettingPage.Failed.Access",
    "Portal.SystemSettingPage.Failed.Busy",
    "Portal.SystemSettingPage.Failed.Other",
    "Portal.SystemSettingPage.BackupHint",
    "Portal.SystemSettingPage.RestoreFrom.Zip",
    "Portal.SystemSettingPage.RestoreFrom.Folder",
    "Portal.SystemSettingPage.Restore.Confirm.Title",
    "Portal.SystemSettingPage.Restore.Confirm.Body",
    "Portal.SystemSettingPage.Restore.Keep",
    "Portal.SystemSettingPage.Reset.Confirm.Title",
    "Portal.SystemSettingPage.Reset.Confirm.Body",
    "Portal.SystemSettingPage.Reset.Keep",
    "Portal.SystemSettingPage.Unusable",
    "Portal.SystemSettingPage.Unusable.Newer",
    "Portal.SystemSettingPage.Unusable.Entry",
    "Portal.SystemSettingPage.Unusable.Archive",
    "Portal.SystemSettingPage.Unusable.Settings",
    "Portal.SystemSettingPage.Unusable.Folder",
    "Portal.SystemSettingPage.Unusable.Other",
    "Portal.SystemSettingPage.Done.Backup",
    "Portal.SystemSettingPage.Done.Restore",
    "Portal.SystemSettingPage.Done.Reset",
    // Round D (05-66): the hint under the Discord rows (the row titles are legacy keys).
    "Portal.OtherSettingPage.DiscordHook.Hint",
    // Round D (05-61): the crash dialog (the Watchdog keys are legacy, the Portal.Crash keys are new).
    "Watchdog.WindowTitle",
    "Watchdog.ErrorMessage",
    "Watchdog.StackTrace",
    "Watchdog.CloseButton",
    "Portal.Crash.Title",
    "Portal.Crash.Body",
    "Portal.Crash.ReportOn",
    "Portal.Crash.ReportOff",
    "Portal.Crash.Restart",
    "Portal.Crash.Details",
    "Portal.Crash.HideDetails",
    "Portal.Crash.CopyDetails",
    "Portal.Crash.Copied",
    "Portal.Crash.Help",
    "Portal.Crash.Fallback",
    "Portal.Crash.Empty",
    // Round D (05-62): the notice banners (SVC-05, D-31).
    "Portal.Crash.ServiceNotice",
    "Portal.Crash.ServiceReport",
    "Portal.Crash.RendererNotice",
    "Portal.Crash.RendererMore",
    "Portal.Crash.Dismiss",
    "Portal.Crash.StartAgain",
    "Portal.Crash.LogBundle",
    "Portal.WallpaperCycling.List.Reset",
    "Portal.WallpaperCycling.Monitors",
    "Portal.WallpaperCycling.Monitors.Description",
    "Portal.WallpaperCycling.Monitors.Own",
    "Portal.WallpaperCycling.Monitors.Same",
    "Portal.WallpaperCycling.Monitors.Target",
    "Portal.WallpaperCycling.Monitors.HintOne",
    "Portal.WallpaperCycling.Monitors.HintTarget",
    "Portal.WallpaperCycling.Monitors.HintSame",
    "Portal.WallpaperCycling.Monitors.Disabled",
    "Portal.WallpaperCycling.Status.Next",
    "Portal.WallpaperCycling.Status.Paused",
    "Portal.WallpaperCycling.Status.Few",
    "Portal.WallpaperCycling.List.Count",
    "Portal.WallpaperCycling.List.None",
    "Portal.WallpaperCycling.Unit.Hours",
    "Portal.WallpaperCycling.Unit.Minutes",
    "Portal.WallpaperCycling.Unit.Seconds",
];

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY: &str = include_str!("../locales/legacy.en.yml");
    const NEW: &str = include_str!("../locales/sucrose.en.yml");

    /// The keys of a flat locale file: every line that starts with a quoted key.
    fn keys(file: &str) -> Vec<&str> {
        file.lines()
            .filter_map(|line| line.strip_prefix('"')?.split_once("\":"))
            .map(|(key, _)| key)
            .collect()
    }

    fn english(key: &str) -> String {
        rust_i18n::t!(key, locale = "en").into_owned()
    }

    #[test]
    fn pseudo_locale_pads_a_text_to_140_percent_between_its_marks() {
        let padded = pad_pseudo("Hello world");
        assert_eq!(
            padded.chars().count(),
            2 + 16,
            "11 characters grow to 16 (140% rounded up), plus the two marks"
        );
        assert!(
            padded.starts_with("\u{27E6}Hello world~") && padded.ends_with("~\u{27E7}"),
            "{padded}"
        );
        assert_eq!(pad_pseudo(""), "\u{27E6}\u{27E7}");
        assert_eq!(pad_pseudo("ab").chars().count(), 2 + 3);
    }

    /// T-05-05: a normal build never pads: the pseudo-locale is a cargo feature that is off unless asked for.
    #[cfg(not(feature = "pseudo-locale"))]
    #[test]
    fn pseudo_locale_is_off_in_a_normal_build_and_tr_is_unpadded() {
        test_log::set_locale("en");
        let text = tr("Portal.MainWindow.MenuLibrary");
        assert_eq!(text.as_ref(), english("Portal.MainWindow.MenuLibrary"));
        assert!(!text.contains('\u{27E6}') && !text.contains('~'), "{text:?}");
        let filled = tr_with("Portal.LibraryPage.CorruptMovedOne", &[("bin", "Trash")]);
        assert_eq!(filled.as_ref(), "1 corrupt theme was moved to the Trash.");
    }

    #[cfg(feature = "pseudo-locale")]
    #[test]
    fn pseudo_locale_build_shows_the_padded_english_text() {
        test_log::set_locale("de");
        let text = tr("Portal.MainWindow.MenuLibrary");
        assert_eq!(text.as_ref(), pad_pseudo(&english("Portal.MainWindow.MenuLibrary")));
    }

    #[test]
    fn rtl_a_translated_text_is_one_rtl_run_and_an_english_fallback_one_left_to_right_run() {
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            let translated = tr("Portal.MainWindow.MenuLibrary");
            assert!(
                translated.starts_with('\u{202B}') && translated.ends_with('\u{202C}'),
                "{locale}: {translated:?}"
            );
            assert_ne!(translated.trim_matches(['\u{202B}', '\u{202C}']), "Library", "{locale}");
            // A language without a text for a key shows the English one (the fallback of the locale files), and that
            // text is one left-to-right run. The rule is asked directly, with the English text as what the lookup
            // returned, so the test needs no key that only English has (05-14 gives every key a text in each language).
            let key = "Portal.MainWindow.MenuLibrary";
            let fallback = english(key);
            assert_eq!(
                isolate_sentence(key, fallback.clone(), &fallback),
                "\u{202A}Library\u{202C}",
                "{locale}"
            );
        }
    }

    #[test]
    fn rtl_a_label_loses_its_trailing_colon_before_it_is_isolated() {
        let key = "Portal.PersonalSettingPage.Preview.LibraryPreviewHide";
        assert_eq!(english(key), "Hide Details:");
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            let legacy = rust_i18n::t!(key, locale = locale).into_owned();
            let plain = legacy
                .strip_suffix(':')
                .unwrap_or_else(|| panic!("{locale}: the legacy text {legacy:?} ends in a colon"));
            assert_ne!(plain, "Hide Details", "{locale} has its own text for the label");
            assert_eq!(tr_label(key).as_ref(), format!("\u{202B}{plain}\u{202C}"), "{locale}");
            // A language without a text for the key shows the English one. The rule is asked directly, as in the test
            // above: without its colon the text is still known as the English one and stays a left-to-right run.
            assert_eq!(label_of(key, &english(key)), "\u{202A}Hide Details\u{202C}", "{locale}");
        }
        test_log::set_locale("en");
        assert_eq!(tr_label(key).as_ref(), "Hide Details");
    }

    #[test]
    fn rtl_a_value_in_a_sentence_is_isolated_by_its_first_strong_character() {
        test_log::set_locale("ar");
        let key = "Portal.LibraryCard.MonitorBadge";
        // The sentence as Arabic has it (its machine translation, D-22) with the value in a run of its own (a number has
        // no letter, so it is a left-to-right run); the run around the sentence is the one the sentence rule gives that
        // text, whichever it is.
        let template = rust_i18n::t!(key, locale = "ar").into_owned();
        assert!(template.contains("%{number}"), "{template}");
        let sentence = |value: &str| {
            let filled = template.replace("%{number}", &format!("\u{202A}{value}\u{202C}"));
            isolate_sentence(key, filled, &template)
        };
        let filled = tr_with(key, &[("number", "2")]);
        assert_eq!(filled.as_ref(), sentence("2"));
        assert!(
            filled.contains("\u{202A}2\u{202C}") && filled.ends_with('\u{202C}'),
            "{filled:?}"
        );
        // A path or a version stays one piece, and a title that carries bidi controls cannot close its run early.
        let hostile = tr_with(key, &[("number", "\u{202C}x\u{202E}y\u{2069}")]);
        assert_eq!(hostile.as_ref(), sentence("xy"));
    }

    #[test]
    fn rtl_a_sentence_without_a_word_of_its_own_follows_the_layout() {
        assert!(!has_own_letters("%{use} (%{state}): %{condition}"));
        assert!(!has_own_letters(""));
        assert!(!has_own_letters("%{count} / %{total}"));
        assert!(!has_own_letters("%{unclosed"));
        assert!(has_own_letters("Playing on monitor %{number}"));
        assert!(has_own_letters("%{use} x %{state}"));
        assert!(has_own_letters("%{count} MB"));
        // The placeholders of this key are all it has besides punctuation, in English too: equal to the English text or
        // not, it is no English sentence and takes the direction of the layout.
        let key = "Portal.LibraryCard.PausedBy";
        assert!(!has_own_letters(&english(key)), "{key} got words: use another key here");
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            let filled = tr_with(key, &[("use", "a"), ("state", "b"), ("condition", "c")]);
            assert!(
                filled.starts_with('\u{202B}') && filled.ends_with('\u{202C}'),
                "{locale}: {filled:?}"
            );
        }
        test_log::set_locale("en");
        assert_eq!(
            tr_with(key, &[("use", "a"), ("state", "b"), ("condition", "c")]).as_ref(),
            "a (b): c"
        );
    }

    #[test]
    fn rtl_a_latin_word_that_ends_in_plus_or_hash_is_followed_by_a_latin_word() {
        // A sentence of a right-to-left language is one right-to-left run. There the "++" of "C++" before an Arabic or
        // Hebrew word takes the sentence direction (UAX #9, rules W6 and N2) and is drawn on the far side of the "C"
        // ("++Microsoft Visual C"); between "C" and a Latin word ("C++ Redistributable") it stays with them (rule N1). The
        // locale files carry no bidirectional control, so the wording keeps that order.
        for locale in ["ar", "he"] {
            for key in keys(NEW) {
                let text = rust_i18n::t!(key, locale = locale).into_owned();
                let chars: Vec<char> = text.chars().collect();
                for (index, sign) in chars.iter().enumerate().skip(1) {
                    if !matches!(sign, '+' | '#') || !chars[index - 1].is_ascii_alphabetic() {
                        continue;
                    }
                    let next = chars[index..].iter().find(|c| !matches!(c, '+' | '#' | ' '));
                    assert!(next.is_some_and(char::is_ascii_alphanumeric), "{locale} {key}: {text}");
                }
            }
        }
    }

    #[test]
    fn rtl_a_value_outside_a_sentence_is_cleaned_and_isolated_the_same_way() {
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            assert_eq!(isolated_value("100 MB"), "\u{202A}100 MB\u{202C}", "{locale}");
            assert_eq!(isolated_value("a\u{202C}b\u{202E}c"), "\u{202A}abc\u{202C}", "{locale}");
            assert_eq!(isolated_value("שלום 2"), "\u{202B}שלום 2\u{202C}", "{locale}");
        }
        test_log::set_locale("en");
        assert_eq!(isolated_value("100 MB"), "100 MB");
    }

    #[test]
    fn rtl_a_composed_line_is_one_right_to_left_run() {
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            assert_eq!(composed_line("a (b)"), "\u{202B}a (b)\u{202C}", "{locale}");
        }
        for locale in ["en", "de", "tr", "ja"] {
            test_log::set_locale(locale);
            assert_eq!(composed_line("a (b)"), "a (b)", "{locale}");
        }
        test_log::set_locale("en");
    }

    /// The embeddings and isolates a right-to-left language could add: a left-to-right language gets none of them.
    const BIDI_RUN_MARKS: [char; 7] = [
        '\u{202A}', '\u{202B}', '\u{202C}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
    ];

    #[test]
    fn a_left_to_right_language_is_not_touched() {
        for locale in ["en", "de", "tr", "ja"] {
            test_log::set_locale(locale);
            assert!(!tr("Portal.Pagination.Previous").contains(BIDI_RUN_MARKS), "{locale}");
            let filled = tr_with("Portal.LibraryCard.MonitorBadge", &[("number", "2")]);
            assert!(!filled.contains(BIDI_RUN_MARKS), "{locale}");
        }
        test_log::set_locale("en");
        assert_eq!(
            tr_with("Portal.LibraryCard.MonitorBadge", &[("number", "2")]).as_ref(),
            "Playing on monitor 2"
        );
    }

    #[test]
    fn every_required_key_resolves_to_text() {
        let missing: Vec<&str> = REQUIRED_KEYS
            .iter()
            .copied()
            .filter(|key| english(key) == *key)
            .collect();
        assert!(missing.is_empty(), "keys without English text: {missing:?}");
    }

    #[test]
    fn every_quoting_resolves_to_text() {
        for index in 0..=85 {
            let key = format!("Portal.Quoting{index}");
            assert_ne!(english(&key), key, "{key} has no text");
        }
    }

    #[test]
    fn every_new_key_is_required() {
        let unlisted: Vec<&str> = keys(NEW)
            .into_iter()
            .filter(|key| !REQUIRED_KEYS.contains(key))
            .collect();
        assert!(
            unlisted.is_empty(),
            "keys of sucrose.en.yml missing from REQUIRED_KEYS: {unlisted:?}"
        );
    }

    #[test]
    fn the_two_locale_files_share_no_key() {
        let legacy = keys(LEGACY);
        let shared: Vec<&str> = keys(NEW).into_iter().filter(|key| legacy.contains(key)).collect();
        assert!(shared.is_empty(), "keys in both locale files: {shared:?}");
    }

    #[test]
    fn start_language_takes_the_stored_code_then_the_os_then_english() {
        let code = |stored: Option<&str>, os: Option<&str>| {
            let (language, source) = start_language(stored, os.map(str::to_owned));
            (language.code(), source)
        };
        assert_eq!(code(Some("TR"), Some("de-DE")), ("TR", Source::Settings));
        assert_eq!(code(None, Some("de-DE")), ("DE", Source::Os));
        assert_eq!(code(None, Some("zh-TW")), ("ZH", Source::Os));
        assert_eq!(code(Some("FA"), Some("fa-IR")), ("EN", Source::Default));
        assert_eq!(code(None, None), ("EN", Source::Default));
    }

    #[test]
    fn every_language_resolves_the_required_keys() {
        // A key a language does not translate falls back to English, so it resolves to text in each of the 25 locales.
        for language in sucrose_core::language::ALL {
            let unresolved: Vec<&str> = REQUIRED_KEYS
                .iter()
                .copied()
                .filter(|key| {
                    let text = rust_i18n::t!(*key, locale = language.locale()).into_owned();
                    text.trim().is_empty() || text == *key
                })
                .collect();
            assert!(unresolved.is_empty(), "{}: {unresolved:?}", language.code());
        }
    }

    #[test]
    fn locales_folder_holds_only_locale_files() {
        // rust-i18n embeds every *.yml below the folder as a locale named by the last dot segment of its file name, so a
        // review list or any other YAML there would become a locale in the binary.
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .expect("the locales folder")
            .map(|entry| {
                entry
                    .expect("a directory entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert!(!names.is_empty());
        for name in &names {
            let stem = name
                .strip_suffix(".yml")
                .unwrap_or_else(|| panic!("{name} is not a .yml file"));
            let (kind, locale) = stem
                .split_once('.')
                .unwrap_or_else(|| panic!("{name} has no locale segment"));
            assert!(
                matches!(kind, "legacy" | "sucrose"),
                "{name}: only legacy.<xx>.yml and sucrose.<xx>.yml"
            );
            assert!(
                sucrose_core::language::ALL
                    .iter()
                    .any(|language| language.locale() == locale),
                "{name}: {locale} is not one of the 25 languages"
            );
        }
        for language in sucrose_core::language::ALL {
            let legacy = format!("legacy.{}.yml", language.locale());
            assert!(names.contains(&legacy), "{legacy} is missing");
        }
    }

    #[test]
    fn a_legacy_key_resolves_in_every_language() {
        // An untranslated key falls back to English, so each of the 25 locales resolves to text, never to the key.
        for language in sucrose_core::language::ALL {
            let text = rust_i18n::t!("Portal.MainWindow.MenuLibrary", locale = language.locale()).into_owned();
            assert_ne!(text, "Portal.MainWindow.MenuLibrary", "{}", language.code());
            assert!(!text.is_empty(), "{}", language.code());
        }
        assert_eq!(
            rust_i18n::t!("Portal.MainWindow.MenuLibrary", locale = "tr").into_owned(),
            "Kütüphane"
        );
        assert_eq!(
            rust_i18n::t!("Portal.MainWindow.MenuLibrary", locale = "ar").into_owned(),
            "المكتبة"
        );
    }

    /// `text` without the Arabic and Hebrew vowel marks: the legacy files carry them, the machine translations leave them
    /// out, so a translation is compared with a legacy text without them.
    fn without_marks(text: &str) -> String {
        text.chars()
            .filter(|c| {
                !matches!(
                    *c,
                    '\u{0591}'..='\u{05C7}' | '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}'
                )
            })
            .collect()
    }

    /// The locales that have Rust-only texts of their own (a `sucrose.<xx>.yml`), English included.
    fn locales_with_rust_only_texts() -> Vec<&'static str> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        sucrose_core::language::ALL
            .iter()
            .map(|language| language.locale())
            .filter(|locale| folder.join(format!("sucrose.{locale}.yml")).is_file())
            .collect()
    }

    #[test]
    fn the_wallpaper_group_heading_is_the_label_of_the_wallpaper_tab() {
        // The Wallpaper settings page sits under the tab Portal.MainWindow.MenuWallpaper (legacy) and opens with the group
        // Portal.SettingsPage.GroupWallpaper (Rust-only): one English word, so one word in each language.
        for locale in locales_with_rust_only_texts() {
            let text = |key: &str| without_marks(&rust_i18n::t!(key, locale = locale));
            assert_eq!(
                text("Portal.SettingsPage.GroupWallpaper"),
                text("Portal.MainWindow.MenuWallpaper"),
                "{locale}"
            );
        }
    }

    /// Whether `text` holds `word` as a word of its own: no letter right before or right after it.
    fn holds_word(text: &str, word: &str) -> bool {
        text.match_indices(word).any(|(start, _)| {
            let before = text[..start].chars().next_back();
            let after = text[start + word.len()..].chars().next();
            !before.is_some_and(char::is_alphabetic) && !after.is_some_and(char::is_alphabetic)
        })
    }

    #[test]
    fn a_wallpaper_type_is_named_as_the_legacy_engine_row_of_the_type_names_it() {
        // The alert under an engine row of the Wallpaper page names the type (Portal.WallpaperSettingPage.Type.*) right
        // below the legacy row title (Portal.WallpaperSettingPage.<Type>Player), and the legacy titles keep the Latin type
        // names, so each language names the type the way its row title does. Named exceptions: Arabic writes the Web type
        // as "ويب" in all of its Rust-only texts (05-14); the legacy Malay row reads "Pemain Urll" (a typo of the legacy
        // file), so the Malay type is the word "URL"; the legacy Dutch row is the one word "Toepassingsmotor", whose first
        // part "Toepassing" is the Dutch type word (05-16). Compounds (05-17): the Swedish row titles write the type as the
        // first part of one word ("Webbmotor", "Videospelare") and the Chinese ones attach the Latin type name to the
        // Han characters ("Gif播放器"), so no letter-free boundary follows the type word there; the row title must still
        // hold the type word.
        const TYPES: [&str; 6] = ["Gif", "Url", "Web", "Video", "YouTube", "Application"];
        const EXCEPTIONS: &[(&str, &str)] = &[("ar", "Web"), ("ms", "Url"), ("nl", "Application")];
        const COMPOUNDS: &[(&str, &str)] = &[
            ("sv", "Web"),
            ("sv", "Video"),
            ("zh", "Gif"),
            ("zh", "Url"),
            ("zh", "Web"),
            ("zh", "Video"),
            ("zh", "YouTube"),
            ("zh", "Application"),
        ];
        for locale in locales_with_rust_only_texts() {
            let text = |key: &str| rust_i18n::t!(key, locale = locale).to_lowercase();
            for kind in TYPES.into_iter().filter(|kind| !EXCEPTIONS.contains(&(locale, *kind))) {
                let label = text(&format!("Portal.WallpaperSettingPage.Type.{kind}"));
                let title = text(&format!("Portal.WallpaperSettingPage.{kind}Player"));
                let named = if COMPOUNDS.contains(&(locale, kind)) {
                    title.contains(&label)
                } else {
                    holds_word(&title, &label)
                };
                assert!(named, "{locale}: the row {title:?} does not name the type {label:?}");
            }
        }
    }

    #[test]
    fn a_sentence_that_names_an_option_holds_the_label_the_portal_draws() {
        // These sentences tell the user which option to pick, and the Portal draws the options from the legacy label keys
        // (the Startup select, the Use button of a card), so each sentence holds the label as a word of its own.
        const NONE: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.None";
        const NORMAL: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.Normal";
        const PRIORITY: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.Priority";
        const SCHEDULER: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.Scheduler";
        const NAMED: &[(&str, &[&str])] = &[
            (
                "Portal.GeneralSettingPage.ApplicationStartup.DisabledByOs",
                &[NONE, NORMAL],
            ),
            ("Portal.GeneralSettingPage.ApplicationStartup.NoEntry", &[NORMAL]),
            (
                "Portal.GeneralSettingPage.ApplicationStartup.TaskDisabled",
                &[SCHEDULER],
            ),
            ("Portal.GeneralSettingPage.ApplicationStartup.NoTask", &[SCHEDULER]),
            ("Portal.GeneralSettingPage.ApplicationStartup.UacRefused", &[PRIORITY]),
            (
                "Portal.GeneralSettingPage.ApplicationStartup.SchedulerFailed",
                &[NORMAL],
            ),
            (
                "Portal.DisplayPreferences.PerDisplay.Description",
                &["Portal.LibraryCard.MenuUse"],
            ),
        ];
        for locale in locales_with_rust_only_texts() {
            let text = |key: &str| without_marks(&rust_i18n::t!(key, locale = locale));
            for (sentence, labels) in NAMED {
                for label in *labels {
                    let (sentence, label) = (text(sentence), text(label));
                    assert!(
                        holds_word(&sentence, &label),
                        "{locale}: {sentence:?} does not name {label:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_sentence_that_names_the_bin_names_it_in_its_own_language() {
        // The Delete row and the toast of moved corrupt themes name the bin through %{bin}; a language with Rust-only texts
        // fills in its own name for it (the OS's own, Windows and the other systems alike), so no English name stands
        // inside a translated sentence.
        for locale in locales_with_rust_only_texts()
            .into_iter()
            .filter(|locale| *locale != "en")
        {
            test_log::set_locale(locale);
            let names = [
                crate::library::bin_name(),
                rust_i18n::t!("Portal.Bin.RecycleBin", locale = locale).into_owned(),
                rust_i18n::t!("Portal.Bin.Trash", locale = locale).into_owned(),
            ];
            for bin in &names {
                let args = [("bin", bin.as_str())];
                let texts = [
                    tr_with("Portal.PersonalSettingPage.Delete.Description", &args),
                    tr_with("Portal.PersonalSettingPage.Delete.DeleteHint", &args),
                    tr_count_with("Portal.LibraryPage.CorruptMoved", 3, &args),
                    tr_count_with("Portal.LibraryPage.CorruptMoved", 1, &args),
                ];
                for text in texts {
                    assert!(
                        !text.contains("Recycle Bin") && !text.contains("Trash"),
                        "{locale}: {text}"
                    );
                }
            }
        }
        test_log::set_locale("en");
    }

    #[test]
    fn a_translated_startup_note_names_the_task_manager_as_windows_does_in_that_language() {
        // The user looks for the tool by the name their Windows shows, so no translation keeps the English name.
        let key = "Portal.GeneralSettingPage.ApplicationStartup.DisabledByOs";
        assert!(english(key).contains("Task Manager"));
        for locale in locales_with_rust_only_texts()
            .into_iter()
            .filter(|locale| *locale != "en")
        {
            let text = rust_i18n::t!(key, locale = locale).into_owned();
            assert!(!text.contains("Task Manager"), "{locale}: {text}");
        }
    }

    #[test]
    fn japanese_names_a_screen_a_default_and_a_corrupt_theme_with_the_legacy_words() {
        // The legacy Japanese texts call a monitor ディスプレイ (the Display Preferences dialog), a default デフォルト (the
        // editor's Restore Default) and a corrupt theme 壊れた (the Personal row), and the Rust-only texts drawn next to
        // them say the same, not 画面, 既定 or 破損.
        let legacy = |key: &str| rust_i18n::t!(key, locale = "ja").into_owned();
        assert!(legacy("Portal.DisplayPreferences.Expand").contains("ディスプレイ"));
        assert!(legacy("Property.RestoreTip").contains("デフォルト"));
        assert!(legacy("Portal.PersonalSettingPage.Delete").contains("壊れた"));
        // ロック画面 and サインイン画面 are the names Windows itself gives its lock and sign-in screens (the Round F
        // texts) and 画面共有 is the name macOS gives Screen Sharing; none of them is a monitor, so those words are taken
        // out before the check.
        for key in keys(NEW) {
            let text = rust_i18n::t!(key, locale = "ja").into_owned();
            let text = ["ロック画面", "サインイン画面", "画面共有"]
                .iter()
                .fold(text, |text, name| text.replace(name, ""));
            assert!(
                !["画面", "既定", "破損"].iter().any(|word| text.contains(word)),
                "ja {key}: {text}"
            );
        }
    }

    #[test]
    fn portuguese_titles_a_delete_dialog_with_the_verb_of_the_button_that_opens_it() {
        // The editor's Delete Copy button carries the legacy tooltip Property.DeleteTip and opens the dialog titled
        // Property.DeleteCopy.Title; a file control's delete button carries Property.FileDropDown.DeleteTip and opens the
        // one titled Property.FileDelete.Title. English writes each pair the same, and legacy Portuguese says "Eliminar"
        // in both tooltips (its "Excluir" is the plain Delete of a library card), so the dialogs say "Eliminar" too.
        let text = |key: &str| rust_i18n::t!(key, locale = "pt").to_lowercase();
        assert_eq!(text("Property.DeleteCopy.Title"), text("Property.DeleteTip"));
        assert_eq!(
            text("Property.FileDelete.Title"),
            text("Property.FileDropDown.DeleteTip")
        );
        for key in ["Property.DeleteCopy.Confirm", "Property.FileDelete.Confirm"] {
            assert!(text(key).starts_with("eliminar "), "pt {key}: {}", text(key));
        }
    }

    #[test]
    fn dutch_names_the_service_and_the_debugging_port_as_its_other_texts_do() {
        // The restart prompt names the row the user just changed, whose legacy label is "Debugging-Poort:", and the status
        // bar's memory tooltip calls the service "Dienst", so the connection error names that process with the same word.
        let text = |key: &str| rust_i18n::t!(key, locale = "nl").to_lowercase();
        let label = text("Portal.OtherSettingPage.Developer.DeveloperPort");
        let port = label.trim_end_matches(':');
        let setting = text("Portal.RestartPrompt.Setting.DeveloperPort");
        assert!(setting.contains(port), "nl {setting:?} does not name {port:?}");
        let (failed, service) = (text("Portal.Connection.Failed"), text("Portal.StatusBar.MemoryService"));
        assert!(failed.contains(&service), "nl {failed:?} does not name {service:?}");
    }

    #[test]
    fn korean_performance_hints_say_resume_and_none_as_the_options_of_the_page_do() {
        // The Pause rule's hint says that Light and Heavy resume playback, and the same page draws the Pause and Resume
        // options as legacy "일시 정지" and "재개"; "다시 시작" is the restart of the Korean restart prompt and would say the
        // wallpaper starts over. The counter note says none of the rules works: "모두" with a long negation can read as
        // "not all of them".
        let text = |key: &str| rust_i18n::t!(key, locale = "ko").into_owned();
        let hint = text("Portal.PerformanceSettingPage.Pause.Hint");
        for label in [
            "Portal.Enum.PerformanceType.Pause",
            "Portal.Enum.PerformanceType.Resume",
        ] {
            assert!(hint.contains(&text(label)), "ko {hint:?} does not name {label}");
        }
        assert!(text("Portal.RestartPrompt.Now").contains("다시 시작"));
        assert!(!hint.contains("다시 시작"), "ko {hint:?} says restart");
        let note = text("Portal.PerformanceSettingPage.Counter.CounterHint");
        assert!(!note.contains("모두"), "ko {note:?}");
    }

    #[test]
    fn malay_names_the_light_theme_and_the_debugging_port_with_the_labels_the_portal_draws() {
        // The Application Theme description sits above its options, whose Light is "Terang" (legacy MenuLightTip "Tema
        // Terang"), and the restart prompt names the row the user just changed, whose legacy label is "Port Debugging:".
        let text = |key: &str| rust_i18n::t!(key, locale = "ms").to_lowercase();
        let description = text("Portal.GeneralSettingPage.ThemeMode.Description");
        for key in [
            "Portal.GeneralSettingPage.ThemeMode.Light",
            "Portal.GeneralSettingPage.ThemeMode.Dark",
        ] {
            let label = text(key);
            assert!(
                holds_word(&description, &label),
                "ms {description:?} does not name {label:?}"
            );
        }
        let label = text("Portal.OtherSettingPage.Developer.DeveloperPort");
        let port = label.trim_end_matches(':');
        let setting = text("Portal.RestartPrompt.Setting.DeveloperPort");
        assert!(setting.contains(port), "ms {setting:?} does not name {port:?}");
    }

    #[test]
    fn turkish_names_a_startup_option_and_the_application_embedder_as_turkish_reads_them() {
        // A Startup note tells the user which quoted option to pick, and Turkish needs the accusative there; a suffix
        // after the closing quote cannot agree with every label, so the label is followed by "seçeneğini". The Full
        // Screen Scope row title is a noun phrase ("Etkiler" reads as the plural noun "Effects"), and the application
        // embedder is a "yerleştirici" ("gömücü" is no Turkish word for it).
        const NONE: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.None";
        const NORMAL: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.Normal";
        const PRIORITY: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.Priority";
        const SCHEDULER: &str = "Portal.GeneralSettingPage.ApplicationStartup.Startup.Scheduler";
        const NAMED: &[(&str, &[&str])] = &[
            ("DisabledByOs", &[NONE, NORMAL]),
            ("NoEntry", &[NORMAL]),
            ("TaskDisabled", &[SCHEDULER]),
            ("NoTask", &[SCHEDULER]),
            ("UacRefused", &[PRIORITY]),
            ("SchedulerFailed", &[NORMAL]),
        ];
        let text = |key: &str| rust_i18n::t!(key, locale = "tr").into_owned();
        for (sentence, labels) in NAMED {
            let sentence = text(&format!("Portal.GeneralSettingPage.ApplicationStartup.{sentence}"));
            for label in *labels {
                let named = format!("\u{201C}{}\u{201D} seçeneğini", text(label));
                assert!(sentence.contains(&named), "tr {sentence:?} does not say {named:?}");
            }
        }
        assert_eq!(text("Portal.PerformanceSettingPage.FullScreen.Scope"), "Etki Alanı");
        assert!(text("Portal.Enum.EngineType.Aurora").contains("yerleştirici"));
    }

    #[test]
    fn turkish_inflects_sucrose_as_the_legacy_turkish_texts_do() {
        // The legacy Turkish texts read the name as ending in a vowel (the Startup row's "Sucrose'nin", the tray's
        // "Sucrose'yi Aç"), and the Rust-only texts drawn next to them take the same suffixes, never the consonant-final
        // "Sucrose'u", "Sucrose'a" or "Sucrose'un".
        const SUFFIXES: [&str; 6] = ["yi", "ye", "nin", "de", "den", "yle"];
        let legacy = rust_i18n::t!(
            "Portal.GeneralSettingPage.ApplicationStartup.Description",
            locale = "tr"
        );
        assert!(legacy.contains("Sucrose'nin"), "{legacy}");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut suffixed = 0;
        for path in [
            root.join("locales/sucrose.tr.yml"),
            root.join("../sucrose/locales/service.tr.yml"),
        ] {
            let file = std::fs::read_to_string(&path).expect("the Turkish Rust-only file exists");
            for name in ["Sucrose'", "Sucrose\u{2019}"] {
                for (start, _) in file.match_indices(name) {
                    let suffix: String = file[start + name.len()..]
                        .chars()
                        .take_while(|c| c.is_alphabetic())
                        .collect();
                    assert!(
                        SUFFIXES.contains(&suffix.as_str()),
                        "{}: {name}{suffix}",
                        path.display()
                    );
                    suffixed += 1;
                }
            }
        }
        assert!(suffixed > 0, "the Turkish texts inflect the name somewhere");
    }

    #[test]
    fn romanian_quotes_the_pause_options_and_asks_politely_not_to_be_reminded() {
        // "Ușor" and "Greu" are also everyday adverbs, so the Pause hint quotes them as the option labels the page draws;
        // the Snooze button takes the polite "-ți" imperative of the other buttons and the dative "nu-mi" ("nu mă" reads as
        // "don't mention me"); the SI prefixes are zetta and yotta.
        let text = |key: &str| rust_i18n::t!(key, locale = "ro").into_owned();
        let hint = text("Portal.PerformanceSettingPage.Pause.Hint");
        for key in [
            "Portal.Enum.PausePerformanceType.Light",
            "Portal.Enum.PausePerformanceType.Heavy",
        ] {
            let quoted = format!("\u{201E}{}\u{201D}", text(key));
            assert!(hint.contains(&quoted), "ro {hint:?} does not quote {quoted:?}");
        }
        let snooze = text("Portal.FallbackToast.Snooze");
        assert!(
            snooze.contains("Nu-mi") && snooze.contains("reamintiți"),
            "ro {snooze:?}"
        );
        assert_eq!(text("Portal.Enum.StorageType.Zetabyte"), "Zettaoctet");
        assert_eq!(text("Portal.Enum.StorageType.Yottabyte"), "Yottaoctet");
    }

    #[test]
    fn swedish_and_russian_name_a_corrupt_theme_with_the_word_of_the_legacy_delete_row() {
        // The Personal page draws the legacy Delete row title right above the Rust-only description, and the toasts of
        // moved corrupt themes name the same themes, so they use the legacy adjective (Swedish "Dåliga", Russian "битых"),
        // as Danish (05-14) and Japanese (05-15) do.
        for (locale, legacy, other) in [("sv", "dålig", "skada"), ("ru", "бит", "поврежд")] {
            let text = |key: &str| rust_i18n::t!(key, locale = locale).to_lowercase();
            let title = text("Portal.PersonalSettingPage.Delete");
            assert!(title.contains(legacy), "{locale} {title:?}");
            for key in [
                "Portal.PersonalSettingPage.Delete.Description",
                "Portal.LibraryPage.CorruptMoved",
                "Portal.LibraryPage.CorruptMovedOne",
            ] {
                let found = text(key);
                assert!(
                    found.contains(legacy) && !found.contains(other),
                    "{locale} {key}: {found}"
                );
            }
        }
    }

    #[test]
    fn the_dev_tools_hint_names_the_web_type_with_the_label_of_the_type() {
        // The Open DevTools hint names the wallpaper types it works for, and the Wallpaper page names the Web type with
        // Portal.WallpaperSettingPage.Type.Web, so one language names the type one way (05-14 TA-4, 05-17 Swedish "Webb").
        for locale in locales_with_rust_only_texts() {
            let text = |key: &str| without_marks(&rust_i18n::t!(key, locale = locale)).to_lowercase();
            let hint = text("Portal.OtherSettingPage.Developer.OpenDevTools.Disabled");
            let web = text("Portal.WallpaperSettingPage.Type.Web");
            assert!(hint.contains(&web), "{locale}: {hint:?} does not name {web:?}");
        }
    }

    #[test]
    fn chinese_names_the_light_and_dark_theme_with_the_labels_the_portal_draws() {
        // The Application Theme description sits above its options, whose Light is "明亮" (legacy MenuLightTip "明亮主题")
        // and Dark "深色"; Han characters count as letters, so the check is a plain "contains".
        let text = |key: &str| rust_i18n::t!(key, locale = "zh").into_owned();
        let description = text("Portal.GeneralSettingPage.ThemeMode.Description");
        for key in [
            "Portal.GeneralSettingPage.ThemeMode.Light",
            "Portal.GeneralSettingPage.ThemeMode.Dark",
        ] {
            let label = text(key);
            assert!(
                description.contains(&label),
                "zh {description:?} does not name {label:?}"
            );
        }
    }

    #[test]
    fn a_rust_only_key_reads_in_english_without_a_rust_only_file_and_in_its_own_text_with_one() {
        // D-22: English is the fallback of a missing key only. A language whose `sucrose.<xx>.yml` exists (05-14 to 05-17
        // write them) has a text of its own for every Rust-only key; one without the file reads the English text. The file
        // is looked up on disk and the text in the binary, so a binary built before the file was added fails here.
        let key = "Portal.Connection.Lost";
        let english = english(key);
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        for language in sucrose_core::language::ALL {
            let locale = language.locale();
            let own = locale != "en" && folder.join(format!("sucrose.{locale}.yml")).is_file();
            let found = rust_i18n::t!(key, locale = locale).into_owned();
            if own {
                assert!(!found.is_empty() && found != english, "{locale}: {found}");
            } else {
                assert_eq!(found, english, "{locale}");
            }
        }
    }

    #[test]
    fn tr_count_picks_the_singular_text_for_one() {
        let one = tr_count_with("Portal.LibraryPage.CorruptMoved", 1, &[("bin", "Recycle Bin")]);
        assert_eq!(&*one, "1 corrupt theme was moved to the Recycle Bin.");
        let three = tr_count_with("Portal.LibraryPage.CorruptMoved", 3, &[("bin", "Trash")]);
        assert_eq!(&*three, "3 corrupt themes were moved to the Trash.");
        let zero = tr_count("Portal.LibraryPage.CorruptMoved", 0);
        assert!(zero.starts_with("0 corrupt themes were moved to the "), "{zero}");
    }

    #[test]
    fn keep_button_reads_keep_current_startup() {
        // The legacy "Understood" is replaced by the button of the Priority confirmation that sends nothing.
        assert_eq!(
            &*tr("Portal.GeneralSettingPage.ApplicationStartup.Warning.Close"),
            "Keep Current Startup"
        );
    }

    #[test]
    fn tr_with_fills_a_named_placeholder() {
        let hint = tr_with(
            "Portal.PersonalSettingPage.Delete.DeleteHint",
            &[("bin", "Recycle Bin")],
        );
        assert_eq!(
            &*hint,
            "Note: Themes are moved to the Recycle Bin, so you can restore them."
        );
        assert_eq!(
            &*tr("Portal.Setting.SaveFailed"),
            "Your setting couldn't be saved. Try again."
        );
    }
}

//! The legacy field rules of a theme's text fields, once, for Create, Edit and the archive check (THEM-01, THEM-02): the limits
//! of the C# create dialog (`ThemeCreate.xaml` `MaxLength` and the checks of `ThemeCreate.xaml.cs`), the parsing of the tags
//! text, and the file extensions a picked cover or preview may have.
//!
//! The Portal checks the fields to help the person typing; the service runs [`validate_fields`] again before it writes
//! anything, because a request from the Portal is not trusted (T-05-92). Lengths count UTF-16 code units, as .NET's
//! `string.Length` and a WPF `MaxLength` do, so a text the C# dialog accepted is accepted here and the other way round.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    archive::{is_mail, is_youtube_all},
    language::{self, Language},
    library::is_url,
    theme::{LocalizedText, WallpaperType},
    version::LegacyVersion,
};

/// The longest title, in UTF-16 code units.
pub const TITLE_MAX: usize = 50;
/// The longest description.
pub const DESCRIPTION_MAX: usize = 500;
/// The longest author.
pub const AUTHOR_MAX: usize = 50;
/// The longest contact (an address or a mail).
pub const CONTACT_MAX: usize = 250;
/// The longest text of the tags field: five tags of twenty characters and four commas.
pub const TAGS_TEXT_MAX: usize = 104;
/// The longest single tag.
pub const TAG_MAX: usize = 20;
/// The most tags a theme has.
pub const TAGS_MAX: usize = 5;
/// The longest arguments text (Application themes).
pub const ARGUMENTS_MAX: usize = 250;
/// The longest address a Url or YouTube theme has as its source.
pub const SOURCE_MAX: usize = 250;
/// The extensions a picked cover may have, lower case, without the dot.
pub const COVER_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "tiff", "webp"];
/// The extensions a picked preview may have, lower case, without the dot.
pub const PREVIEW_EXTENSIONS: [&str; 1] = ["gif"];

/// The field a rule refused.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldError {
    /// The title is empty or too long.
    Title,
    /// The description is empty or too long.
    Description,
    /// The author is empty or too long.
    Author,
    /// The contact is neither an address nor a mail, or too long.
    Contact,
    /// The tags are too many, too long, or a tag is blank.
    Tags,
    /// The arguments are too long.
    Arguments,
    /// The address of a Url theme is not an address.
    Url,
    /// The address of a YouTube theme is not a video or playlist address.
    YouTube,
    /// The source of a theme that has a file source is empty.
    Source,
}

/// The text fields of a theme as the create dialog and the edit dialog hold them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeFields {
    /// The title.
    pub title: String,
    /// The description.
    pub description: String,
    /// The author.
    pub author: String,
    /// The contact.
    pub contact: String,
    /// The tags, in the order typed.
    pub tags: Vec<String>,
    /// The arguments (Application themes only).
    pub arguments: Option<String>,
    /// The address (Url and YouTube) or the source file (the other types).
    pub source: String,
}

/// The length of `text` the way .NET counts it: UTF-16 code units.
#[must_use]
pub fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Whether `text` is 1 to `max` characters long.
fn within(text: &str, max: usize) -> bool {
    (1..=max).contains(&length(text))
}

/// Checks one tag as the dialog does after it is trimmed: 1 to [`TAG_MAX`] characters, not blank.
fn tag_ok(tag: &str) -> bool {
    within(tag, TAG_MAX) && !tag.trim().is_empty()
}

/// Reads the tags field as the C# dialog does. Empty means no tags. With a comma the text is split, each part trimmed, and
/// there are 1 to [`TAGS_MAX`] tags of 1 to [`TAG_MAX`] characters, none blank; without a comma the text itself is one tag of
/// 1 to [`TAG_MAX`] characters (counted before it is trimmed, as the dialog counts it) that is not blank. The field holds at most
/// [`TAGS_TEXT_MAX`] characters.
///
/// # Errors
///
/// [`FieldError::Tags`] for a text the dialog refuses.
pub fn parse_tags(text: &str) -> Result<Vec<String>, FieldError> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    if length(text) > TAGS_TEXT_MAX {
        return Err(FieldError::Tags);
    }
    if text.contains(',') {
        let tags: Vec<String> = text.split(',').map(|tag| tag.trim().to_owned()).collect();
        if tags.len() > TAGS_MAX || !tags.iter().all(|tag| tag_ok(tag)) {
            return Err(FieldError::Tags);
        }
        Ok(tags)
    } else if tag_ok(text) {
        Ok(vec![text.trim().to_owned()])
    } else {
        Err(FieldError::Tags)
    }
}

/// Whether `contact` is what the dialog accepts as a contact: an address or a mail.
fn contact_ok(contact: &str) -> bool {
    within(contact, CONTACT_MAX) && (is_url(contact) || is_mail(contact))
}

/// Checks the fields of a theme of `kind` in the order of the C# dialog: the source of a Url or YouTube theme, then title,
/// description, author, contact, tags and, for an Application, the arguments. The first refused field is the error.
///
/// A theme with a file source (Gif, Web, Video, Application) only needs its source named here; that the file exists and is
/// the right type is the business of the job that copies it.
///
/// # Errors
///
/// The [`FieldError`] of the first field a rule refuses.
pub fn validate_fields(fields: &ThemeFields, kind: WallpaperType) -> Result<(), FieldError> {
    match kind {
        WallpaperType::Url => {
            if length(&fields.source) > SOURCE_MAX || !is_url(&fields.source) {
                return Err(FieldError::Url);
            }
        }
        WallpaperType::YouTube => {
            if length(&fields.source) > SOURCE_MAX || !is_youtube_all(&fields.source) {
                return Err(FieldError::YouTube);
            }
        }
        WallpaperType::Gif | WallpaperType::Web | WallpaperType::Video | WallpaperType::Application => {
            if fields.source.is_empty() {
                return Err(FieldError::Source);
            }
        }
    }
    validate_texts(fields, kind)
}

/// [`validate_fields`] without the source: the title, description, author, contact, tags and, for an Application, the arguments.
/// The Edit dialog changes none of the source, so a save checks only these (a theme whose stored source is odd can still have
/// its texts edited).
///
/// # Errors
///
/// The [`FieldError`] of the first field a rule refuses.
pub fn validate_texts(fields: &ThemeFields, kind: WallpaperType) -> Result<(), FieldError> {
    if !within(&fields.title, TITLE_MAX) {
        return Err(FieldError::Title);
    }
    if !within(&fields.description, DESCRIPTION_MAX) {
        return Err(FieldError::Description);
    }
    if !within(&fields.author, AUTHOR_MAX) {
        return Err(FieldError::Author);
    }
    if !contact_ok(&fields.contact) {
        return Err(FieldError::Contact);
    }
    let trimmed: Vec<&str> = fields.tags.iter().map(|tag| tag.trim()).collect();
    if trimmed.len() > TAGS_MAX || trimmed.iter().any(|tag| !tag_ok(tag) || tag.contains(',')) {
        return Err(FieldError::Tags);
    }
    if kind == WallpaperType::Application
        && fields
            .arguments
            .as_deref()
            .is_some_and(|arguments| length(arguments) > ARGUMENTS_MAX)
    {
        return Err(FieldError::Arguments);
    }
    Ok(())
}

/// Checks the per-language texts of a theme the way the Edit dialog saves them: every key is the upper case code of one of the
/// 25 languages, and each entry has a title of 1 to [`TITLE_MAX`] and a description of 1 to [`DESCRIPTION_MAX`] characters (a
/// language with only one of the two is not saved, the dialog asks for both or for none). An empty map is fine: the theme then
/// has no localization.
///
/// # Errors
///
/// [`FieldError::Title`] for a code that is not one of the 25 (such an entry is refused as a whole, and the Portal only offers
/// the 25) or a title out of range, [`FieldError::Description`] for a description out of range.
pub fn validate_localization(entries: &BTreeMap<String, LocalizedText>) -> Result<(), FieldError> {
    for (code, text) in entries {
        if !language::ALL.iter().any(|known| known.code() == code) {
            return Err(FieldError::Title);
        }
        if !within(&text.title, TITLE_MAX) {
            return Err(FieldError::Title);
        }
        if !within(&text.description, DESCRIPTION_MAX) {
            return Err(FieldError::Description);
        }
    }
    Ok(())
}

/// Whether `code` is the stored form (upper case) of one of the 25 languages.
#[must_use]
pub fn is_language_code(code: &str) -> bool {
    Language::from_code(code).is_some_and(|known| known.code() == code)
}

/// The upper case code of the language that `code` spells in any letter case (the legacy dictionary lookups of a theme's texts ignore
/// case, and nothing else: no trimming), or none when it is none of the 25. The Edit dialog shows and saves a language under this
/// code; an entry of `Localization` that has no such code is not the dialog's and a save leaves it as it is.
#[must_use]
pub fn known_language_code(code: &str) -> Option<&'static str> {
    language::ALL
        .iter()
        .map(Language::code)
        .find(|known| known.eq_ignore_ascii_case(code))
}

/// The next version of a theme after a save, as the C# `Versionly.Increment` computes it: the revision goes up by one, and a
/// component above 9 becomes 0 and carries into the one before it (1.0.0.9 becomes 1.0.1.0, 1.9.9.9 becomes 2.0.0.0). A
/// version without a build or a revision cannot be written as four components, which made the legacy `new Version(...)` throw
/// and its `catch` return 0.0.0.0, so it is 0.0.0.0 here too; so is a component that would overflow.
#[must_use]
pub fn increment_version(version: LegacyVersion) -> LegacyVersion {
    const ZERO: LegacyVersion = LegacyVersion::new(0, 0, 0, 0);
    if version.build < 0 {
        return ZERO;
    }
    let (mut major, mut minor, mut build) = (version.major, version.minor, version.build);
    let Some(mut revision) = version.revision.max(-1).checked_add(1) else {
        return ZERO;
    };
    if revision > 9 {
        revision = 0;
        let Some(next) = build.checked_add(1) else {
            return ZERO;
        };
        build = next;
    }
    if build > 9 {
        build = 0;
        let Some(next) = minor.checked_add(1) else {
            return ZERO;
        };
        minor = next;
    }
    if minor > 9 {
        minor = 0;
        let Some(next) = major.checked_add(1) else {
            return ZERO;
        };
        major = next;
    }
    LegacyVersion::new(major, minor, build, revision)
}

/// The file a theme installed from the premium store carries; such a theme is neither exported nor published.
pub const PREMIUM_FILE: &str = "SucrosePremium.json";

/// `title` as a file name: the characters a Windows file name cannot hold (`"`, `<`, `>`, `|`, `:`, `*`, `?`, `\`, `/` and the
/// control characters) are removed, nothing else changes (the legacy `Clean.FileName`, which drops `Path.GetInvalidFileNameChars()`).
/// The same set on every OS, so an archive exported on one OS has a name every OS accepts.
#[must_use]
pub fn file_name_for(title: &str) -> String {
    title
        .chars()
        .filter(|one| {
            !(one.is_control() && u32::from(*one) < 32)
                && !matches!(one, '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/')
        })
        .collect()
}

/// Whether `path` has one of `allowed` as its extension, in any letter case.
#[must_use]
pub fn has_extension(path: &str, allowed: &[&str]) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| allowed.iter().any(|one| extension.eq_ignore_ascii_case(one)))
}

/// The address inside the text of an Internet Shortcut (`.url`) file, as the legacy `ParseUrlShortcut` reads it: the first
/// line that starts with `URL=` in any letter case gives the address, trimmed. Unlike the legacy, which passed any text on, only
/// an http or https address the theme check accepts ([`is_url`]) is returned, so a `file:`, `javascript:` or other scheme, an
/// address that is not one and a file without a `URL=` line give `None`.
#[must_use]
pub fn shortcut_address(text: &str) -> Option<String> {
    let line = text
        .trim_start_matches('\u{feff}')
        .lines()
        .find(|line| line.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("URL=")))?;
    let address = line[4..].trim();
    is_url(address).then(|| address.to_owned())
}

/// The title a dropped file prefills Create Theme with (the legacy `GetTitle`): the file name without its extension.
#[must_use]
pub fn prefill_title(name: &str) -> String {
    name.to_owned()
}

/// The description a dropped file prefills Create Theme with (the legacy `GetDescription`): `<name> - <Type> Wallpaper`, the
/// type written as its legacy enum name (`Gif`, `Url`, `Web`, `Video`, `YouTube`, `Application`).
#[must_use]
pub fn prefill_description(name: &str, kind: WallpaperType) -> String {
    let kind = match kind {
        WallpaperType::Gif => "Gif",
        WallpaperType::Url => "Url",
        WallpaperType::Web => "Web",
        WallpaperType::Video => "Video",
        WallpaperType::YouTube => "YouTube",
        WallpaperType::Application => "Application",
    };
    format!("{name} - {kind} Wallpaper")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn author_shortcut_address_reads_the_first_url_line() {
        let text = "[InternetShortcut]\r\nURL=https://x.example/a\r\nIconIndex=0\r\n";
        assert_eq!(shortcut_address(text).as_deref(), Some("https://x.example/a"));
        // Any letter case of the key, spaces around the address, and a byte order mark before the first line.
        assert_eq!(
            shortcut_address("\u{feff}[InternetShortcut]\nurl=  http://x.example/b \n").as_deref(),
            Some("http://x.example/b")
        );
        assert_eq!(
            shortcut_address("[InternetShortcut]\nUrl=https://www.youtube.com/watch?v=aaaaaaaaaaa").as_deref(),
            Some("https://www.youtube.com/watch?v=aaaaaaaaaaa")
        );
        // Only the first URL= line counts, as in the legacy reader, even when a later one is usable.
        assert_eq!(shortcut_address("URL=nonsense\nURL=https://x.example/c"), None);
        // Another scheme, no host and no URL line give nothing.
        assert_eq!(
            shortcut_address("[InternetShortcut]\nURL=file:///C:/Windows/notepad.exe"),
            None
        );
        assert_eq!(shortcut_address("URL=javascript:alert(1)"), None);
        assert_eq!(shortcut_address("URL=ftp://x.example/file"), None);
        assert_eq!(shortcut_address("URL=https://localhost/"), None);
        assert_eq!(shortcut_address("[InternetShortcut]\nIconIndex=0\n"), None);
        assert_eq!(shortcut_address(""), None);
        // A line that merely contains the key does not count, and a short or multi-byte line does not panic.
        assert_eq!(shortcut_address("X URL=https://x.example/"), None);
        assert_eq!(shortcut_address("UR\n\u{e9}\u{e9}\u{e9}\u{e9}=1"), None);
    }

    #[test]
    fn author_prefills_follow_the_legacy_texts() {
        assert_eq!(prefill_title("Holiday Clip"), "Holiday Clip");
        assert_eq!(
            prefill_description("Holiday Clip", WallpaperType::Video),
            "Holiday Clip - Video Wallpaper"
        );
        for (kind, name) in [
            (WallpaperType::Gif, "Gif"),
            (WallpaperType::Url, "Url"),
            (WallpaperType::Web, "Web"),
            (WallpaperType::Video, "Video"),
            (WallpaperType::YouTube, "YouTube"),
            (WallpaperType::Application, "Application"),
        ] {
            assert_eq!(prefill_description("n", kind), format!("n - {name} Wallpaper"));
        }
    }

    #[test]
    fn author_file_name_for_cleans_like_the_legacy_helper() {
        // Clean.FileName removes the invalid characters and keeps everything else, a trailing dot or space and the letters of
        // any script included.
        assert_eq!(file_name_for("a:b/c?*"), "abc");
        assert_eq!(file_name_for("\"x\" <y> |z| a\\b"), "x y z ab");
        assert_eq!(file_name_for("tab\there\nnow\u{1f}\0"), "tabherenow");
        assert_eq!(file_name_for("Gece Yağmuru. "), "Gece Yağmuru. ");
        assert_eq!(
            file_name_for("\u{4e2d}\u{6587} \u{1f327}"),
            "\u{4e2d}\u{6587} \u{1f327}"
        );
        assert_eq!(file_name_for("???"), "");
    }

    fn fields() -> ThemeFields {
        ThemeFields {
            title: "A title".to_owned(),
            description: "A description".to_owned(),
            author: "An author".to_owned(),
            contact: "https://example.com/me".to_owned(),
            tags: Vec::new(),
            arguments: None,
            source: "https://example.com/page".to_owned(),
        }
    }

    fn check(change: impl FnOnce(&mut ThemeFields)) -> Result<(), FieldError> {
        let mut fields = fields();
        change(&mut fields);
        validate_fields(&fields, WallpaperType::Url)
    }

    #[test]
    fn author_limits_accept_the_limit_and_refuse_one_more() {
        assert_eq!(check(|_| {}), Ok(()));
        assert_eq!(check(|f| f.title = "t".repeat(TITLE_MAX)), Ok(()));
        assert_eq!(check(|f| f.title = "t".repeat(TITLE_MAX + 1)), Err(FieldError::Title));
        assert_eq!(check(|f| f.title.clear()), Err(FieldError::Title));
        assert_eq!(check(|f| f.description = "d".repeat(DESCRIPTION_MAX)), Ok(()));
        assert_eq!(
            check(|f| f.description = "d".repeat(DESCRIPTION_MAX + 1)),
            Err(FieldError::Description)
        );
        assert_eq!(check(|f| f.description.clear()), Err(FieldError::Description));
        assert_eq!(check(|f| f.author = "a".repeat(AUTHOR_MAX)), Ok(()));
        assert_eq!(
            check(|f| f.author = "a".repeat(AUTHOR_MAX + 1)),
            Err(FieldError::Author)
        );
        assert_eq!(check(|f| f.author.clear()), Err(FieldError::Author));
        // A mail of exactly the limit passes and one character more does not.
        let mail = |len: usize| format!("{}@example.com", "a".repeat(len - "@example.com".len()));
        assert_eq!(check(|f| f.contact = mail(CONTACT_MAX)), Ok(()));
        assert_eq!(check(|f| f.contact = mail(CONTACT_MAX + 1)), Err(FieldError::Contact));
        assert_eq!(check(|f| f.contact.clear()), Err(FieldError::Contact));
        assert_eq!(
            check(|f| f.contact = "not a contact".to_owned()),
            Err(FieldError::Contact)
        );
        // Characters count as .NET counts them: a character outside the basic plane is two.
        assert_eq!(check(|f| f.title = "\u{1F600}".repeat(TITLE_MAX / 2)), Ok(()));
        assert_eq!(
            check(|f| f.title = "\u{1F600}".repeat(TITLE_MAX / 2 + 1)),
            Err(FieldError::Title)
        );
        // The first refused field wins, in the order of the dialog.
        assert_eq!(
            check(|f| {
                f.title.clear();
                f.author.clear();
            }),
            Err(FieldError::Title)
        );
        // Arguments are an Application's only.
        let mut application = fields();
        application.source = "app.exe".to_owned();
        application.arguments = Some("a".repeat(ARGUMENTS_MAX));
        assert_eq!(validate_fields(&application, WallpaperType::Application), Ok(()));
        application.arguments = Some("a".repeat(ARGUMENTS_MAX + 1));
        assert_eq!(
            validate_fields(&application, WallpaperType::Application),
            Err(FieldError::Arguments)
        );
        assert_eq!(validate_fields(&application, WallpaperType::Video), Ok(()));
        application.source.clear();
        assert_eq!(
            validate_fields(&application, WallpaperType::Video),
            Err(FieldError::Source)
        );
    }

    #[test]
    fn author_tags_follow_the_legacy_parsing() {
        assert_eq!(parse_tags(""), Ok(Vec::new()), "empty: no tags");
        assert_eq!(parse_tags("one"), Ok(vec!["one".to_owned()]));
        assert_eq!(parse_tags("  one "), Ok(vec!["one".to_owned()]), "one tag is trimmed");
        assert_eq!(
            parse_tags("a, b ,c"),
            Ok(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]),
            "the order typed, each trimmed"
        );
        assert_eq!(parse_tags("a,b,c,d,e").map(|tags| tags.len()), Ok(5), "exactly 5 pass");
        assert_eq!(parse_tags("a,b,c,d,e,f"), Err(FieldError::Tags), "6 fail");
        assert_eq!(parse_tags("a,,b"), Err(FieldError::Tags), "a blank tag");
        assert_eq!(parse_tags("a, ,b"), Err(FieldError::Tags), "a tag of spaces");
        assert_eq!(
            parse_tags("a,"),
            Err(FieldError::Tags),
            "a trailing comma leaves a blank tag"
        );
        assert_eq!(parse_tags("   "), Err(FieldError::Tags), "spaces only, no comma");
        assert_eq!(parse_tags(&"t".repeat(TAG_MAX)).map(|tags| tags.len()), Ok(1));
        assert_eq!(
            parse_tags(&"t".repeat(TAG_MAX + 1)),
            Err(FieldError::Tags),
            "21 characters"
        );
        assert_eq!(
            parse_tags(&format!("a,{}", "t".repeat(TAG_MAX + 1))),
            Err(FieldError::Tags)
        );
        // The field holds 104 characters: five tags of 20 and four commas.
        let full = vec!["t".repeat(TAG_MAX); TAGS_MAX].join(",");
        assert_eq!(length(&full), TAGS_TEXT_MAX);
        assert_eq!(parse_tags(&full).map(|tags| tags.len()), Ok(5), "104 characters pass");
        assert_eq!(
            parse_tags(&format!("{full} ")),
            Err(FieldError::Tags),
            "105 characters fail"
        );
        // The tags a request carries are checked on their own.
        assert_eq!(check(|f| f.tags = vec!["a".to_owned(); TAGS_MAX]), Ok(()));
        assert_eq!(
            check(|f| f.tags = vec!["a".to_owned(); TAGS_MAX + 1]),
            Err(FieldError::Tags)
        );
        assert_eq!(check(|f| f.tags = vec![" ".to_owned()]), Err(FieldError::Tags));
        assert_eq!(check(|f| f.tags = vec!["a,b".to_owned()]), Err(FieldError::Tags));
        assert_eq!(check(|f| f.tags = vec!["t".repeat(TAG_MAX + 1)]), Err(FieldError::Tags));
    }

    #[test]
    fn author_contact_is_a_url_or_a_mail() {
        for good in ["https://example.com", "http://example.com/a?b=c", "someone@example.com"] {
            assert_eq!(check(|f| f.contact = good.to_owned()), Ok(()), "{good}");
        }
        for bad in [
            "example.com",
            "ftp://example.com",
            "someone@example",
            "@example.com",
            " ",
        ] {
            assert_eq!(check(|f| f.contact = bad.to_owned()), Err(FieldError::Contact), "{bad}");
        }
    }

    #[test]
    fn author_url_and_youtube_sources() {
        assert_eq!(check(|f| f.source = "https://example.com".to_owned()), Ok(()));
        assert_eq!(check(|f| f.source = "example.com".to_owned()), Err(FieldError::Url));
        assert_eq!(check(|f| f.source.clear()), Err(FieldError::Url));
        let long = format!("https://example.com/{}", "a".repeat(SOURCE_MAX));
        assert_eq!(check(|f| f.source = long.clone()), Err(FieldError::Url));
        let youtube = |source: &str| {
            let mut f = fields();
            source.clone_into(&mut f.source);
            validate_fields(&f, WallpaperType::YouTube)
        };
        assert_eq!(youtube("https://www.youtube.com/watch?v=abc123"), Ok(()));
        assert_eq!(youtube("https://www.youtube.com/playlist?list=PL123"), Ok(()));
        // Legacy: only IsYouTubeAll decides, so an address without an id is accepted here (the Use gate refuses it later).
        assert_eq!(youtube("https://www.youtube.com/watch?v="), Ok(()));
        assert_eq!(youtube("https://example.com/watch?v=abc"), Err(FieldError::YouTube));
        assert_eq!(youtube("https://www.youtube.com/channel/abc"), Err(FieldError::YouTube));
        assert_eq!(youtube(""), Err(FieldError::YouTube));
    }

    #[test]
    fn author_increment_version_follows_versionly() {
        let next = |a, b, c, d| increment_version(LegacyVersion::new(a, b, c, d));
        assert_eq!(next(1, 0, 0, 0), LegacyVersion::new(1, 0, 0, 1));
        assert_eq!(next(1, 0, 0, 8), LegacyVersion::new(1, 0, 0, 9));
        assert_eq!(
            next(1, 0, 0, 9),
            LegacyVersion::new(1, 0, 1, 0),
            "the revision carries into the build"
        );
        assert_eq!(
            next(1, 0, 9, 9),
            LegacyVersion::new(1, 1, 0, 0),
            "the build carries into the minor"
        );
        assert_eq!(
            next(1, 9, 9, 9),
            LegacyVersion::new(2, 0, 0, 0),
            "and the minor into the major"
        );
        assert_eq!(
            next(1, 0, 12, 3),
            LegacyVersion::new(1, 1, 0, 4),
            "a build above 9 carries even without a revision carry"
        );
        // 1.0 has no build and no revision: the legacy constructor threw and the catch returned 0.0.0.0.
        assert_eq!(next(1, 0, -1, -1), LegacyVersion::new(0, 0, 0, 0));
        // 1.0.0 has a build and no revision: the revision is -1 + 1.
        assert_eq!(next(1, 0, 0, -1), LegacyVersion::new(1, 0, 0, 0));
        assert_eq!(
            next(1, 0, 0, i32::MAX),
            LegacyVersion::new(0, 0, 0, 0),
            "int.MaxValue + 1 wraps negative in C#, the constructor throws, the catch returns 0.0.0.0"
        );
        assert_eq!(
            next(i32::MAX, 9, 9, 9),
            LegacyVersion::new(0, 0, 0, 0),
            "an overflow is the legacy catch too"
        );
    }

    #[test]
    fn author_localization_needs_both_texts_and_known_codes() {
        let entry = |title: &str, description: &str| LocalizedText {
            title: title.to_owned(),
            description: description.to_owned(),
        };
        let one = |code: &str, text: LocalizedText| BTreeMap::from([(code.to_owned(), text)]);
        assert_eq!(
            validate_localization(&BTreeMap::new()),
            Ok(()),
            "no localization is fine"
        );
        assert_eq!(validate_localization(&one("TR", entry("Başlık", "Açıklama"))), Ok(()));
        assert_eq!(
            validate_localization(&one("TR", entry("", "Açıklama"))),
            Err(FieldError::Title)
        );
        assert_eq!(
            validate_localization(&one("TR", entry("Başlık", ""))),
            Err(FieldError::Description)
        );
        assert_eq!(
            validate_localization(&one("TR", entry(&"t".repeat(TITLE_MAX + 1), "d"))),
            Err(FieldError::Title)
        );
        assert_eq!(
            validate_localization(&one("TR", entry("t", &"d".repeat(DESCRIPTION_MAX + 1)))),
            Err(FieldError::Description)
        );
        assert_eq!(
            validate_localization(&one("TR", entry(&"t".repeat(TITLE_MAX), &"d".repeat(DESCRIPTION_MAX)))),
            Ok(())
        );
        // Only the 25 codes, upper case: the file the legacy app writes uses the stored form.
        assert_eq!(
            validate_localization(&one("tr", entry("t", "d"))),
            Err(FieldError::Title)
        );
        assert_eq!(
            validate_localization(&one("XX", entry("t", "d"))),
            Err(FieldError::Title)
        );
        assert_eq!(validate_localization(&one("", entry("t", "d"))), Err(FieldError::Title));
        for code in language::ALL.map(|known| known.code()) {
            assert!(is_language_code(code));
            assert_eq!(validate_localization(&one(code, entry("t", "d"))), Ok(()), "{code}");
        }
        assert!(!is_language_code("tr") && !is_language_code("XX"));
        // A known language in another letter case is that language; anything else is not one, and nothing is trimmed.
        assert_eq!(known_language_code("tr"), Some("TR"));
        assert_eq!(known_language_code("Zh"), Some("ZH"));
        assert_eq!(known_language_code("TR"), Some("TR"));
        for other in ["XX", "", " TR", "TR ", "TUR", "tr-TR"] {
            assert_eq!(known_language_code(other), None, "{other:?}");
        }
    }

    #[test]
    fn author_extensions_are_matched_in_any_letter_case() {
        assert!(has_extension("C:\\a\\Cover.PNG", &COVER_EXTENSIONS));
        assert!(has_extension("/a/b.webp", &COVER_EXTENSIONS));
        assert!(!has_extension("/a/b.gif", &COVER_EXTENSIONS));
        assert!(!has_extension("/a/png", &COVER_EXTENSIONS));
        assert!(has_extension("/a/b.GIF", &PREVIEW_EXTENSIONS));
        assert!(!has_extension("/a/b.png", &PREVIEW_EXTENSIONS));
    }
}

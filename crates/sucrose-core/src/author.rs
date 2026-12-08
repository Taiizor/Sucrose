//! The legacy field rules of a theme's text fields, once, for Create, Edit and the archive check (THEM-01, THEM-02): the limits
//! of the C# create dialog (`ThemeCreate.xaml` `MaxLength` and the checks of `ThemeCreate.xaml.cs`), the parsing of the tags
//! text, and the file extensions a picked cover or preview may have.
//!
//! The Portal checks the fields to help the person typing; the service runs [`validate_fields`] again before it writes
//! anything, because a request from the Portal is not trusted (T-05-92). Lengths count UTF-16 code units, as .NET's
//! `string.Length` and a WPF `MaxLength` do, so a text the C# dialog accepted is accepted here and the other way round.

use serde::{Deserialize, Serialize};

use crate::{
    archive::{is_mail, is_youtube_all},
    library::is_url,
    theme::WallpaperType,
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

/// Whether `path` has one of `allowed` as its extension, in any letter case.
#[must_use]
pub fn has_extension(path: &str, allowed: &[&str]) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| allowed.iter().any(|one| extension.eq_ignore_ascii_case(one)))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn author_extensions_are_matched_in_any_letter_case() {
        assert!(has_extension("C:\\a\\Cover.PNG", &COVER_EXTENSIONS));
        assert!(has_extension("/a/b.webp", &COVER_EXTENSIONS));
        assert!(!has_extension("/a/b.gif", &COVER_EXTENSIONS));
        assert!(!has_extension("/a/png", &COVER_EXTENSIONS));
        assert!(has_extension("/a/b.GIF", &PREVIEW_EXTENSIONS));
        assert!(!has_extension("/a/b.png", &PREVIEW_EXTENSIONS));
    }
}

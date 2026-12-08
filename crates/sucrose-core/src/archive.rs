//! Theme archives (`.zip`): the legacy check (`CompatibilityType`, FMT-04), the safe extraction into a staging folder
//! and the export (THEM-04, THEM-05). The archive is untrusted content (05-RESEARCH T9): nothing is written before the
//! check passed, and the extraction refuses what the legacy extraction would have followed.
//!
//! The check is pure and returns the first failure in the order of the C# `Archive.Check` (docs/legacy/formats.md `3).

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    compatible::{COMPATIBLE_FILE, CompatibleKey, parse_compatible},
    library::is_url,
    properties::{ControlKind, PROPERTIES_FILE, parse_properties},
    theme::{INFO_FILE, WallpaperType},
    version::LegacyVersion,
};

/// How a theme archive check ended: the 53 values of the legacy `CompatibilityType` in their declaration order (the order is
/// the wire order, so a value is never moved). `Pass` means the archive is a theme the app accepts.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompatibilityType {
    /// The legacy value `Pass`.
    Pass,
    /// The legacy value `Tags`.
    Tags,
    /// The legacy value `Type`.
    Type,
    /// The legacy value `Title`.
    Title,
    /// The legacy value `Access`.
    Access,
    /// The legacy value `Author`.
    Author,
    /// The legacy value `Folder`.
    Folder,
    /// The legacy value `Locked`.
    Locked,
    /// The legacy value `Source`.
    Source,
    /// The legacy value `Contact`.
    Contact,
    /// The legacy value `Encrypt`.
    Encrypt,
    /// The legacy value `Preview`.
    Preview,
    /// The legacy value `ZipType`.
    ZipType,
    /// The legacy value `InfoFile`.
    InfoFile,
    /// The legacy value `LoopMode`.
    LoopMode,
    /// The legacy value `NotFound`.
    NotFound,
    /// The legacy value `Arguments`.
    Arguments,
    /// The legacy value `EmptyInfo`.
    EmptyInfo,
    /// The legacy value `Extension`.
    Extension,
    /// The legacy value `ThemeType`.
    ThemeType,
    /// The legacy value `Thumbnail`.
    Thumbnail,
    /// The legacy value `AppVersion`.
    AppVersion,
    /// The legacy value `InvalidUrl`.
    InvalidUrl,
    /// The legacy value `SystemBios`.
    SystemBios,
    /// The legacy value `SystemDate`.
    SystemDate,
    /// The legacy value `Description`.
    Description,
    /// The legacy value `InvalidFile`.
    InvalidFile,
    /// The legacy value `InvalidInfo`.
    InvalidInfo,
    /// The legacy value `InvalidTags`.
    InvalidTags,
    /// The legacy value `ShuffleMode`.
    ShuffleMode,
    /// The legacy value `StretchMode`.
    StretchMode,
    /// The legacy value `SystemAudio`.
    SystemAudio,
    /// The legacy value `SystemTheme`.
    SystemTheme,
    /// The legacy value `TriggerTime`.
    TriggerTime,
    /// The legacy value `VolumeLevel`.
    VolumeLevel,
    /// The legacy value `Localization`.
    Localization,
    /// The legacy value `PropertyList`.
    PropertyList,
    /// The legacy value `SystemMemory`.
    SystemMemory,
    /// The legacy value `SystemBattery`.
    SystemBattery,
    /// The legacy value `SystemGraphic`.
    SystemGraphic,
    /// The legacy value `SystemNetwork`.
    SystemNetwork,
    /// The legacy value `SystemStorage`.
    SystemStorage,
    /// The legacy value `InvalidContact`.
    InvalidContact,
    /// The legacy value `EmptyCompatible`.
    EmptyCompatible,
    /// The legacy value `EmptyProperties`.
    EmptyProperties,
    /// The legacy value `SystemProcessor`.
    SystemProcessor,
    /// The legacy value `InvalidExtension`.
    InvalidExtension,
    /// The legacy value `PropertyListener`.
    PropertyListener,
    /// The legacy value `InvalidCompatible`.
    InvalidCompatible,
    /// The legacy value `InvalidProperties`.
    InvalidProperties,
    /// The legacy value `SystemMotherboard`.
    SystemMotherboard,
    /// The legacy value `PropertyLocalization`.
    PropertyLocalization,
    /// The legacy value `UnforeseenConsequences`.
    UnforeseenConsequences,
}

impl CompatibilityType {
    /// All values in the legacy declaration order.
    pub const ALL: [Self; 53] = [
        Self::Pass,
        Self::Tags,
        Self::Type,
        Self::Title,
        Self::Access,
        Self::Author,
        Self::Folder,
        Self::Locked,
        Self::Source,
        Self::Contact,
        Self::Encrypt,
        Self::Preview,
        Self::ZipType,
        Self::InfoFile,
        Self::LoopMode,
        Self::NotFound,
        Self::Arguments,
        Self::EmptyInfo,
        Self::Extension,
        Self::ThemeType,
        Self::Thumbnail,
        Self::AppVersion,
        Self::InvalidUrl,
        Self::SystemBios,
        Self::SystemDate,
        Self::Description,
        Self::InvalidFile,
        Self::InvalidInfo,
        Self::InvalidTags,
        Self::ShuffleMode,
        Self::StretchMode,
        Self::SystemAudio,
        Self::SystemTheme,
        Self::TriggerTime,
        Self::VolumeLevel,
        Self::Localization,
        Self::PropertyList,
        Self::SystemMemory,
        Self::SystemBattery,
        Self::SystemGraphic,
        Self::SystemNetwork,
        Self::SystemStorage,
        Self::InvalidContact,
        Self::EmptyCompatible,
        Self::EmptyProperties,
        Self::SystemProcessor,
        Self::InvalidExtension,
        Self::PropertyListener,
        Self::InvalidCompatible,
        Self::InvalidProperties,
        Self::SystemMotherboard,
        Self::PropertyLocalization,
        Self::UnforeseenConsequences,
    ];

    /// The legacy name of the value, which is what the log line of a refused import carries.
    #[must_use]
    pub const fn legacy_name(self) -> &'static str {
        match self {
            Self::Pass => "Pass",
            Self::Tags => "Tags",
            Self::Type => "Type",
            Self::Title => "Title",
            Self::Access => "Access",
            Self::Author => "Author",
            Self::Folder => "Folder",
            Self::Locked => "Locked",
            Self::Source => "Source",
            Self::Contact => "Contact",
            Self::Encrypt => "Encrypt",
            Self::Preview => "Preview",
            Self::ZipType => "ZipType",
            Self::InfoFile => "InfoFile",
            Self::LoopMode => "LoopMode",
            Self::NotFound => "NotFound",
            Self::Arguments => "Arguments",
            Self::EmptyInfo => "EmptyInfo",
            Self::Extension => "Extension",
            Self::ThemeType => "ThemeType",
            Self::Thumbnail => "Thumbnail",
            Self::AppVersion => "AppVersion",
            Self::InvalidUrl => "InvalidUrl",
            Self::SystemBios => "SystemBios",
            Self::SystemDate => "SystemDate",
            Self::Description => "Description",
            Self::InvalidFile => "InvalidFile",
            Self::InvalidInfo => "InvalidInfo",
            Self::InvalidTags => "InvalidTags",
            Self::ShuffleMode => "ShuffleMode",
            Self::StretchMode => "StretchMode",
            Self::SystemAudio => "SystemAudio",
            Self::SystemTheme => "SystemTheme",
            Self::TriggerTime => "TriggerTime",
            Self::VolumeLevel => "VolumeLevel",
            Self::Localization => "Localization",
            Self::PropertyList => "PropertyList",
            Self::SystemMemory => "SystemMemory",
            Self::SystemBattery => "SystemBattery",
            Self::SystemGraphic => "SystemGraphic",
            Self::SystemNetwork => "SystemNetwork",
            Self::SystemStorage => "SystemStorage",
            Self::InvalidContact => "InvalidContact",
            Self::EmptyCompatible => "EmptyCompatible",
            Self::EmptyProperties => "EmptyProperties",
            Self::SystemProcessor => "SystemProcessor",
            Self::InvalidExtension => "InvalidExtension",
            Self::PropertyListener => "PropertyListener",
            Self::InvalidCompatible => "InvalidCompatible",
            Self::InvalidProperties => "InvalidProperties",
            Self::SystemMotherboard => "SystemMotherboard",
            Self::PropertyLocalization => "PropertyLocalization",
            Self::UnforeseenConsequences => "UnforeseenConsequences",
        }
    }
}

/// The longest text read from one JSON file of an archive; a longer one is invalid (the legacy read it whole).
const TEXT_CAP: u64 = 4 * 1024 * 1024;

/// The title and the author hold 1 to 50 characters (UTF-16 units, as .NET counts them).
const MAX_TITLE: usize = 50;
/// The description holds 1 to 500 characters.
const MAX_DESCRIPTION: usize = 500;
/// The contact holds 1 to 250 characters.
const MAX_CONTACT: usize = 250;
/// A theme has at most this many tags.
const MAX_TAGS: usize = 5;
/// A tag holds 1 to 20 characters.
const MAX_TAG: usize = 20;
/// The arguments hold at most this many characters.
const MAX_ARGUMENTS: usize = 250;

/// The Skylark `AppExtensionType` names.
const APP_EXTENSIONS: [&str; 2] = ["EXE", "MSI"];
/// The Skylark `WebExtensionType` names.
const WEB_EXTENSIONS: [&str; 5] = ["HTM", "XML", "HTML", "SHTML", "XHTML"];
/// The Skylark `VideoExtensionType` names.
const VIDEO_EXTENSIONS: [&str; 13] = [
    "MP4", "AVI", "MOV", "MKV", "OGV", "HEVC", "FLV", "WEBM", "WMV", "MPEG", "MPEG1", "MPEG2", "MPEG4",
];

/// The length of `text` as .NET counts it (UTF-16 code units).
fn net_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The part of an archive entry name after its last separator: `ZipArchiveEntry.Name` (empty for a folder entry).
fn entry_name(full: &str) -> &str {
    full.rsplit(['/', '\\']).next().unwrap_or(full)
}

/// Whether an entry has the Name or the FullName `wanted` (ordinal), as the legacy `Zip.CheckFile`.
fn has_file(names: &[String], wanted: &str) -> bool {
    names.iter().any(|full| full == wanted || entry_name(full) == wanted)
}

/// `Path.GetExtension`: from the last dot of the file name, or empty when there is none or the dot is the last character.
fn net_extension(path: &str) -> &str {
    let name_start = path.rfind(['/', '\\']).map_or(0, |at| at + 1);
    match path[name_start..].rfind('.') {
        Some(dot) if name_start + dot + 1 < path.len() => &path[name_start + dot..],
        _ => "",
    }
}

/// `Enum.TryParse<T>(text, true, out _)` for an enum with the member `names`: a name in any letter case, a list of names
/// separated by commas, or a number (the legacy check accepts a number as an extension).
fn enum_parse(text: &str, names: &[&str]) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    if text.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') && text.parse::<i32>().is_ok() {
        return true;
    }
    text.split(',').all(|part| {
        let part = part.trim();
        names.iter().any(|name| name.eq_ignore_ascii_case(part))
    })
}

/// The extension of `source` the way the legacy filters read it: `Path.GetExtension` with the dots removed.
fn filter_extension(source: &str) -> String {
    net_extension(source).replace('.', "")
}

fn gif_extension(source: &str) -> bool {
    filter_extension(source).eq_ignore_ascii_case("GIF")
}

fn web_extension(source: &str) -> bool {
    enum_parse(&filter_extension(source), &WEB_EXTENSIONS)
}

fn video_extension(source: &str) -> bool {
    enum_parse(&filter_extension(source), &VIDEO_EXTENSIONS)
}

fn app_extension(source: &str) -> bool {
    enum_parse(&filter_extension(source), &APP_EXTENSIONS)
}

/// Whether `text` is a mail address: the legacy `IsMail` expression `^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$`
/// written as code (no regex crate). Like .NET's `$` it accepts one final line feed.
#[must_use]
pub fn is_mail(text: &str) -> bool {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    let local_ok = !local.is_empty()
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'));
    let Some((before, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    local_ok
        && !before.is_empty()
        && before
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic())
}

/// Whether `address` is a YouTube video or playlist address as the legacy `IsYouTubeAll` reads it: a theme address
/// (`library::is_url`) that continues, after the optional lower-case `http://` or `https://` and `www.` or `music.`, with
/// `youtube.com/watch?v=` or `youtube.com/playlist?list=`.
#[must_use]
pub fn is_youtube_all(address: &str) -> bool {
    if !is_url(address) {
        return false;
    }
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
        .unwrap_or(address);
    let rest = rest
        .strip_prefix("www.")
        .or_else(|| rest.strip_prefix("music."))
        .unwrap_or(rest);
    rest.starts_with("youtube.com/watch?v=") || rest.starts_with("youtube.com/playlist?list=")
}

/// A member of a JSON object found as Newtonsoft finds a property: in any letter case, the last one when repeated.
fn member<'a>(object: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    object
        .iter()
        .rev()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

/// A string as Newtonsoft reads one: a string, or a number or boolean converted to text.
fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(if *flag { "True" } else { "False" }.to_owned()),
        _ => None,
    }
}

/// A required string member: it must be there; `null` is refused unless `allow_null` (the legacy `Required.AllowNull`).
fn required_text(
    object: &Map<String, Value>,
    name: &str,
    allow_null: bool,
) -> Result<Option<String>, CompatibilityType> {
    match member(object, name) {
        None => Err(CompatibilityType::InvalidInfo),
        Some(Value::Null) if allow_null => Ok(None),
        Some(Value::Null) => Err(CompatibilityType::InvalidInfo),
        Some(value) => text_of(value).map(Some).ok_or(CompatibilityType::InvalidInfo),
    }
}

fn required_version(object: &Map<String, Value>, name: &str) -> Result<LegacyVersion, CompatibilityType> {
    member(object, name)
        .filter(|value| !value.is_null())
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .ok_or(CompatibilityType::InvalidInfo)
}

/// What the check needs of a `SucroseInfo.json`.
struct Info {
    title: String,
    description: String,
    author: String,
    contact: String,
    thumbnail: String,
    preview: String,
    source: String,
    app_version: LegacyVersion,
    /// The wallpaper type as the legacy enum number; the legacy reader accepts any number.
    kind: i32,
    /// The tags; a `null` element is kept, because the legacy loop throws on it.
    tags: Option<Vec<Option<String>>>,
    arguments: Option<String>,
    /// The title and description of each language, in file order.
    localization: Option<Vec<(String, String)>>,
}

/// The wallpaper type of an info file: a number, or a name in any letter case or a number as text.
fn info_kind(value: &Value) -> Option<i32> {
    match value {
        Value::Number(number) => number.as_i64().and_then(|n| i32::try_from(n).ok()),
        Value::String(text) => match WallpaperType::from_name_ignore_case(text) {
            Some(kind) => i32::try_from(kind.legacy_int()).ok(),
            None => text.trim().parse::<i32>().ok(),
        },
        _ => None,
    }
}

/// Reads the info the way `Info.FromCheck` and `Info.FromJson` do: valid JSON, and every required member present.
fn parse_info_text(text: &str) -> Result<Info, CompatibilityType> {
    use CompatibilityType as C;
    let object = match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(object)) => object,
        // The legacy reader returns no object for a `null` document, and the next line throws.
        Ok(Value::Null) => return Err(C::UnforeseenConsequences),
        _ => return Err(C::InvalidInfo),
    };
    let app_version = required_version(&object, "AppVersion")?;
    required_version(&object, "Version")?;
    let text_member = |name: &str, allow_null: bool| required_text(&object, name, allow_null);
    let title = text_member("Title", false)?.unwrap_or_default();
    let thumbnail = text_member("Thumbnail", false)?.unwrap_or_default();
    let preview = text_member("Preview", false)?.unwrap_or_default();
    let description = text_member("Description", false)?.unwrap_or_default();
    let author = text_member("Author", false)?.unwrap_or_default();
    text_member("License", true)?;
    let contact = text_member("Contact", false)?.unwrap_or_default();
    let source = text_member("Source", false)?.unwrap_or_default();
    let arguments = text_member("Arguments", true)?;
    let kind = member(&object, "Type")
        .filter(|value| !value.is_null())
        .and_then(info_kind)
        .ok_or(C::InvalidInfo)?;
    let tags = match member(&object, "Tags") {
        None => return Err(C::InvalidInfo),
        Some(Value::Null) => None,
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .map(|item| match item {
                    Value::Null => Ok(None),
                    other => text_of(other).map(Some).ok_or(C::InvalidInfo),
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Some(_) => return Err(C::InvalidInfo),
    };
    let localization = match member(&object, "Localization") {
        None | Some(Value::Null) => None,
        Some(Value::Object(languages)) => Some(
            languages
                .values()
                .map(|language| {
                    let Value::Object(language) = language else {
                        return Err(C::InvalidInfo);
                    };
                    let title = required_text(language, "Title", false)?.unwrap_or_default();
                    let description = required_text(language, "Description", false)?.unwrap_or_default();
                    Ok((title, description))
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Some(_) => return Err(C::InvalidInfo),
    };
    Ok(Info {
        title,
        description,
        author,
        contact,
        thumbnail,
        preview,
        source,
        app_version,
        kind,
        tags,
        arguments,
        localization,
    })
}

/// Steps 8 to 15 of the legacy order: the fields of the info against their limits, the files it names and its type.
fn check_info(info: &Info, app: &LegacyVersion, names: &[String]) -> Result<(), CompatibilityType> {
    use CompatibilityType as C;
    if info.title.is_empty() || net_len(&info.title) > MAX_TITLE {
        return Err(C::Title);
    }
    if info.description.is_empty() || net_len(&info.description) > MAX_DESCRIPTION {
        return Err(C::Description);
    }
    if info.author.is_empty() || net_len(&info.author) > MAX_TITLE {
        return Err(C::Author);
    }
    if info.contact.is_empty() || net_len(&info.contact) > MAX_CONTACT {
        return Err(C::Contact);
    }
    if !is_url(&info.contact) && !is_mail(&info.contact) {
        return Err(C::InvalidContact);
    }
    if let Some(tags) = info.tags.as_ref().filter(|tags| !tags.is_empty()) {
        if tags.len() > MAX_TAGS {
            return Err(C::Tags);
        }
        for tag in tags {
            // A `null` tag makes the legacy loop throw.
            let tag = tag.as_deref().ok_or(C::UnforeseenConsequences)?;
            if tag.is_empty() || net_len(tag) > MAX_TAG || tag.trim().is_empty() {
                return Err(C::InvalidTags);
            }
        }
    }
    if info
        .arguments
        .as_deref()
        .is_some_and(|arguments| net_len(arguments) > MAX_ARGUMENTS)
    {
        return Err(C::Arguments);
    }
    if let Some(languages) = &info.localization {
        if languages.is_empty() {
            return Err(C::Localization);
        }
        for (title, description) in languages {
            if title.is_empty() || net_len(title) > MAX_TITLE {
                return Err(C::Title);
            }
            if description.is_empty() || net_len(description) > MAX_DESCRIPTION {
                return Err(C::Description);
            }
        }
    }
    if !has_file(names, &info.thumbnail) {
        return Err(C::Thumbnail);
    }
    if !has_file(names, &info.preview) {
        return Err(C::Preview);
    }
    if info.app_version > *app {
        return Err(C::AppVersion);
    }
    if info.kind >= 6 {
        return Err(C::Type);
    }
    check_source(info, names)
}

/// Step 15: what `Source` must be for the type. An address or a file of the archive, with the extension of the type.
fn check_source(info: &Info, names: &[String]) -> Result<(), CompatibilityType> {
    use CompatibilityType as C;
    let source = info.source.as_str();
    let file_or_address = |extension_ok: bool| {
        if !is_url(source) && !has_file(names, source) {
            Err(C::Source)
        } else if !extension_ok {
            Err(C::InvalidExtension)
        } else {
            Ok(())
        }
    };
    let file_only = |extension_ok: bool| {
        if !has_file(names, source) {
            Err(C::Source)
        } else if !extension_ok {
            Err(C::InvalidExtension)
        } else {
            Ok(())
        }
    };
    match info.kind {
        0 => file_or_address(gif_extension(source)),
        1 if !is_url(source) => Err(C::InvalidUrl),
        2 => file_only(web_extension(source)),
        3 => file_or_address(video_extension(source)),
        4 if !is_youtube_all(source) => Err(C::InvalidUrl),
        5 => file_only(app_extension(source)),
        _ => Ok(()),
    }
}

/// What reading one text file of the archive gave.
enum TextRead {
    /// The text, without a byte order mark; never empty.
    Text(String),
    /// Not there under that full name, not readable, or empty.
    Empty,
    /// Longer than [`TEXT_CAP`].
    TooBig,
}

/// Reads the entry with the full name `wanted` (`GetEntry(FullName)`: a file in a folder is not found by its short name).
fn read_text(archive: &mut ZipArchive<File>, names: &[String], wanted: &str) -> TextRead {
    let Some(index) = names.iter().position(|full| full == wanted) else {
        return TextRead::Empty;
    };
    let Ok(entry) = archive.by_index(index) else {
        return TextRead::Empty;
    };
    let mut bytes = Vec::new();
    if entry.take(TEXT_CAP + 1).read_to_end(&mut bytes).is_err() {
        return TextRead::Empty;
    }
    if bytes.len() as u64 > TEXT_CAP {
        return TextRead::TooBig;
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    if text.is_empty() {
        TextRead::Empty
    } else {
        TextRead::Text(text.to_owned())
    }
}

/// Steps 16: the optional `SucroseProperties.json`.
fn check_properties(archive: &mut ZipArchive<File>, names: &[String]) -> Result<(), CompatibilityType> {
    use CompatibilityType as C;
    if !has_file(names, PROPERTIES_FILE) {
        return Ok(());
    }
    let text = match read_text(archive, names, PROPERTIES_FILE) {
        TextRead::Text(text) => text,
        TextRead::Empty => return Err(C::EmptyProperties),
        TextRead::TooBig => return Err(C::InvalidProperties),
    };
    let object = match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(object)) => object,
        Ok(Value::Null) => return Err(C::UnforeseenConsequences),
        _ => return Err(C::InvalidProperties),
    };
    // Both members are required and not `null`; the controls are read as the Portal reads them.
    for name in ["PropertyListener", "PropertyList"] {
        if member(&object, name).is_none_or(Value::is_null) {
            return Err(C::InvalidProperties);
        }
    }
    let properties = parse_properties(&text).map_err(|_| C::InvalidProperties)?;
    // The Portal keeps a control of an unknown type; the legacy reader throws on it, so the archive check refuses it.
    if properties
        .list
        .iter()
        .any(|(_, control)| matches!(control.kind, ControlKind::Unknown { .. }))
    {
        return Err(C::InvalidProperties);
    }
    if !properties.listener.is_empty() && (!properties.listener.contains("{0}") || !properties.listener.contains("{1}"))
    {
        return Err(C::PropertyListener);
    }
    if properties.list.is_empty() {
        return Err(C::PropertyList);
    }
    if member(&object, "PropertyLocalization")
        .is_some_and(|value| matches!(value, Value::Object(map) if map.is_empty()))
    {
        return Err(C::PropertyLocalization);
    }
    Ok(())
}

/// The value that reports an empty or wrong live-data template of `key`.
fn compatible_code(key: CompatibleKey) -> CompatibilityType {
    CompatibilityType::ALL
        .into_iter()
        .find(|code| code.legacy_name() == key.name())
        .unwrap_or(CompatibilityType::UnforeseenConsequences)
}

/// Step 17: the optional `SucroseCompatible.json`: every template that is not empty holds `{0}`.
fn check_compatible(archive: &mut ZipArchive<File>, names: &[String]) -> Result<(), CompatibilityType> {
    use CompatibilityType as C;
    if !has_file(names, COMPATIBLE_FILE) {
        return Ok(());
    }
    let text = match read_text(archive, names, COMPATIBLE_FILE) {
        TextRead::Text(text) => text,
        TextRead::Empty => return Err(C::EmptyCompatible),
        TextRead::TooBig => return Err(C::InvalidCompatible),
    };
    if matches!(serde_json::from_str::<Value>(&text), Ok(Value::Null)) {
        return Err(C::UnforeseenConsequences);
    }
    let compatible = parse_compatible(&text).map_err(|_| C::InvalidCompatible)?;
    for key in CompatibleKey::ALL {
        let template = compatible.get(key);
        if !template.is_empty() && !template.contains("{0}") {
            return Err(compatible_code(key));
        }
    }
    Ok(())
}

/// The full names of all entries in the order of the central directory; `None` when one cannot be read.
fn entry_names(archive: &ZipArchive<File>) -> Option<Vec<String>> {
    (0..archive.len())
        .map(|index| {
            let entry = archive.by_index_data(index).ok()?;
            Some(match entry.name() {
                Ok(name) => name.into_owned(),
                Err(_) => String::from_utf8_lossy(entry.name_raw()).into_owned(),
            })
        })
        .collect()
}

/// Checks a theme archive in the legacy order and returns the first failure, `Pass` when there is none. The check only
/// reads: the same archive gives the same code every time. `app` is the version of this app (a theme made for a newer one
/// is refused); `in_use` says whether an open error means another process holds the file (`sucrose_platform::file_in_use`).
#[must_use]
pub fn validate_archive(path: &Path, app: &LegacyVersion, in_use: &dyn Fn(&io::Error) -> bool) -> CompatibilityType {
    match validate(path, app, in_use) {
        Ok(()) => CompatibilityType::Pass,
        Err(code) => code,
    }
}

fn validate(path: &Path, app: &LegacyVersion, in_use: &dyn Fn(&io::Error) -> bool) -> Result<(), CompatibilityType> {
    use CompatibilityType as C;
    if !fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return Err(C::NotFound);
    }
    let mut file = File::open(path).map_err(|error| if in_use(&error) { C::Locked } else { C::Access })?;
    if net_extension(&path.to_string_lossy()) != ".zip" {
        return Err(C::Extension);
    }
    let mut magic = [0_u8; 4];
    if file.read_exact(&mut magic).is_err() || magic != [0x50, 0x4B, 0x03, 0x04] {
        return Err(C::ZipType);
    }
    // The legacy folder check fails on an archive that cannot be opened too.
    let mut archive = ZipArchive::new(file).map_err(|_| C::Folder)?;
    let names = entry_names(&archive).ok_or(C::Folder)?;
    if names.first().is_some_and(|first| first.ends_with('/')) {
        return Err(C::Folder);
    }
    if !has_file(&names, INFO_FILE) {
        return Err(C::InfoFile);
    }
    let text = match read_text(&mut archive, &names, INFO_FILE) {
        TextRead::Text(text) => text,
        TextRead::Empty => return Err(C::EmptyInfo),
        TextRead::TooBig => return Err(C::InvalidInfo),
    };
    let info = parse_info_text(&text)?;
    check_info(&info, app, &names)?;
    check_properties(&mut archive, &names)?;
    check_compatible(&mut archive, &names)?;
    Ok(())
}

/// The limits of an extraction. A theme is far below them (the largest store theme is 490 MiB); they only stop an archive that
/// is made to fill a disk or the memory (05-RESEARCH T9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractCaps {
    /// The most entries an archive has.
    pub entries: usize,
    /// The most bytes all entries have together, counted on the bytes written.
    pub total_bytes: u64,
    /// The most an entry may expand, as a multiple of its compressed size.
    pub ratio: u64,
    /// The ratio is only checked for an entry above this many bytes.
    pub ratio_from_bytes: u64,
}

impl ExtractCaps {
    /// 20,000 entries, 4 GiB in total and 1000 times for an entry above 1 MiB: the numbers the maintainer accepted
    /// (05-CONTEXT D-01, Round C scope, Planner confirmations item 3).
    pub const DEFAULT: Self = Self {
        entries: 20_000,
        total_bytes: 4 * 1024 * 1024 * 1024,
        ratio: 1000,
        ratio_from_bytes: 1024 * 1024,
    };
}

/// What an extraction wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractStats {
    /// Files written.
    pub files: u64,
    /// Folders made (not the ones an entry name only implies).
    pub folders: u64,
    /// Bytes written.
    pub bytes: u64,
}

/// Why an extraction refused an archive. The legacy extraction followed all of these; the Portal shows them as
/// `InvalidFile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// An entry name leaves the target (`..`, a drive, a leading separator), holds a character or a device name Windows
    /// cannot store, or names something another entry already is.
    Name,
    /// An entry is a link or a special file.
    Link,
    /// More entries than the cap.
    Entries,
    /// More bytes than the cap.
    TotalSize,
    /// An entry expands more than the ratio cap.
    Ratio,
}

/// Why an archive was not extracted.
#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    /// The archive breaks one of the rules; nothing of it is left.
    #[error("the archive is refused: {0:?}")]
    Refused(Refusal),
    /// The archive cannot be read (damaged, encrypted or an unknown compression).
    #[error("the archive cannot be read")]
    Archive,
    /// The target cannot be written.
    #[error("cannot write the theme: {0}")]
    Io(#[from] io::Error),
}

/// One entry that passed the rules, in archive order.
struct Planned {
    index: usize,
    path: PathBuf,
    folder: bool,
}

/// Whether `part` names a device Windows opens instead of a file (`CON`, `NUL`, `COM1` and so on, with any extension).
fn is_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()))
}

/// The folders of an entry name, or `None` when the name is not safe: empty, a leading separator (a backslash counts as
/// one), a part with a colon (a drive or a stream), a part that ends with a dot or a space (`..` and `...` too), a control or
/// Windows-invalid character (a NUL too), or a device name.
fn safe_parts(name: &str) -> Option<Vec<&str>> {
    if name.is_empty() || name.starts_with(['/', '\\']) {
        return None;
    }
    let mut parts = Vec::new();
    for part in name.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        let bad = part.ends_with(['.', ' '])
            || part.contains(':')
            || part
                .chars()
                .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
            || is_device_name(part);
        if bad {
            return None;
        }
        parts.push(part);
    }
    (!parts.is_empty()).then_some(parts)
}

/// Checks every entry before anything is written: names, links, counts, declared sizes and the ratio of the declared sizes.
fn plan_entries(archive: &ZipArchive<File>, caps: &ExtractCaps) -> Result<Vec<Planned>, ExtractError> {
    if archive.len() > caps.entries {
        return Err(ExtractError::Refused(Refusal::Entries));
    }
    let mut plan = Vec::with_capacity(archive.len());
    let mut files: HashSet<String> = HashSet::new();
    let mut folders: HashSet<String> = HashSet::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index_data(index).map_err(|_| ExtractError::Archive)?;
        if entry.encrypted() {
            return Err(ExtractError::Archive);
        }
        // A link, or anything but a plain file or folder in the Unix mode bits of the entry.
        if entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|mode| !matches!(mode & 0o170_000, 0 | 0o100_000 | 0o040_000))
        {
            return Err(ExtractError::Refused(Refusal::Link));
        }
        let name = entry.name().map_err(|_| ExtractError::Refused(Refusal::Name))?;
        let parts = safe_parts(&name).ok_or(ExtractError::Refused(Refusal::Name))?;
        let folder = entry.is_dir() || name.ends_with(['/', '\\']);
        total = total.saturating_add(entry.size());
        if total > caps.total_bytes {
            return Err(ExtractError::Refused(Refusal::TotalSize));
        }
        if entry.size() > caps.ratio_from_bytes && entry.size() / entry.compressed_size().max(1) > caps.ratio {
            return Err(ExtractError::Refused(Refusal::Ratio));
        }
        // Two entries must not be the same file, and a file must not be a folder of another entry (Windows compares
        // names without regard to case).
        let key = parts.join("/").to_lowercase();
        let mut ancestor = String::new();
        for part in &parts[..parts.len() - 1] {
            if !ancestor.is_empty() {
                ancestor.push('/');
            }
            ancestor.push_str(&part.to_lowercase());
            if files.contains(&ancestor) {
                return Err(ExtractError::Refused(Refusal::Name));
            }
            folders.insert(ancestor.clone());
        }
        if folder {
            if files.contains(&key) {
                return Err(ExtractError::Refused(Refusal::Name));
            }
            folders.insert(key);
        } else {
            if files.contains(&key) || folders.contains(&key) {
                return Err(ExtractError::Refused(Refusal::Name));
            }
            files.insert(key);
        }
        plan.push(Planned {
            index,
            path: parts.iter().collect(),
            folder,
        });
    }
    Ok(plan)
}

/// Writes the planned entries under `into`, counting the bytes actually written against the caps.
fn write_entries(
    archive: &mut ZipArchive<File>,
    plan: &[Planned],
    into: &Path,
    caps: &ExtractCaps,
) -> Result<ExtractStats, ExtractError> {
    let mut stats = ExtractStats {
        files: 0,
        folders: 0,
        bytes: 0,
    };
    let mut buffer = vec![0_u8; 64 * 1024];
    for planned in plan {
        let target = into.join(&planned.path);
        if planned.folder {
            fs::create_dir_all(&target)?;
            stats.folders += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        // A new file only: an entry never writes over what is there.
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    ExtractError::Refused(Refusal::Name)
                } else {
                    ExtractError::Io(error)
                }
            })?;
        let mut entry = archive.by_index(planned.index).map_err(|_| ExtractError::Archive)?;
        let compressed = entry.compressed_size().max(1);
        let mut written: u64 = 0;
        loop {
            let read = entry.read(&mut buffer).map_err(|_| ExtractError::Archive)?;
            if read == 0 {
                break;
            }
            written += read as u64;
            stats.bytes += read as u64;
            if stats.bytes > caps.total_bytes {
                return Err(ExtractError::Refused(Refusal::TotalSize));
            }
            if written > caps.ratio_from_bytes && written / compressed > caps.ratio {
                return Err(ExtractError::Refused(Refusal::Ratio));
            }
            output.write_all(&buffer[..read])?;
        }
        stats.files += 1;
    }
    Ok(stats)
}

/// Extracts the theme archive `archive` into the new folder `into` (it must not exist; its parent must). Every entry is checked
/// before anything is written; the bytes written are counted against `caps`. A refused or failed extraction removes `into`
/// again, so nothing of the archive is left. The caller has run [`validate_archive`] first.
///
/// # Errors
///
/// [`ExtractError::Refused`] for an archive that breaks a rule, [`ExtractError::Archive`] for one that cannot be read,
/// [`ExtractError::Io`] when the target cannot be written (also when `into` exists). An archive that cannot be opened is
/// [`ExtractError::Archive`].
pub fn extract_theme(archive: &Path, into: &Path, caps: &ExtractCaps) -> Result<ExtractStats, ExtractError> {
    let file = File::open(archive).map_err(|_| ExtractError::Archive)?;
    let mut zip = ZipArchive::new(file).map_err(|_| ExtractError::Archive)?;
    let plan = plan_entries(&zip, caps)?;
    fs::create_dir(into)?;
    let result = write_entries(&mut zip, &plan, into, caps);
    if result.is_err() {
        let _ = fs::remove_dir_all(into);
    }
    result
}

/// What an export wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressStats {
    /// Files in the archive.
    pub files: u64,
    /// Their size before compression.
    pub bytes: u64,
}

fn zip_error(error: zip::result::ZipError) -> io::Error {
    match error {
        zip::result::ZipError::Io(error) => error,
        other => io::Error::other(other.to_string()),
    }
}

/// Adds the files of `dir` (and its empty folders) to `writer` under the name prefix `prefix`: the files of a folder before
/// its subfolders, each sorted by name. A link is skipped, never followed.
fn add_folder(writer: &mut ZipWriter<File>, dir: &Path, prefix: &str, stats: &mut CompressStats) -> io::Result<()> {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a file name is not text"))?;
        if kind.is_dir() {
            folders.push(name);
        } else if kind.is_file() {
            files.push(name);
        }
    }
    files.sort();
    folders.sort();
    for name in files {
        let path = dir.join(&name);
        let mut file = File::open(&path)?;
        let length = file.metadata()?.len();
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(9))
            .large_file(length >= u64::from(u32::MAX));
        writer
            .start_file(format!("{prefix}{name}"), options)
            .map_err(zip_error)?;
        stats.bytes += io::copy(&mut file, writer)?;
        stats.files += 1;
    }
    for name in folders {
        let path = dir.join(&name);
        let entries = fs::read_dir(&path)?.count();
        let child_prefix = format!("{prefix}{name}/");
        if entries == 0 {
            writer
                .add_directory(child_prefix, SimpleFileOptions::default())
                .map_err(zip_error)?;
        } else {
            add_folder(writer, &path, &child_prefix, stats)?;
        }
    }
    Ok(())
}

/// Writes the theme folder `dir` as the archive `dest` the way the legacy export does (`ZipFile.CreateFromDirectory` without
/// the base folder): the files sit at the root of the archive, compressed as small as deflate goes. The archive is written to
/// `<dest>.part` and renamed, so `dest` is never half written. Links are skipped.
///
/// # Errors
///
/// Any file system error; the partial file is removed.
pub fn compress_theme(dir: &Path, dest: &Path) -> io::Result<CompressStats> {
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let written = (|| {
        let file = OpenOptions::new().write(true).create(true).truncate(true).open(&part)?;
        let mut writer = ZipWriter::new(file);
        let mut stats = CompressStats { files: 0, bytes: 0 };
        add_folder(&mut writer, dir, "", &mut stats)?;
        let file = writer.finish().map_err(zip_error)?;
        file.sync_all()?;
        Ok::<_, io::Error>(stats)
    })();
    match written.and_then(|stats| fs::rename(&part, dest).map(|()| stats)) {
        Ok(stats) => Ok(stats),
        Err(error) => {
            let _ = fs::remove_file(&part);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A scratch folder of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-archive-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }

        /// The names in the scratch folder, sorted.
        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.0)
                .expect("the scratch folder reads")
                .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The version of the app in these tests.
    fn app() -> LegacyVersion {
        LegacyVersion::new(26, 12, 1, 0)
    }

    fn never(_: &io::Error) -> bool {
        false
    }

    fn check(path: &Path) -> CompatibilityType {
        validate_archive(path, &app(), &never)
    }

    /// A valid `SucroseInfo.json` (a Gif theme with the files of `theme_files`), changed by `edits`: a value sets a
    /// member, `None` removes it.
    fn info(edits: &[(&str, Option<Value>)]) -> Vec<u8> {
        let Value::Object(mut object) = json!({
            "AppVersion": "1.0.0.0",
            "Version": "1.0.0.0",
            "Title": "Test theme",
            "Thumbnail": "thumb.png",
            "Preview": "prev.gif",
            "Description": "A theme made for a test",
            "Author": "Someone",
            "License": null,
            "Contact": "someone@example.com",
            "Type": 0,
            "Source": "a.gif",
            "Tags": ["one"],
            "Arguments": null,
            "Localization": null
        }) else {
            unreachable!("a JSON object");
        };
        for (key, value) in edits {
            match value {
                Some(value) => {
                    object.insert((*key).to_owned(), value.clone());
                }
                None => {
                    object.shift_remove(*key);
                }
            }
        }
        serde_json::to_vec(&Value::Object(object)).expect("the info serializes")
    }

    /// The entries of a valid theme with this info, and the `extra` ones.
    fn theme_files(info: Vec<u8>, extra: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        let mut files = vec![
            ("SucroseInfo.json".to_owned(), info),
            ("thumb.png".to_owned(), b"thumb".to_vec()),
            ("prev.gif".to_owned(), b"prev".to_vec()),
            ("a.gif".to_owned(), b"gif".to_vec()),
        ];
        files.extend(
            extra
                .iter()
                .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec())),
        );
        files
    }

    fn write_zip(path: &Path, files: &[(String, Vec<u8>)], options: SimpleFileOptions) {
        let mut zip = ZipWriter::new(File::create(path).expect("the archive is created"));
        for (name, data) in files {
            if name.ends_with('/') {
                zip.add_directory(name.as_str(), options).expect("a folder entry");
            } else {
                zip.start_file(name.as_str(), options).expect("a file entry");
                zip.write_all(data).expect("the entry is written");
            }
        }
        zip.finish().expect("the archive is finished");
    }

    fn deflated() -> SimpleFileOptions {
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
    }

    /// Writes a deflated archive of `files` into the scratch folder and returns its path.
    fn archive_of(scratch: &Scratch, name: &str, files: &[(String, Vec<u8>)]) -> PathBuf {
        let path = scratch.path(name);
        write_zip(&path, files, deflated());
        path
    }

    fn entry(name: &str, data: &[u8]) -> (String, Vec<u8>) {
        (name.to_owned(), data.to_vec())
    }

    #[test]
    fn archive_a_compressed_theme_passes_and_extracts_into_the_staging_folder() {
        let scratch = Scratch::new("round-trip");
        let theme = scratch.path("Theme");
        fs::create_dir_all(theme.join("Sub")).expect("the theme folder");
        for (name, data) in theme_files(info(&[]), &[]) {
            fs::write(theme.join(&name), data).expect("a theme file");
        }
        fs::write(theme.join("Sub").join("deep.txt"), "deep").expect("a nested file");
        fs::create_dir_all(theme.join("Empty")).expect("an empty folder");

        let archive = scratch.path("Theme.zip");
        let packed = compress_theme(&theme, &archive).expect("the theme is compressed");
        assert_eq!(packed.files, 5);
        assert!(!scratch.path("Theme.zip.part").exists(), "the partial file is renamed");
        assert_eq!(check(&archive), CompatibilityType::Pass);

        let staging = scratch.path("AbCdEfGhIjKlMnOpQrStUvWxY.tmp");
        let stats = extract_theme(&archive, &staging, &ExtractCaps::DEFAULT).expect("the archive extracts");
        assert_eq!((stats.files, stats.folders), (5, 1));
        for (name, data) in theme_files(info(&[]), &[]) {
            assert_eq!(
                fs::read(staging.join(&name)).expect("an extracted file"),
                data,
                "{name}"
            );
        }
        assert_eq!(
            fs::read_to_string(staging.join("Sub").join("deep.txt")).expect("nested"),
            "deep"
        );
        assert!(
            staging.join("Empty").is_dir(),
            "an empty folder survives the round trip"
        );
        assert_eq!(
            scratch.names(),
            ["AbCdEfGhIjKlMnOpQrStUvWxY.tmp", "Theme", "Theme.zip"],
            "nothing else is written beside the target"
        );
    }

    #[test]
    fn archive_the_first_checks_follow_the_legacy_order() {
        let scratch = Scratch::new("first-checks");
        let valid = theme_files(info(&[]), &[]);

        assert_eq!(check(&scratch.path("missing.zip")), CompatibilityType::NotFound);
        assert_eq!(check(&scratch.0), CompatibilityType::NotFound, "a folder is not a file");

        let upper = archive_of(&scratch, "theme.ZIP", &valid);
        assert_eq!(
            check(&upper),
            CompatibilityType::Extension,
            "the extension is case-sensitive"
        );

        let text = scratch.path("not-a-theme.zip");
        fs::write(&text, "this is not an archive").expect("a text file");
        assert_eq!(check(&text), CompatibilityType::ZipType);
        let short = scratch.path("short.zip");
        fs::write(&short, [0x50, 0x4B]).expect("a short file");
        assert_eq!(check(&short), CompatibilityType::ZipType);

        let good = archive_of(&scratch, "good.zip", &valid);
        let bytes = fs::read(&good).expect("the archive reads");
        let cut = scratch.path("cut.zip");
        fs::write(&cut, &bytes[..bytes.len() / 2]).expect("a cut archive");
        assert_eq!(
            check(&cut),
            CompatibilityType::Folder,
            "a damaged directory fails the folder step"
        );

        let mut folder_first = vec![entry("Folder/", b"")];
        folder_first.extend(valid.clone());
        assert_eq!(
            check(&archive_of(&scratch, "folder.zip", &folder_first)),
            CompatibilityType::Folder
        );

        let without_info: Vec<_> = valid
            .iter()
            .filter(|(name, _)| name != "SucroseInfo.json")
            .cloned()
            .collect();
        assert_eq!(
            check(&archive_of(&scratch, "no-info.zip", &without_info)),
            CompatibilityType::InfoFile
        );
        let nested = vec![entry("Inner/SucroseInfo.json", &info(&[]))];
        assert_eq!(
            check(&archive_of(&scratch, "nested-info.zip", &nested)),
            CompatibilityType::EmptyInfo,
            "the info is found by its short name and read by its full name, as the legacy check does"
        );

        let with_info = |text: &[u8]| {
            let mut files = valid.clone();
            files[0] = entry("SucroseInfo.json", text);
            files
        };
        assert_eq!(
            check(&archive_of(&scratch, "empty-info.zip", &with_info(b""))),
            CompatibilityType::EmptyInfo
        );
        assert_eq!(
            check(&archive_of(&scratch, "bom-only.zip", &with_info(b"\xEF\xBB\xBF"))),
            CompatibilityType::EmptyInfo
        );
        assert_eq!(
            check(&archive_of(&scratch, "broken-info.zip", &with_info(b"{ not json"))),
            CompatibilityType::InvalidInfo
        );
        assert_eq!(
            check(&archive_of(
                &scratch,
                "no-title.zip",
                &with_info(&info(&[("Title", None)]))
            )),
            CompatibilityType::InvalidInfo,
            "a missing required member is an invalid info, not an empty title"
        );
        let mut with_bom = b"\xEF\xBB\xBF".to_vec();
        with_bom.extend(info(&[]));
        assert_eq!(
            check(&archive_of(&scratch, "bom-info.zip", &with_info(&with_bom))),
            CompatibilityType::Pass,
            "a byte order mark is not part of the text"
        );
    }

    /// An archive with one entry, written with `options`.
    fn single(scratch: &Scratch, name: &str, data: &[u8], options: SimpleFileOptions) -> PathBuf {
        let path = scratch.path("single.zip");
        write_zip(&path, &[entry(name, data)], options);
        path
    }

    /// Some text-like bytes that deflate to a few to one.
    fn ordinary_text(length: usize) -> Vec<u8> {
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                b'a' + u8::try_from(state % 26).expect("below 26")
            })
            .collect()
    }

    #[test]
    fn archive_extraction_refuses_slip_links_and_bombs() {
        let scratch = Scratch::new("refusals");
        let target = scratch.path("Key.tmp");
        let caps = ExtractCaps::DEFAULT;

        for name in [
            "../x",
            "C:/x",
            "/x",
            "a\\..\\..\\x",
            "a/../../x",
            "\\x",
            "x/..",
            "a/.../x",
        ] {
            let archive = single(&scratch, name, b"x", deflated());
            let outcome = extract_theme(&archive, &target, &caps);
            assert!(
                matches!(outcome, Err(ExtractError::Refused(Refusal::Name))),
                "{name}: {outcome:?}"
            );
            assert!(!target.exists(), "{name}: the target is not made");
            assert_eq!(
                scratch.names(),
                ["single.zip"],
                "{name}: nothing is written outside the target"
            );
        }

        let link = scratch.path("link.zip");
        let mut writer = ZipWriter::new(File::create(&link).expect("the archive is created"));
        writer.add_symlink("link", "target", deflated()).expect("a link entry");
        writer.finish().expect("the archive is finished");
        let outcome = extract_theme(&link, &target, &caps);
        assert!(
            matches!(outcome, Err(ExtractError::Refused(Refusal::Link))),
            "{outcome:?}"
        );
        assert!(!target.exists());

        let lowered = ExtractCaps {
            entries: 10,
            total_bytes: 2 * 1024 * 1024,
            ratio: 100,
            ratio_from_bytes: 64 * 1024,
        };
        let many: Vec<_> = (0..11).map(|n| entry(&format!("f{n}.txt"), b"x")).collect();
        let archive = archive_of(&scratch, "many.zip", &many);
        let outcome = extract_theme(&archive, &target, &lowered);
        assert!(
            matches!(outcome, Err(ExtractError::Refused(Refusal::Entries))),
            "{outcome:?}"
        );

        let big = single(
            &scratch,
            "big.txt",
            &ordinary_text(3 * 1024 * 1024),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        );
        let outcome = extract_theme(&big, &target, &lowered);
        assert!(
            matches!(outcome, Err(ExtractError::Refused(Refusal::TotalSize))),
            "{outcome:?}"
        );
        assert!(!target.exists(), "a refused archive leaves no folder");

        let zeros = single(
            &scratch,
            "zeros.bin",
            &vec![0_u8; 1024 * 1024],
            deflated().compression_level(Some(9)),
        );
        let outcome = extract_theme(&zeros, &target, &lowered);
        assert!(
            matches!(outcome, Err(ExtractError::Refused(Refusal::Ratio))),
            "{outcome:?}"
        );
        assert!(!target.exists(), "a refused archive leaves no folder");

        let text = single(&scratch, "text.txt", &ordinary_text(1024 * 1024), deflated());
        let stats = extract_theme(&text, &target, &lowered).expect("ordinary text of 1 MiB passes the lowered caps");
        assert_eq!((stats.files, stats.bytes), (1, 1024 * 1024));
    }

    #[test]
    fn archive_extraction_refuses_colliding_and_device_names() {
        let scratch = Scratch::new("collisions");
        let target = scratch.path("Key.tmp");
        let caps = ExtractCaps::DEFAULT;
        let cases: [&[&str]; 5] = [&["a", "A"], &["a", "a/b"], &["a/b", "a"], &["nul.txt"], &["dir/COM1"]];
        for names in cases {
            let files: Vec<_> = names.iter().map(|name| entry(name, b"x")).collect();
            let archive = archive_of(&scratch, "c.zip", &files);
            let outcome = extract_theme(&archive, &target, &caps);
            assert!(
                matches!(outcome, Err(ExtractError::Refused(Refusal::Name))),
                "{names:?}: {outcome:?}"
            );
            assert!(!target.exists(), "{names:?}");
        }
        let archive = archive_of(&scratch, "ok.zip", &[entry("a/b.txt", b"x"), entry("a/c.txt", b"y")]);
        fs::create_dir(&target).expect("an existing target");
        let outcome = extract_theme(&archive, &target, &caps);
        assert!(
            matches!(outcome, Err(ExtractError::Io(_))),
            "an existing target is never written into: {outcome:?}"
        );
        assert!(target.is_dir(), "the existing folder stays");
        assert_eq!(fs::read_dir(&target).expect("reads").count(), 0);
    }

    #[test]
    fn archive_default_caps_are_the_accepted_numbers() {
        let caps = ExtractCaps::DEFAULT;
        assert_eq!(caps.entries, 20_000);
        assert_eq!(caps.total_bytes, 4 * 1024 * 1024 * 1024);
        assert_eq!(caps.ratio, 1000);
        assert_eq!(caps.ratio_from_bytes, 1024 * 1024);
    }

    #[test]
    fn archive_compatibility_type_has_the_53_legacy_values_in_order() {
        // docs/legacy/formats.md §3 and CompatibilityType.cs, in the declaration order.
        let legacy = "Pass Tags Type Title Access Author Folder Locked Source Contact Encrypt Preview ZipType InfoFile LoopMode \
                      NotFound Arguments EmptyInfo Extension ThemeType Thumbnail AppVersion InvalidUrl SystemBios SystemDate \
                      Description InvalidFile InvalidInfo InvalidTags ShuffleMode StretchMode SystemAudio SystemTheme \
                      TriggerTime VolumeLevel Localization PropertyList SystemMemory SystemBattery SystemGraphic SystemNetwork \
                      SystemStorage InvalidContact EmptyCompatible EmptyProperties SystemProcessor InvalidExtension \
                      PropertyListener InvalidCompatible InvalidProperties SystemMotherboard PropertyLocalization \
                      UnforeseenConsequences";
        let names: Vec<&str> = CompatibilityType::ALL.iter().map(|code| code.legacy_name()).collect();
        assert_eq!(names, legacy.split_whitespace().collect::<Vec<_>>());
        assert_eq!(CompatibilityType::ALL.len(), 53);
        for (ordinal, code) in CompatibilityType::ALL.iter().enumerate() {
            assert_eq!(*code as usize, ordinal, "{}", code.legacy_name());
        }
    }

    /// The info of a theme whose type, source and source file are these (the file is added when it is not an address).
    fn typed(kind: Value, source: &str, extra: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        theme_files(info(&[("Type", Some(kind)), ("Source", Some(json!(source)))]), extra)
    }

    /// A code, what the archive is, and its entries.
    type Case = (CompatibilityType, &'static str, Vec<(String, Vec<u8>)>);

    #[test]
    fn archive_every_reachable_code_has_an_archive() {
        use CompatibilityType as C;
        let scratch = Scratch::new("every-code");
        let many = |count: usize, tag: &str| json!((0..count).map(|n| format!("{tag}{n}")).collect::<Vec<_>>());
        let edit = |edits: &[(&str, Option<Value>)]| theme_files(info(edits), &[]);
        let with = |extra: &[(&str, &str)]| theme_files(info(&[]), extra);
        let localized =
            |title: &str, description: &str| Some(json!({ "EN": { "Title": title, "Description": description } }));
        let compatible = |key: &str| format!(r#"{{"{key}": "no placeholder here"}}"#);
        let listener = r#""PropertyListener": "f('{0}', {1});""#;
        let list = r#""PropertyList": {"x": {"type": "label", "text": "hi"}}"#;
        let properties = |body: &str| format!("{{{body}}}");

        let mut cases: Vec<Case> = vec![
            (C::Pass, "a valid theme", with(&[])),
            (
                C::Pass,
                "a valid theme with properties",
                with(&[("SucroseProperties.json", &properties(&format!("{listener}, {list}")))]),
            ),
            (
                C::Pass,
                "a valid theme with a compatible file",
                with(&[("SucroseCompatible.json", r#"{"SystemAudio": "f({0});"}"#)]),
            ),
            (
                C::Pass,
                "a mail contact",
                edit(&[("Contact", Some(json!("a.b+c@example.org")))]),
            ),
            (
                C::Pass,
                "a url contact",
                edit(&[("Contact", Some(json!("https://example.com/me")))]),
            ),
            (C::Pass, "no tags at all", edit(&[("Tags", Some(json!([])))])),
            (C::Pass, "null tags", edit(&[("Tags", Some(Value::Null))])),
            (
                C::Pass,
                "a type given by its name in another letter case",
                edit(&[("Type", Some(json!("gif")))]),
            ),
            (
                C::Pass,
                "a number as the extension of a web source",
                typed(json!(2), "page.5", &[("page.5", "x")]),
            ),
            (
                C::Pass,
                "a web source",
                typed(json!(2), "index.HTML", &[("index.HTML", "<html>")]),
            ),
            (
                C::Pass,
                "a video address",
                typed(json!(3), "https://example.com/v.mp4", &[]),
            ),
            (C::Pass, "a video file", typed(json!(3), "v.MPEG4", &[("v.MPEG4", "x")])),
            (
                C::Pass,
                "a youtube video",
                typed(json!(4), "https://www.youtube.com/watch?v=abc", &[]),
            ),
            (
                C::Pass,
                "a youtube playlist",
                typed(json!(4), "https://music.youtube.com/playlist?list=PL1", &[]),
            ),
            (
                C::Pass,
                "an application",
                typed(json!(5), "setup.Msi", &[("setup.Msi", "x")]),
            ),
            (
                C::Pass,
                "an address as a url theme",
                typed(json!(1), "https://example.com/page", &[]),
            ),
            (C::Title, "an empty title", edit(&[("Title", Some(json!("")))])),
            (
                C::Title,
                "a title of 51 characters",
                edit(&[("Title", Some(json!("t".repeat(51))))]),
            ),
            (
                C::Description,
                "an empty description",
                edit(&[("Description", Some(json!("")))]),
            ),
            (
                C::Description,
                "a description of 501 characters",
                edit(&[("Description", Some(json!("d".repeat(501))))]),
            ),
            (C::Author, "an empty author", edit(&[("Author", Some(json!("")))])),
            (
                C::Author,
                "an author of 51 characters",
                edit(&[("Author", Some(json!("a".repeat(51))))]),
            ),
            (C::Contact, "an empty contact", edit(&[("Contact", Some(json!("")))])),
            (
                C::Contact,
                "a contact of 251 characters",
                edit(&[("Contact", Some(json!("c".repeat(251))))]),
            ),
            (
                C::InvalidContact,
                "a contact that is neither",
                edit(&[("Contact", Some(json!("call me")))]),
            ),
            (C::Tags, "six tags", edit(&[("Tags", Some(many(6, "t")))])),
            (C::InvalidTags, "an empty tag", edit(&[("Tags", Some(json!([""])))])),
            (
                C::InvalidTags,
                "a tag of 21 characters",
                edit(&[("Tags", Some(json!(["t".repeat(21)])))]),
            ),
            (C::InvalidTags, "a blank tag", edit(&[("Tags", Some(json!(["   "])))])),
            (
                C::Arguments,
                "arguments of 251 characters",
                edit(&[("Arguments", Some(json!("a".repeat(251))))]),
            ),
            (
                C::Localization,
                "an empty localization",
                edit(&[("Localization", Some(json!({})))]),
            ),
            (
                C::Title,
                "an empty title in a language",
                edit(&[("Localization", localized("", "d"))]),
            ),
            (
                C::Description,
                "an empty description in a language",
                edit(&[("Localization", localized("t", ""))]),
            ),
            (
                C::InvalidInfo,
                "a language without a description",
                edit(&[("Localization", Some(json!({"EN": {"Title": "t"}})))]),
            ),
            (
                C::Thumbnail,
                "a thumbnail that is not in the archive",
                edit(&[("Thumbnail", Some(json!("nope.png")))]),
            ),
            (
                C::Preview,
                "a preview that is not in the archive",
                edit(&[("Preview", Some(json!("nope.gif")))]),
            ),
            (
                C::AppVersion,
                "a theme of a newer app",
                edit(&[("AppVersion", Some(json!("99.0.0.0")))]),
            ),
            (C::Type, "a type of 6", edit(&[("Type", Some(json!(6)))])),
            (
                C::Source,
                "a gif source that is not in the archive",
                edit(&[("Source", Some(json!("nope.gif")))]),
            ),
            (
                C::InvalidExtension,
                "a gif source that is not a gif",
                edit(&[("Source", Some(json!("thumb.png")))]),
            ),
            (
                C::InvalidUrl,
                "a url theme without an address",
                typed(json!(1), "page.html", &[]),
            ),
            (
                C::Source,
                "a web source that is not in the archive",
                typed(json!(2), "index.html", &[]),
            ),
            (
                C::InvalidExtension,
                "a web source that is not a page",
                typed(json!(2), "a.gif", &[]),
            ),
            (
                C::Source,
                "a video file that is not in the archive",
                typed(json!(3), "v.mp4", &[]),
            ),
            (
                C::InvalidExtension,
                "a video that is not a video",
                typed(json!(3), "a.gif", &[]),
            ),
            (
                C::InvalidExtension,
                "a video address with a query",
                typed(json!(3), "https://example.com/v.mp4?x=1", &[]),
            ),
            (
                C::InvalidUrl,
                "a youtube theme with another address",
                typed(json!(4), "https://example.com/watch?v=abc", &[]),
            ),
            (
                C::Source,
                "an application that is not in the archive",
                typed(json!(5), "setup.exe", &[]),
            ),
            (
                C::InvalidExtension,
                "an application that is not one",
                typed(json!(5), "a.gif", &[]),
            ),
            (
                C::EmptyProperties,
                "an empty properties file",
                with(&[("SucroseProperties.json", "")]),
            ),
            (
                C::InvalidProperties,
                "a properties file that is not json",
                with(&[("SucroseProperties.json", "{ nope")]),
            ),
            (
                C::InvalidProperties,
                "properties without a list",
                with(&[("SucroseProperties.json", &properties(listener))]),
            ),
            (
                C::InvalidProperties,
                "a control of an unknown type",
                with(&[(
                    "SucroseProperties.json",
                    &properties(&format!(
                        r#"{listener}, "PropertyList": {{"x": {{"type": "nope", "text": "t"}}}}"#
                    )),
                )]),
            ),
            (
                C::PropertyListener,
                "a listener without the value",
                with(&[(
                    "SucroseProperties.json",
                    &properties(&format!(r#""PropertyListener": "f('{{0}}');", {list}"#)),
                )]),
            ),
            (
                C::PropertyList,
                "an empty property list",
                with(&[(
                    "SucroseProperties.json",
                    &properties(&format!(r#"{listener}, "PropertyList": {{}}"#)),
                )]),
            ),
            (
                C::PropertyLocalization,
                "an empty localization table",
                with(&[(
                    "SucroseProperties.json",
                    &properties(&format!(r#"{listener}, {list}, "PropertyLocalization": {{}}"#)),
                )]),
            ),
            (
                C::EmptyCompatible,
                "an empty compatible file",
                with(&[("SucroseCompatible.json", "")]),
            ),
            (
                C::InvalidCompatible,
                "a compatible file that is not json",
                with(&[("SucroseCompatible.json", "{ nope")]),
            ),
            (
                C::InvalidCompatible,
                "a template that is not text",
                with(&[("SucroseCompatible.json", r#"{"LoopMode": 5}"#)]),
            ),
            (
                C::UnforeseenConsequences,
                "a null tag",
                edit(&[("Tags", Some(json!([null])))]),
            ),
            (
                C::UnforeseenConsequences,
                "a null info",
                with(&[])
                    .into_iter()
                    .map(|(name, data)| {
                        if name == "SucroseInfo.json" {
                            (name, b"null".to_vec())
                        } else {
                            (name, data)
                        }
                    })
                    .collect(),
            ),
        ];
        // One archive per live-data template: the code has the name of the key.
        for key in CompatibleKey::ALL {
            let text = compatible(key.name());
            let code = CompatibilityType::ALL
                .into_iter()
                .find(|code| code.legacy_name() == key.name())
                .expect("every template key is a code");
            cases.push((
                code,
                "a template without a placeholder",
                with(&[("SucroseCompatible.json", &text)]),
            ));
        }
        // The order: the first failing step wins over a later one.
        let two = |a: (&str, Option<Value>), b: (&str, Option<Value>)| edit(&[a, b]);
        let pairs: Vec<Case> = vec![
            (
                C::Title,
                "title before tags",
                two(("Title", Some(json!(""))), ("Tags", Some(many(6, "t")))),
            ),
            (
                C::Description,
                "description before author",
                two(("Description", Some(json!(""))), ("Author", Some(json!("")))),
            ),
            (
                C::Contact,
                "contact before its form",
                two(("Contact", Some(json!(""))), ("Tags", Some(many(6, "t")))),
            ),
            (
                C::InvalidContact,
                "contact form before tags",
                two(("Contact", Some(json!("call me"))), ("Tags", Some(many(6, "t")))),
            ),
            (
                C::Tags,
                "tag count before tag form",
                two(
                    ("Tags", Some(many(6, "t"))),
                    ("Arguments", Some(json!("a".repeat(251)))),
                ),
            ),
            (
                C::InvalidTags,
                "tag form before arguments",
                two(("Tags", Some(json!([""]))), ("Arguments", Some(json!("a".repeat(251))))),
            ),
            (
                C::Arguments,
                "arguments before localization",
                two(
                    ("Arguments", Some(json!("a".repeat(251)))),
                    ("Localization", Some(json!({}))),
                ),
            ),
            (
                C::Localization,
                "localization before thumbnail",
                two(
                    ("Localization", Some(json!({}))),
                    ("Thumbnail", Some(json!("nope.png"))),
                ),
            ),
            (
                C::Thumbnail,
                "thumbnail before preview",
                two(
                    ("Thumbnail", Some(json!("nope.png"))),
                    ("Preview", Some(json!("nope.gif"))),
                ),
            ),
            (
                C::Preview,
                "preview before the app version",
                two(
                    ("Preview", Some(json!("nope.gif"))),
                    ("AppVersion", Some(json!("99.0.0.0"))),
                ),
            ),
            (
                C::AppVersion,
                "app version before type",
                two(("AppVersion", Some(json!("99.0.0.0"))), ("Type", Some(json!(6)))),
            ),
            (
                C::Type,
                "type before source",
                two(("Type", Some(json!(6))), ("Source", Some(json!("nope.gif")))),
            ),
            (C::Source, "source before properties", {
                let mut files = edit(&[("Source", Some(json!("nope.gif")))]);
                files.push(entry("SucroseProperties.json", b""));
                files
            }),
            (
                C::EmptyProperties,
                "properties before compatible",
                with(&[("SucroseProperties.json", ""), ("SucroseCompatible.json", "")]),
            ),
            (
                C::PropertyListener,
                "listener before the list",
                with(&[(
                    "SucroseProperties.json",
                    &properties(r#""PropertyListener": "f('{0}');", "PropertyList": {}"#),
                )]),
            ),
            (
                C::LoopMode,
                "the first template before the last",
                with(&[(
                    "SucroseCompatible.json",
                    r#"{"SystemMotherboard": "x", "LoopMode": "y"}"#,
                )]),
            ),
        ];
        cases.extend(pairs);

        let mut covered: HashSet<C> = HashSet::new();
        for (expected, label, files) in &cases {
            let path = archive_of(&scratch, "case.zip", files);
            assert_eq!(check(&path), *expected, "{label}");
            covered.insert(*expected);
        }

        // The codes that do not depend on the content of the archive.
        let valid = theme_files(info(&[]), &[]);
        let good = archive_of(&scratch, "good.zip", &valid);
        assert_eq!(check(&scratch.path("missing.zip")), C::NotFound);
        let upper = archive_of(&scratch, "theme.ZIP", &valid);
        assert_eq!(check(&upper), C::Extension);
        let text = scratch.path("text.zip");
        fs::write(&text, "text").expect("a text file");
        assert_eq!(check(&text), C::ZipType);
        let mut folder_first = vec![entry("Folder/", b"")];
        folder_first.extend(valid.clone());
        assert_eq!(check(&archive_of(&scratch, "folder.zip", &folder_first)), C::Folder);
        let without_info: Vec<_> = valid
            .iter()
            .filter(|(name, _)| name != "SucroseInfo.json")
            .cloned()
            .collect();
        assert_eq!(check(&archive_of(&scratch, "no-info.zip", &without_info)), C::InfoFile);
        let mut empty_info = valid.clone();
        empty_info[0] = entry("SucroseInfo.json", b"");
        assert_eq!(
            check(&archive_of(&scratch, "empty-info.zip", &empty_info)),
            C::EmptyInfo
        );
        let mut broken_info = valid.clone();
        broken_info[0] = entry("SucroseInfo.json", b"{ nope");
        assert_eq!(
            check(&archive_of(&scratch, "broken-info.zip", &broken_info)),
            C::InvalidInfo
        );
        covered.extend([
            C::NotFound,
            C::Extension,
            C::ZipType,
            C::Folder,
            C::InfoFile,
            C::EmptyInfo,
            C::InvalidInfo,
        ]);

        // Access and Locked need a file another process holds; Windows has such locks (a share mode of none).
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _held = OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&good)
                .expect("the archive is held open");
            let in_use = |error: &io::Error| matches!(error.raw_os_error(), Some(32 | 33));
            assert_eq!(validate_archive(&good, &app(), &in_use), C::Locked);
            assert_eq!(validate_archive(&good, &app(), &never), C::Access);
            covered.extend([C::Access, C::Locked]);
        }
        #[cfg(not(windows))]
        assert_eq!(check(&good), C::Pass);

        // Never returned by the check: TriggerTime and Encrypt (unused or commented out in the legacy code) and InvalidFile
        // (only the extraction refusals use it).
        let mut missing: Vec<&str> = C::ALL
            .iter()
            .filter(|code| !covered.contains(code))
            .map(|code| code.legacy_name())
            .collect();
        missing.sort_unstable();
        #[cfg(windows)]
        assert_eq!(missing, ["Encrypt", "InvalidFile", "TriggerTime"]);
        #[cfg(not(windows))]
        assert_eq!(missing, ["Access", "Encrypt", "InvalidFile", "Locked", "TriggerTime"]);
    }

    #[test]
    fn archive_type_seven_is_type_not_invalid_info() {
        let scratch = Scratch::new("type-seven");
        for kind in [json!(7), json!("7"), json!(6), json!(2_147_483_647)] {
            let files = theme_files(info(&[("Type", Some(kind.clone()))]), &[]);
            assert_eq!(
                check(&archive_of(&scratch, "seven.zip", &files)),
                CompatibilityType::Type,
                "{kind}"
            );
        }
        // A type that is not a number or a name of the enumeration, or does not fit an int, is an invalid info.
        for kind in [
            json!("Nope"),
            json!(1.5),
            json!(true),
            json!(3_000_000_000_u64),
            Value::Null,
        ] {
            let files = theme_files(info(&[("Type", Some(kind.clone()))]), &[]);
            assert_eq!(
                check(&archive_of(&scratch, "bad.zip", &files)),
                CompatibilityType::InvalidInfo,
                "{kind}"
            );
        }
    }

    #[test]
    fn archive_mail_url_and_youtube_follow_the_legacy_expressions() {
        for good in [
            "a@b.co",
            "first.last+tag@sub.example.org",
            "a_b%c-d@x-y.io",
            "UPPER@EXAMPLE.COM",
            "a@b.co\n",
        ] {
            assert!(is_mail(good), "{good:?}");
        }
        for bad in [
            "",
            "a@b",
            "@b.co",
            "a@.co",
            "a@b.c",
            "a@b.c0",
            "a b@c.de",
            "a@b@c.de",
            "mailto:a@b.co",
            "a@b.co\n\n",
            "a@b_c.co",
            "\u{e9}@b.co",
        ] {
            assert!(!is_mail(bad), "{bad:?}");
        }
        for good in [
            "https://example.com",
            "http://a.b/c?d=e#f",
            "HTTPS://Example.COM/x.",
            "https://www.youtube.com/watch?v=abc",
        ] {
            assert!(is_url(good), "{good:?}");
        }
        for bad in ["ftp://a.b", "https://localhost", "example.com", "https://a.b/c d", ""] {
            assert!(!is_url(bad), "{bad:?}");
        }
        for good in [
            "https://www.youtube.com/watch?v=abc",
            "https://youtube.com/watch?v=abc",
            "http://music.youtube.com/watch?v=x",
            "https://www.youtube.com/playlist?list=PL1",
            "https://music.youtube.com/playlist?list=PL1",
        ] {
            assert!(is_youtube_all(good), "{good:?}");
        }
        for bad in [
            "https://example.com/watch?v=abc",
            "https://www.youtube.com/channel/x",
            "HTTPS://www.youtube.com/watch?v=abc",
            "https://m.youtube.com/watch?v=x",
            "https://www.music.youtube.com/watch?v=x",
            "youtube.com/watch?v=x",
            "https://youtu.be/abc",
            "",
        ] {
            assert!(!is_youtube_all(bad), "{bad:?}");
        }
    }
}

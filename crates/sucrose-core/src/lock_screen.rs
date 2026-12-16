//! The lock screen contract (DESK-10, D-15, D-055, D-068, D-069): the names, the files and the small models that the
//! credential-provider DLL (`sucrose-lockscreen`), the elevated helper and the service share.
//!
//! Everything here is pure: no OS call, no file access. The DLL runs inside `LogonUI.exe` with SYSTEM rights, so it reads
//! only the folder it was installed in, and every model here is read leniently (unknown fields are ignored, a newer
//! config version is refused) so that an older DLL never misreads a newer helper's file.

use serde::{Deserialize, Serialize};

/// The CLSID of the Sucrose credential provider in braced text form: the one spelling used for every registry key name
/// (one-way: every registration, uninstaller and updater finds the provider by it, 05-CONTEXT D-01 Round F confirmation 1).
pub const PROVIDER_CLSID: &str = "{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}";

/// The display name of the provider.
pub const PROVIDER_NAME: &str = "Sucrose Lock Screen";

/// The file name of the provider DLL.
pub const DLL_FILE: &str = "sucrose_lockscreen.dll";

/// The folders under `%ProgramFiles%` that hold the DLL, the protected medium copy, the config, the status and the logs.
pub const INSTALL_FOLDERS: [&str; 2] = ["Sucrose", "LockScreen"];

/// The config file name (written by the elevated helper, read by the DLL).
pub const CONFIG_FILE: &str = "Config.json";

/// The status file name (written by the DLL, read by the service).
pub const STATUS_FILE: &str = "Status.json";

/// The crash guard file name (the strikes of the last lock sessions).
pub const GUARD_FILE: &str = "Guard.json";

/// The folder of the protected medium copy.
pub const MEDIA_FOLDER: &str = "Media";

/// The file stem of the protected medium copy inside [`MEDIA_FOLDER`] (the extension is the medium's own).
pub const MEDIUM_STEM: &str = "Medium";

/// The folder of the decoded first frames.
pub const CACHE_FOLDER: &str = "Cache";

/// The folder of the log.
pub const LOGS_FOLDER: &str = "Logs";

/// The log file name inside [`LOGS_FOLDER`].
pub const LOG_FILE: &str = "LockScreen.log";

/// The value of a GUID text as a 128-bit number, in the order `GUID::from_u128` takes it (the hexadecimal digits of the
/// text read as one number; braces and dashes are skipped). A `const fn`, so the DLL builds its GUID from
/// [`PROVIDER_CLSID`] at compile time.
#[must_use]
pub const fn guid_u128(text: &str) -> u128 {
    let bytes = text.as_bytes();
    let mut value: u128 = 0;
    let mut index = 0;
    while index < bytes.len() {
        let digit = match bytes[index] {
            b'0'..=b'9' => bytes[index] - b'0',
            b'a'..=b'f' => bytes[index] - b'a' + 10,
            b'A'..=b'F' => bytes[index] - b'A' + 10,
            _ => {
                index += 1;
                continue;
            }
        };
        value = (value << 4) | digit as u128;
        index += 1;
    }
    value
}

/// How the medium scales to the screen (the legacy `SELFT` values, in the order of the dialog).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Crop and fill (the default).
    #[default]
    Cover,
    /// Stretch to the screen.
    Fill,
    /// Letterbox to the screen.
    Fit,
    /// 1:1, centered.
    Center,
}

impl Fit {
    /// The four modes in the order of the dialog.
    pub const ALL: [Fit; 4] = [Fit::Cover, Fit::Fill, Fit::Fit, Fit::Center];

    /// The legacy config name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Fit::Cover => "cover",
            Fit::Fill => "fill",
            Fit::Fit => "fit",
            Fit::Center => "center",
        }
    }

    /// The mode of a config text: case-insensitive, anything else is [`Fit::Cover`] (legacy).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|fit| fit.as_str().eq_ignore_ascii_case(text.trim()))
            .unwrap_or_default()
    }
}

impl<'de> Deserialize<'de> for Fit {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Ok(Self::parse(&text))
    }
}

/// What kind of medium is on the lock screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediumKind {
    /// A video (decoded by Media Foundation).
    Video,
    /// An animated picture (decoded in pure Rust).
    Gif,
}

impl MediumKind {
    /// The kind of a file extension (with or without the dot, any case); `None` for an extension outside
    /// [`MEDIA_EXTENSIONS`].
    #[must_use]
    pub fn for_extension(extension: &str) -> Option<Self> {
        let extension = normalize_extension(extension);
        if !MEDIA_EXTENSIONS.contains(&extension.as_str()) {
            None
        } else if extension == "gif" {
            Some(Self::Gif)
        } else {
            Some(Self::Video)
        }
    }
}

/// The extensions the legacy native side accepted as media (`IsMediaExtension`).
pub const MEDIA_EXTENSIONS: [&str; 7] = ["mp4", "m4v", "mov", "wmv", "avi", "mkv", "gif"];

/// True for an extension of [`MEDIA_EXTENSIONS`] (with or without the dot, any case).
#[must_use]
pub fn is_media_extension(extension: &str) -> bool {
    MediumKind::for_extension(extension).is_some()
}

fn normalize_extension(extension: &str) -> String {
    extension.trim().trim_start_matches('.').to_ascii_lowercase()
}

/// The largest medium the protected copy accepts (2 GiB, [ASSUMED] number of the Round F confirmations, D-069).
pub const MAX_MEDIUM_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The version of [`LockConfig`] this build writes and the newest it reads.
pub const CONFIG_VERSION: u32 = 1;

/// A config text that cannot be used.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    /// The text is not valid JSON for the model.
    #[error("the file is not a valid lock screen file: {0}")]
    Malformed(String),
    /// The file was written by a newer version than this build reads.
    #[error("the config version {found} is newer than {CONFIG_VERSION}")]
    Newer {
        /// The version in the file.
        found: u32,
    },
}

/// What the elevated helper writes and the DLL reads (`Config.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockConfig {
    /// The file's version ([`CONFIG_VERSION`]).
    pub version: u32,
    /// True while live playback is on.
    pub enabled: bool,
    /// The kind of the medium.
    pub kind: MediumKind,
    /// The file name of the protected copy inside [`MEDIA_FOLDER`] ([`MEDIUM_STEM`] plus the extension), if any.
    pub medium: Option<String>,
    /// How the medium scales.
    pub fit: Fit,
    /// True when the sound is off (the default, Round F confirmation 6).
    pub muted: bool,
    /// The library folder name of the theme the medium belongs to (data only, never a path; empty when unknown). Written by
    /// the elevated helper from the pipe header (05-112); the DLL ignores it.
    pub theme: String,
    /// The extension of the protected copy without the dot (empty when unknown).
    pub extension: String,
    /// The size of the protected copy in bytes (0 when unknown).
    pub size: u64,
    /// The SHA-256 of the protected copy in lower-case hex (empty when unknown); the service compares it to decide that an
    /// Apply changes nothing.
    pub sha256: String,
    /// True when the lock screen follows the desktop's wallpaper changes (Sync with Desktop, D-18).
    pub sync: bool,
    /// When the helper wrote the file, as `YYYY-MM-DDTHH:MM:SSZ` (UTC); empty when unknown.
    pub written: String,
}

impl Default for LockConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            enabled: false,
            kind: MediumKind::Video,
            medium: None,
            fit: Fit::Cover,
            muted: true,
            theme: String::new(),
            extension: String::new(),
            size: 0,
            sha256: String::new(),
            sync: false,
            written: String::new(),
        }
    }
}

impl LockConfig {
    /// Reads a config text: unknown fields are ignored, a version above [`CONFIG_VERSION`] is refused.
    ///
    /// # Errors
    /// [`ConfigError::Malformed`] for text that is not a config, [`ConfigError::Newer`] for a newer version.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let config: Self = serde_json::from_str(text).map_err(|error| ConfigError::Malformed(error.to_string()))?;
        if config.version > CONFIG_VERSION {
            return Err(ConfigError::Newer { found: config.version });
        }
        Ok(config)
    }
}

/// Whether the lock screen's image elements were found on this Windows build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Elements {
    /// The last lock found them.
    Found,
    /// The last lock did not (the still image is the fallback).
    NotFound,
    /// The crash guard kept the DLL inert, so nothing was searched.
    CrashGuard,
}

/// Which decoder fed the frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecoderKind {
    /// Media Foundation on a Direct3D 11 device (video).
    Hardware,
    /// Media Foundation without a device (video).
    Software,
    /// The pure Rust GIF decoder.
    Gif,
}

/// How the last lock session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndKind {
    /// The quiet end at the unlock (the window gone, hidden, or the images gone).
    Quiet,
    /// The fail-safe restored the images and stopped.
    FailSafe,
}

/// What the DLL writes about the last lock and the service reads (`Status.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockStatus {
    /// The Windows build number the last lock ran on.
    pub build: u32,
    /// The update build revision of that Windows.
    pub ubr: u32,
    /// Whether the elements were found.
    pub elements: Option<Elements>,
    /// The decoder of the last lock, if one ran.
    pub decoder: Option<DecoderKind>,
    /// How the last lock ended, if it did.
    pub end: Option<EndKind>,
}

/// The strikes of the crash guard (`Guard.json`): lock sessions that started and did not reach a reset event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrashGuard {
    /// The strikes counted so far.
    pub strikes: u8,
}

/// The strikes at which the guard turns the DLL inert until the next Apply.
pub const MAX_STRIKES: u8 = 2;

impl CrashGuard {
    /// True when the DLL stays inert.
    #[must_use]
    pub fn is_on(self) -> bool {
        self.strikes >= MAX_STRIKES
    }
}

/// The four magic bytes that start a medium header on the pipe to the elevated helper.
pub const HEADER_MAGIC: [u8; 4] = *b"SLM1";

/// The longest JSON text of a medium header.
pub const MAX_HEADER_BYTES: usize = 512;

/// The longest theme key a header may carry (the key is data for the config, never a path).
pub const MAX_THEME_BYTES: usize = 128;

fn default_muted() -> bool {
    true
}

/// What precedes the medium bytes on the pipe: the kind, the extension, the size and the digest of the medium, and the
/// settings the helper writes into `Config.json` (05-112). The fields after `size` were added by 05-112 and default when
/// missing, so an older reader of a newer frame (and the reverse) still parses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediumHeader {
    /// The kind of the medium.
    pub kind: MediumKind,
    /// The extension without the dot, as in [`MEDIA_EXTENSIONS`].
    pub extension: String,
    /// The number of medium bytes that follow.
    pub size: u64,
    /// The SHA-256 of the medium bytes, 64 lower-case hexadecimal characters; the helper computes its own while it receives and
    /// refuses the medium when the two differ.
    #[serde(default)]
    pub sha256: String,
    /// The library folder name of the theme (at most [`MAX_THEME_BYTES`] bytes, no control character).
    #[serde(default)]
    pub theme: String,
    /// How the medium scales.
    #[serde(default)]
    pub fit: Fit,
    /// True when the sound is off.
    #[serde(default = "default_muted")]
    pub muted: bool,
    /// True when the lock screen follows the desktop's wallpaper changes.
    #[serde(default)]
    pub sync: bool,
}

/// A medium header that cannot be framed or read.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FramingError {
    /// The first four bytes are not [`HEADER_MAGIC`].
    #[error("the header does not start with the magic")]
    BadMagic,
    /// The bytes end before the header does.
    #[error("the header is cut off")]
    Truncated,
    /// The JSON text is longer than [`MAX_HEADER_BYTES`].
    #[error("the header text is longer than {MAX_HEADER_BYTES} bytes")]
    TooLong,
    /// The JSON text is not a header.
    #[error("the header text is not valid: {0}")]
    Malformed(String),
    /// The extension is not one of [`MEDIA_EXTENSIONS`].
    #[error("the extension is not a media extension")]
    BadExtension,
    /// The kind does not fit the extension (a gif is the Gif kind, everything else the Video kind).
    #[error("the kind does not fit the extension")]
    KindMismatch,
    /// The digest is not 64 lower-case hexadecimal characters.
    #[error("the digest is not a SHA-256 in lower-case hex")]
    BadDigest,
    /// The theme key is empty, too long or holds a control character.
    #[error("the theme key is empty, too long or not plain text")]
    BadTheme,
    /// The size is above [`MAX_MEDIUM_BYTES`].
    #[error("the medium is larger than the cap")]
    TooLarge,
}

fn check_header(header: &MediumHeader) -> Result<(), FramingError> {
    let Some(kind) = MediumKind::for_extension(&header.extension) else {
        return Err(FramingError::BadExtension);
    };
    if kind != header.kind {
        return Err(FramingError::KindMismatch);
    }
    if header.size > MAX_MEDIUM_BYTES {
        return Err(FramingError::TooLarge);
    }
    if header.sha256.len() != 64
        || !header
            .sha256
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(FramingError::BadDigest);
    }
    if header.theme.is_empty() || header.theme.len() > MAX_THEME_BYTES || header.theme.chars().any(char::is_control) {
        return Err(FramingError::BadTheme);
    }
    Ok(())
}

/// The frame of a header: the magic, the length of the JSON text as four little-endian bytes, the JSON text.
///
/// # Errors
/// The header's extension, kind or size is refused (see [`FramingError`]).
pub fn encode_header(header: &MediumHeader) -> Result<Vec<u8>, FramingError> {
    check_header(header)?;
    let text = serde_json::to_vec(header).map_err(|error| FramingError::Malformed(error.to_string()))?;
    if text.len() > MAX_HEADER_BYTES {
        return Err(FramingError::TooLong);
    }
    let length = u32::try_from(text.len()).map_err(|_| FramingError::TooLong)?;
    let mut frame = Vec::with_capacity(8 + text.len());
    frame.extend_from_slice(&HEADER_MAGIC);
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&text);
    Ok(frame)
}

/// Reads a header from the start of `bytes` and returns it with the number of bytes it took.
///
/// # Errors
/// A wrong magic, a cut-off or oversized frame, or a header that fails the checks of [`encode_header`].
pub fn decode_header(bytes: &[u8]) -> Result<(MediumHeader, usize), FramingError> {
    if bytes.len() < 4 {
        return Err(FramingError::Truncated);
    }
    if bytes[..4] != HEADER_MAGIC {
        return Err(FramingError::BadMagic);
    }
    let Some(length_bytes) = bytes.get(4..8) else {
        return Err(FramingError::Truncated);
    };
    let length = u32::from_le_bytes([length_bytes[0], length_bytes[1], length_bytes[2], length_bytes[3]]) as usize;
    if length > MAX_HEADER_BYTES {
        return Err(FramingError::TooLong);
    }
    let Some(text) = bytes.get(8..8 + length) else {
        return Err(FramingError::Truncated);
    };
    let header: MediumHeader =
        serde_json::from_slice(text).map_err(|error| FramingError::Malformed(error.to_string()))?;
    check_header(&header)?;
    Ok((header, 8 + length))
}

/// True when the first bytes of a file (`head`, at least 16 bytes when the file has them) fit the format of
/// `extension`: GIF87a or GIF89a for gif, an `ftyp` (also `moov`, `mdat`, `wide`, `free`) box at offset 4 for
/// mp4, m4v and mov, `RIFF` and `AVI ` for avi, the ASF header GUID for wmv, the EBML id for mkv. Anything else, and
/// an extension outside the list, is false.
#[must_use]
pub fn magic_matches(extension: &str, head: &[u8]) -> bool {
    const ASF: [u8; 16] = [
        0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C,
    ];
    match normalize_extension(extension).as_str() {
        "gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "mp4" | "m4v" | "mov" => head.get(4..8).is_some_and(|tag| {
            [b"ftyp", b"moov", b"mdat", b"wide", b"free"]
                .iter()
                .any(|known| tag == &known[..])
        }),
        "avi" => head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"AVI ",
        "wmv" => head.starts_with(&ASF),
        "mkv" => head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        _ => false,
    }
}

/// What the Portal may offer for live playback on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveSupport {
    /// The platform has no live route (macOS, Linux, an x86 package on 64-bit Windows).
    Unsupported,
    /// Live playback is known to work on this Windows build.
    Supported,
    /// The last lock on this build found no elements: only the still image works.
    StillImageOnly,
    /// No lock has been checked on this build yet.
    NotChecked,
}

/// The Windows builds on which a full run (the unlock included) proved live playback: 26100 (the Windows Sandbox run of
/// 2026-12-16, D-068).
pub const VERIFIED_BUILDS: [u32; 1] = [26100];

/// The capability rule (D-002, D-055): never faked. `platform_live` is what the platform reports; `status` is the last
/// status the DLL wrote (if any); `build` and `ubr` are this machine's. The last lock on the same build decides
/// ([`Elements::Found`] on any revision of the build, [`Elements::NotFound`] only on the same revision, so a Windows
/// update tries again); a status without an answer (crash guard) or from another build falls back to [`VERIFIED_BUILDS`].
#[must_use]
pub fn live_support(platform_live: bool, status: Option<&LockStatus>, build: u32, ubr: u32) -> LiveSupport {
    if !platform_live {
        return LiveSupport::Unsupported;
    }
    if let Some(status) = status.filter(|status| status.build == build) {
        match status.elements {
            Some(Elements::Found) => return LiveSupport::Supported,
            Some(Elements::NotFound) if status.ubr == ubr => return LiveSupport::StillImageOnly,
            _ => {}
        }
    }
    if VERIFIED_BUILDS.contains(&build) {
        LiveSupport::Supported
    } else {
        LiveSupport::NotChecked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame with an arbitrary JSON text, for the refusals that `encode_header` would not write.
    fn frame(text: &str) -> Vec<u8> {
        let mut bytes = HEADER_MAGIC.to_vec();
        bytes.extend_from_slice(&u32::try_from(text.len()).expect("a short text").to_le_bytes());
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    fn header(extension: &str, kind: MediumKind, size: u64) -> MediumHeader {
        MediumHeader {
            kind,
            extension: extension.to_owned(),
            size,
            sha256: "0".repeat(64),
            theme: "Theme".to_owned(),
            fit: Fit::Cover,
            muted: true,
            sync: false,
        }
    }

    #[test]
    fn the_clsid_is_neither_the_spike_nor_the_legacy_one() {
        // The two foreign CLSIDs are assembled from parts so that no source line carries them whole.
        let spike = ["{5C5047F6", "977C", "449E", "9D72", "B73D5EB9B72F}"].join("-");
        let legacy = ["{7C4B13B8", "439D", "4F18", "A7F0", "18DCEE32A001}"].join("-");
        assert_ne!(PROVIDER_CLSID.to_uppercase(), spike);
        assert_ne!(PROVIDER_CLSID.to_uppercase(), legacy);
        assert_eq!(
            PROVIDER_CLSID,
            PROVIDER_CLSID.to_uppercase(),
            "the one spelling of the registry key names"
        );
        assert!(PROVIDER_CLSID.starts_with('{') && PROVIDER_CLSID.ends_with('}'));
        assert_eq!(guid_u128(PROVIDER_CLSID), 0xEFE3_2BAF_E6CE_4E8E_82D9_33F5_B678_8FD8);
        assert_ne!(guid_u128(PROVIDER_CLSID), guid_u128(&spike));
        assert_ne!(guid_u128(PROVIDER_CLSID), guid_u128(&legacy));
        assert_eq!(PROVIDER_NAME, "Sucrose Lock Screen");
        assert_eq!(DLL_FILE, "sucrose_lockscreen.dll");
        assert_eq!(INSTALL_FOLDERS, ["Sucrose", "LockScreen"]);
    }

    #[test]
    fn the_fit_names_are_the_legacy_ones_in_the_dialog_order() {
        let names: Vec<&str> = Fit::ALL.iter().map(|fit| fit.as_str()).collect();
        assert_eq!(names, ["cover", "fill", "fit", "center"]);
        assert_eq!(Fit::default(), Fit::Cover);
        assert_eq!(Fit::parse("FILL"), Fit::Fill);
        assert_eq!(Fit::parse(" Center "), Fit::Center);
        assert_eq!(Fit::parse("stretch"), Fit::Cover, "anything else is cover (legacy)");
        assert_eq!(Fit::parse(""), Fit::Cover);
        let config = LockConfig::parse(r#"{"fit":"FIT"}"#).expect("a config");
        assert_eq!(config.fit, Fit::Fit);
        assert_eq!(serde_json::to_string(&Fit::Center).expect("json"), r#""center""#);
    }

    #[test]
    fn the_config_round_trips_and_a_newer_version_is_refused() {
        let config = LockConfig {
            version: CONFIG_VERSION,
            enabled: true,
            kind: MediumKind::Gif,
            medium: Some("Medium.gif".to_owned()),
            fit: Fit::Fill,
            muted: false,
            theme: "Theme".to_owned(),
            extension: "gif".to_owned(),
            size: 42,
            sha256: "ab".repeat(32),
            sync: true,
            written: "2026-12-16T19:00:00Z".to_owned(),
        };
        let text = serde_json::to_string(&config).expect("json");
        assert_eq!(LockConfig::parse(&text), Ok(config));
        let newer = format!(r#"{{"version":{},"enabled":true}}"#, CONFIG_VERSION + 1);
        assert_eq!(
            LockConfig::parse(&newer),
            Err(ConfigError::Newer {
                found: CONFIG_VERSION + 1
            })
        );
        let extra = LockConfig::parse(r#"{"version":1,"enabled":true,"future_field":[1,2]}"#).expect("unknown fields");
        assert!(extra.enabled);
        assert!(extra.muted, "a missing muted is the default: on");
        assert!(matches!(LockConfig::parse("not json"), Err(ConfigError::Malformed(_))));
        assert!(!LockConfig::default().enabled);
    }

    #[test]
    fn the_status_round_trips() {
        let status = LockStatus {
            build: 26100,
            ubr: 9974,
            elements: Some(Elements::NotFound),
            decoder: Some(DecoderKind::Hardware),
            end: Some(EndKind::FailSafe),
        };
        let text = serde_json::to_string(&status).expect("json");
        assert!(text.contains(r#""not_found""#) && text.contains(r#""hardware""#) && text.contains(r#""fail_safe""#));
        assert_eq!(serde_json::from_str::<LockStatus>(&text).expect("status"), status);
        assert_eq!(
            serde_json::from_str::<LockStatus>("{}").expect("empty"),
            LockStatus::default()
        );
        let guard = CrashGuard { strikes: 1 };
        let text = serde_json::to_string(&guard).expect("json");
        assert_eq!(serde_json::from_str::<CrashGuard>(&text).expect("guard"), guard);
        assert!(!guard.is_on());
        assert!(CrashGuard { strikes: MAX_STRIKES }.is_on());
        assert_eq!(
            serde_json::to_string(&Elements::CrashGuard).expect("json"),
            r#""crash_guard""#
        );
    }

    #[test]
    fn the_medium_header_round_trips_and_refuses_bad_frames() {
        let good = header("mp4", MediumKind::Video, 1234);
        let bytes = encode_header(&good).expect("a frame");
        assert_eq!(&bytes[..4], &HEADER_MAGIC);
        let mut with_payload = bytes.clone();
        with_payload.extend_from_slice(b"payload");
        assert_eq!(decode_header(&with_payload), Ok((good.clone(), bytes.len())));
        assert_eq!(decode_header(&[]), Err(FramingError::Truncated));
        assert_eq!(decode_header(&bytes[..bytes.len() - 1]), Err(FramingError::Truncated));
        let mut wrong = bytes.clone();
        wrong[0] = b'X';
        assert_eq!(decode_header(&wrong), Err(FramingError::BadMagic));
        let long = format!(
            r#"{{"kind":"video","extension":"mp4","size":1,"pad":"{}"}}"#,
            "x".repeat(MAX_HEADER_BYTES)
        );
        assert_eq!(decode_header(&frame(&long)), Err(FramingError::TooLong));
        assert_eq!(
            decode_header(&frame(r#"{"kind":"video","extension":"exe","size":1}"#)),
            Err(FramingError::BadExtension)
        );
        assert_eq!(
            decode_header(&frame(r#"{"kind":"video","extension":"gif","size":1}"#)),
            Err(FramingError::KindMismatch),
            "a gif extension with the Video kind"
        );
        assert_eq!(
            decode_header(&frame(r#"{"kind":"gif","extension":"mp4","size":1}"#)),
            Err(FramingError::KindMismatch)
        );
        assert!(matches!(decode_header(&frame("{}")), Err(FramingError::Malformed(_))));
        assert_eq!(
            encode_header(&header("exe", MediumKind::Video, 1)),
            Err(FramingError::BadExtension)
        );
        assert!(
            encode_header(&header("GIF", MediumKind::Gif, 5)).is_ok(),
            "the extension is read in any case"
        );
    }

    #[test]
    fn a_header_needs_a_digest_and_a_plain_theme_key() {
        let mut bad = header("gif", MediumKind::Gif, 5);
        bad.sha256 = "AB".repeat(32);
        assert_eq!(
            encode_header(&bad),
            Err(FramingError::BadDigest),
            "upper case is not the one spelling"
        );
        bad.sha256 = String::new();
        assert_eq!(encode_header(&bad), Err(FramingError::BadDigest));
        let mut theme = header("gif", MediumKind::Gif, 5);
        for text in ["", "a\nb", &"x".repeat(MAX_THEME_BYTES + 1)] {
            theme.theme = text.to_owned();
            assert_eq!(encode_header(&theme), Err(FramingError::BadTheme), "{text:?}");
        }
        theme.theme = "x".repeat(MAX_THEME_BYTES);
        assert!(encode_header(&theme).is_ok());
        let old = frame(r#"{"kind":"gif","extension":"gif","size":1}"#);
        assert_eq!(
            decode_header(&old),
            Err(FramingError::BadDigest),
            "a frame of the first contract has no digest"
        );
    }

    #[test]
    fn the_size_cap_accepts_exactly_the_cap_and_refuses_one_byte_more() {
        let at_cap = header("mkv", MediumKind::Video, MAX_MEDIUM_BYTES);
        let bytes = encode_header(&at_cap).expect("exactly the cap");
        assert_eq!(
            decode_header(&bytes).map(|(header, _)| header.size),
            Ok(MAX_MEDIUM_BYTES)
        );
        let over = header("mkv", MediumKind::Video, MAX_MEDIUM_BYTES + 1);
        assert_eq!(encode_header(&over), Err(FramingError::TooLarge));
        assert_eq!(
            decode_header(&frame(&format!(
                r#"{{"kind":"video","extension":"mkv","size":{}}}"#,
                MAX_MEDIUM_BYTES + 1
            ))),
            Err(FramingError::TooLarge)
        );
    }

    #[test]
    fn the_magic_check_accepts_each_legacy_format_and_refuses_the_rest() {
        let mut mp4 = vec![0, 0, 0, 0x18];
        mp4.extend_from_slice(b"ftypisom");
        assert!(magic_matches("mp4", &mp4) && magic_matches("m4v", &mp4) && magic_matches(".MOV", &mp4));
        for tag in [b"moov", b"mdat", b"wide", b"free"] {
            let mut bytes = vec![0, 0, 0, 8];
            bytes.extend_from_slice(tag);
            assert!(magic_matches("mov", &bytes), "{tag:?}");
        }
        assert!(magic_matches("gif", b"GIF87a\x01\x00") && magic_matches("gif", b"GIF89a\x01\x00"));
        assert!(!magic_matches("gif", b"GIF90a\x01\x00"));
        let mut avi = b"RIFF".to_vec();
        avi.extend_from_slice(&[0, 0, 0, 0]);
        avi.extend_from_slice(b"AVI LIST");
        assert!(magic_matches("avi", &avi));
        avi[8] = b'W';
        assert!(!magic_matches("avi", &avi), "RIFF without the AVI form type");
        let asf = [
            0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C, 1, 2,
        ];
        assert!(magic_matches("wmv", &asf));
        assert!(magic_matches("mkv", &[0x1A, 0x45, 0xDF, 0xA3, 0x9F]));
        assert!(!magic_matches("mkv", &mp4), "the wrong format for the extension");
        assert!(!magic_matches("mp4", b"GIF89a"));
        assert!(!magic_matches("mp4", &[]));
        assert!(!magic_matches("exe", b"MZ\x90\x00"));
    }

    #[test]
    fn live_support_follows_the_last_lock_and_the_verified_builds() {
        let found = LockStatus {
            build: 26300,
            ubr: 1,
            elements: Some(Elements::Found),
            ..LockStatus::default()
        };
        let missing = LockStatus {
            build: 26300,
            ubr: 1,
            elements: Some(Elements::NotFound),
            ..LockStatus::default()
        };
        assert_eq!(live_support(false, Some(&found), 26300, 1), LiveSupport::Unsupported);
        assert_eq!(
            live_support(false, None, 26100, 1),
            LiveSupport::Unsupported,
            "the platform decides first"
        );
        assert_eq!(
            live_support(true, Some(&found), 26300, 2),
            LiveSupport::Supported,
            "any revision of the build"
        );
        assert_eq!(
            live_support(true, Some(&missing), 26300, 1),
            LiveSupport::StillImageOnly
        );
        assert_eq!(
            live_support(true, Some(&missing), 26300, 2),
            LiveSupport::NotChecked,
            "a Windows update tries again"
        );
        assert_eq!(live_support(true, None, 26300, 1), LiveSupport::NotChecked);
        assert_eq!(
            live_support(true, Some(&found), 26200, 1),
            LiveSupport::NotChecked,
            "another build"
        );
        assert_eq!(
            live_support(true, None, 26100, 1),
            LiveSupport::Supported,
            "a verified build, never checked"
        );
        let missing_verified = LockStatus {
            build: 26100,
            ubr: 9974,
            elements: Some(Elements::NotFound),
            ..LockStatus::default()
        };
        assert_eq!(
            live_support(true, Some(&missing_verified), 26100, 9974),
            LiveSupport::StillImageOnly,
            "the last lock beats the verified list"
        );
        let guarded = LockStatus {
            build: 26300,
            elements: Some(Elements::CrashGuard),
            ..LockStatus::default()
        };
        assert_eq!(live_support(true, Some(&guarded), 26300, 1), LiveSupport::NotChecked);
    }
}

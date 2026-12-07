//! The writes of the Soferity API that the product sends (SVC-06, STOR-01, D-32): the legacy identity, the Download post of a
//! store install and the Search post of a settled search. Everything goes through [`Client`], so https only, the User-Agent the server checks and a byte cap hold here too.
//!
//! The identity is the legacy one so the server's statistics continue: MD5 of the UTF-8 text `<user name>-<model>-<SID>`, read
//! as a .NET `Guid` (the first three groups little-endian) and written in the "D" form in lower case. MD5 is the pure Rust
//! `md-5` crate, which does not use the operating system's crypto API: the legacy `Unique.Generate` fell back to the first 16
//! bytes of SHA-256 only when the OS refused MD5 under a FIPS policy, and no policy can refuse this one, so there is no fallback
//! and the GUID equals the C# one wherever the C# MD5 ran. The three inputs never leave the process; only the GUID is sent.

use md5::{Digest, Md5};
use serde::Serialize;

use crate::{Client, HttpError};

/// The identity the server refuses (the legacy fallback when the identity could not be built).
pub const ZERO_GUID: &str = "00000000-0000-0000-0000-000000000000";

/// The most bytes of the server's answer to a post that are read; the answer is a short status text.
const ANSWER_CAP: u64 = 64 * 1024;

/// The legacy identity GUID of the three inputs: lower case, "D" form (`8-4-4-4-12`).
#[must_use]
pub fn identity_guid(user_name: &str, model: &str, identifier: &str) -> String {
    let digest = Md5::digest(format!("{user_name}-{model}-{identifier}").as_bytes());
    let mut bytes: [u8; 16] = digest.into();
    // new Guid(byte[]): the first int and the next two shorts are little-endian, the last eight bytes as they are.
    bytes[0..4].reverse();
    bytes[4..6].reverse();
    bytes[6..8].reverse();
    let hex = |range: std::ops::Range<usize>| {
        bytes[range]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    format!(
        "{}-{}-{}-{}-{}",
        hex(0..4),
        hex(4..6),
        hex(6..8),
        hex(8..10),
        hex(10..16)
    )
}

/// Whether `text` is a GUID in the "D" form (so it is safe in an address).
fn is_guid_text(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// The payload of the Download post (legacy `DownloadTelemetryData`); the JSON names and their order are the legacy ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct DownloadTelemetry {
    /// The version of this app, as the C# app writes it (at most 15 characters).
    pub app_version: String,
    /// The store key of the theme (at most 100 characters).
    pub wallpaper_title: String,
    /// The theme's own version (at most 15 characters).
    pub wallpaper_version: String,
    /// The last segment of the theme's store source, a slash and the key (at most 200 characters).
    pub wallpaper_location: String,
    /// The app version the theme was made with (at most 15 characters).
    pub wallpaper_app_version: String,
}

impl DownloadTelemetry {
    /// The fields with the most characters the server accepts, in payload order; the server counts UTF-16 code units.
    fn limits(&self) -> [(&'static str, &str, usize); 5] {
        [
            ("AppVersion", &self.app_version, 15),
            ("WallpaperTitle", &self.wallpaper_title, 100),
            ("WallpaperVersion", &self.wallpaper_version, 15),
            ("WallpaperLocation", &self.wallpaper_location, 200),
            ("WallpaperAppVersion", &self.wallpaper_app_version, 15),
        ]
    }

    /// Checks what the server's controller checks: no empty field, and no field longer than its limit.
    ///
    /// # Errors
    ///
    /// The JSON name of the first field the server would refuse.
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Some((name, ..)) = self.limits().into_iter().find(|(_, value, _)| value.is_empty()) {
            return Err(name);
        }
        match self
            .limits()
            .into_iter()
            .find(|(_, value, limit)| value.encode_utf16().count() > *limit)
        {
            Some((name, ..)) => Err(name),
            None => Ok(()),
        }
    }
}

/// Why a Download post did not succeed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DownloadPostError {
    /// Nothing was sent: the identity or a field of the payload is one the server would refuse (the name of what).
    #[error("the post was not sent: {0}")]
    NotSent(&'static str),
    /// The request was made and failed or was refused.
    #[error(transparent)]
    Http(#[from] HttpError),
}

/// Sends the Download post of one store install to `<base>/v8/Telemetry/Download/<guid>` and returns the status the server
/// answered. The post is validated first and never tried again; the all-zero GUID, which the server refuses, is never sent.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
pub fn post_download(
    client: &Client,
    base: &str,
    guid: &str,
    payload: &DownloadTelemetry,
) -> Result<u16, DownloadPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    payload.validate().map_err(DownloadPostError::NotSent)?;
    send(client, base, "Download", guid, payload)
}

/// Serialises `payload` and posts it to `<base>/v8/Telemetry/<kind>/<guid>`; the caller has checked the identity and the payload.
fn send<T: Serialize>(
    client: &Client,
    base: &str,
    kind: &str,
    guid: &str,
    payload: &T,
) -> Result<u16, DownloadPostError> {
    let body = serde_json::to_vec(payload).map_err(|_| DownloadPostError::NotSent("payload"))?;
    let url = format!("{}/v8/Telemetry/{kind}/{guid}", base.trim_end_matches('/'));
    let (status, _) = client.post_json_with_status(&url, &body, ANSWER_CAP)?;
    Ok(status)
}

/// The payload of the Search post (legacy `SearchTelemetryData`); the JSON names and their order are the legacy ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SearchTelemetry {
    /// The text the person typed, trimmed (at most 50 characters; the search box takes 20).
    pub query_text: String,
    /// The page it was typed on: `Library` or `Store` (at most 25 characters).
    pub active_page: String,
    /// The version of this app, as the C# app writes it (at most 15 characters).
    pub app_version: String,
}

impl SearchTelemetry {
    /// The fields with the most characters the server accepts, in payload order; the server counts UTF-16 code units.
    fn limits(&self) -> [(&'static str, &str, usize); 3] {
        [
            ("QueryText", &self.query_text, 50),
            ("ActivePage", &self.active_page, 25),
            ("AppVersion", &self.app_version, 15),
        ]
    }

    /// Checks what the server's controller checks: no empty field, and no field longer than its limit.
    ///
    /// # Errors
    ///
    /// The JSON name of the first field the server would refuse; never the text itself.
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Some((name, ..)) = self.limits().into_iter().find(|(_, value, _)| value.is_empty()) {
            return Err(name);
        }
        match self
            .limits()
            .into_iter()
            .find(|(_, value, limit)| value.encode_utf16().count() > *limit)
        {
            Some((name, ..)) => Err(name),
            None => Ok(()),
        }
    }
}

/// Why a Search post did not succeed: the same cases as the Download post's.
pub type SearchPostError = DownloadPostError;

/// Sends the Search post of one settled search to `<base>/v8/Telemetry/Search/<guid>` and returns the status the server answered.
/// The post is validated first and never tried again; the all-zero GUID, which the server refuses, is never sent.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
pub fn post_search(client: &Client, base: &str, guid: &str, payload: &SearchTelemetry) -> Result<u16, SearchPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    payload.validate().map_err(DownloadPostError::NotSent)?;
    send(client, base, "Search", guid, payload)
}

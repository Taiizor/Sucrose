//! The writes of the Soferity API that the product sends (SVC-06, STOR-01, STOR-05, D-32, D-43): the Online heartbeat of the
//! telemetry module, the Download post of a store install, the Search post of a settled search and the check and the post of a
//! theme report. Everything goes through [`Client`], so https only, the User-Agent the server checks and a byte cap hold here too.
//!
//! The identity every call carries is the random installation ID of the settings (`General.InstallationId`, D-43): a GUID in the "D"
//! form that nothing on the computer is derived into. The server refuses the all-zero GUID and a text that is not a GUID, and so
//! does every function here before it sends anything.

use std::{path::Path, sync::atomic::AtomicBool};

use serde::Serialize;

use crate::{Client, HttpError, Progress, percent_encode};

/// The identity the server refuses (the legacy fallback when the identity could not be built).
pub const ZERO_GUID: &str = "00000000-0000-0000-0000-000000000000";

/// The most bytes of the server's answer to a post that are read; the answer is a short status text.
const ANSWER_CAP: u64 = 64 * 1024;

/// Whether `text` is a GUID in the "D" form (so it is safe in an address).
#[must_use]
pub fn is_guid_text(text: &str) -> bool {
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
pub(crate) fn send<T: Serialize>(
    client: &Client,
    base: &str,
    kind: &str,
    guid: &str,
    payload: &T,
) -> Result<u16, DownloadPostError> {
    send_to(client, base, &format!("Telemetry/{kind}"), guid, payload)
}

/// Serialises `payload` and posts it to `<base>/v8/<path>/<guid>`; the caller has checked the identity and the payload.
fn send_to<T: Serialize>(
    client: &Client,
    base: &str,
    path: &str,
    guid: &str,
    payload: &T,
) -> Result<u16, DownloadPostError> {
    let body = serde_json::to_vec(payload).map_err(|_| DownloadPostError::NotSent("payload"))?;
    let url = format!("{}/v8/{path}/{guid}", base.trim_end_matches('/'));
    let (status, _) = client.post_json_with_status(&url, &body, ANSWER_CAP)?;
    Ok(status)
}

/// The payload of the Online post (legacy `OnlineTelemetryData`); the JSON names and their order are the legacy ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct OnlineTelemetry {
    /// The version of this app, as the C# app writes it (at most 15 characters).
    pub app_version: String,
    /// Seconds: 1 for the first post of a run, then the interval between the posts (1 to 150).
    pub time: u32,
}

impl OnlineTelemetry {
    /// Checks what the server's `OnlineTelemetryController` checks: `Time` from 1 to 150 and an `AppVersion` of at most 15
    /// characters (UTF-16 code units, as C# counts).
    ///
    /// # Errors
    ///
    /// The JSON name of the first field the server would refuse.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=150).contains(&self.time) {
            return Err("Time");
        }
        if self.app_version.encode_utf16().count() > 15 {
            return Err("AppVersion");
        }
        Ok(())
    }
}

/// Sends the Online post of the telemetry module to `<base>/v8/Telemetry/Online/<guid>` and returns the status the server
/// answered. The post is validated first and never tried again; the all-zero GUID, which the server refuses, is never sent.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
pub fn post_online(
    client: &Client,
    base: &str,
    guid: &str,
    payload: &OnlineTelemetry,
) -> Result<u16, DownloadPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    payload.validate().map_err(DownloadPostError::NotSent)?;
    send(client, base, "Online", guid, payload)
}

/// The payload of the Update post (legacy `UpdateTelemetryData`); the JSON names and their order are the legacy ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct UpdateTelemetry {
    /// The version of this app, as the C# app writes it (at most 15 characters).
    pub app_version: String,
    /// How the check was started: a legacy `UpdateAutoType` name (at most 25 characters).
    pub update_auto_type: String,
}

impl UpdateTelemetry {
    /// Checks what the server's `UpdateTelemetryController` checks: both fields present and not empty, `AppVersion` of at most 15
    /// and `UpdateAutoType` of at most 25 characters (UTF-16 code units, as C# counts).
    ///
    /// # Errors
    ///
    /// The JSON name of the first field the server would refuse.
    pub fn validate(&self) -> Result<(), &'static str> {
        let fields = [
            ("AppVersion", &self.app_version, 15),
            ("UpdateAutoType", &self.update_auto_type, 25),
        ];
        if let Some((name, ..)) = fields.iter().find(|(_, value, _)| value.is_empty()) {
            return Err(name);
        }
        match fields
            .iter()
            .find(|(_, value, limit)| value.encode_utf16().count() > *limit)
        {
            Some((name, ..)) => Err(name),
            None => Ok(()),
        }
    }
}

/// Sends the Update post of one check for updates to `<base>/v8/Telemetry/Update/<guid>` and returns the status the server
/// answered. The post is validated first and never tried again; the all-zero GUID, which the server refuses, is never sent.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
pub fn post_update(
    client: &Client,
    base: &str,
    guid: &str,
    payload: &UpdateTelemetry,
) -> Result<u16, DownloadPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    payload.validate().map_err(DownloadPostError::NotSent)?;
    send(client, base, "Update", guid, payload)
}

/// Sends one crash report to `<base>/v8/Exception/Throw/<guid>` and returns the status the server answered. `report` is the JSON text of
/// the legacy `ThrowExceptionData` (`sucrose_core::crash_report::CrashReport`, which the caller has validated); an empty one and the
/// all-zero GUID, which the server refuses, are never sent. The post is made once; what to do with the report after a refusal or a
/// failure is the caller's decision.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
pub fn post_exception(client: &Client, base: &str, guid: &str, report: &[u8]) -> Result<u16, DownloadPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    if report.is_empty() {
        return Err(DownloadPostError::NotSent("payload"));
    }
    let url = format!("{}/v8/Exception/Throw/{guid}", base.trim_end_matches('/'));
    let (status, _) = client.post_json_with_status(&url, report, ANSWER_CAP)?;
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

/// The payload of a theme report (legacy `ReportOptionalData`); the JSON names and their order are the legacy ones. The contact
/// email and the notes are the person's own words: `Debug` leaves them out, and nothing here logs them.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ReportPayload {
    /// The version of this app, as the C# app writes it (at most 15 characters).
    pub app_version: String,
    /// The email address the person gave (at most 250 characters).
    pub contact_email: String,
    /// The store key of the reported theme (at most 100 characters).
    pub wallpaper_title: String,
    /// The reason, as its legacy tag: the `ReportThemeType` name (at most 100 characters).
    pub related_category: String,
    /// The theme's own version (at most 15 characters).
    pub wallpaper_version: String,
    /// The last segment of the theme's store source, a slash and the key (at most 200 characters).
    pub wallpaper_location: String,
    /// What the person wrote (at most 2500 characters).
    pub description_message: String,
    /// The app version the theme was made with (at most 15 characters).
    pub wallpaper_app_version: String,
}

impl std::fmt::Debug for ReportPayload {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ReportPayload")
            .field("wallpaper_title", &self.wallpaper_title)
            .field("related_category", &self.related_category)
            .field("contact_email", &"<not shown>")
            .field("description_message", &"<not shown>")
            .finish_non_exhaustive()
    }
}

impl ReportPayload {
    /// The fields with the most characters the server accepts, in payload order; the server counts UTF-16 code units.
    fn limits(&self) -> [(&'static str, &str, usize); 8] {
        [
            ("AppVersion", &self.app_version, 15),
            ("ContactEmail", &self.contact_email, 250),
            ("WallpaperTitle", &self.wallpaper_title, 100),
            ("RelatedCategory", &self.related_category, 100),
            ("WallpaperVersion", &self.wallpaper_version, 15),
            ("WallpaperLocation", &self.wallpaper_location, 200),
            ("DescriptionMessage", &self.description_message, 2500),
            ("WallpaperAppVersion", &self.wallpaper_app_version, 15),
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

/// Why a report check or a report post did not succeed: the same cases as the Download post's.
pub type ReportPostError = DownloadPostError;

/// Asks the server whether this identity may report now: `GET <base>/v8/Optional/Report/Check/<guid>`. The server answers 200, or 422
/// when it refuses the identity or its limit; the check creates the person's record on the server, so it is made only when the person
/// asked to send a report. Returns 200 when the server agreed.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request (the all-zero GUID, which the server refuses, is never sent), or
/// [`DownloadPostError::Http`] with the request's error (a refusal is [`HttpError::Status`]).
pub fn check_report(client: &Client, base: &str, guid: &str) -> Result<u16, ReportPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    let url = format!("{}/v8/Optional/Report/Check/{guid}", base.trim_end_matches('/'));
    client.get_bytes(&url, ANSWER_CAP)?;
    Ok(200)
}

/// Sends one report to `<base>/v8/Optional/Report/<guid>` and returns the status the server answered. The report is validated
/// first and never tried again; the all-zero GUID, which the server refuses, is never sent.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
pub fn post_report(client: &Client, base: &str, guid: &str, payload: &ReportPayload) -> Result<u16, ReportPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    payload.validate().map_err(DownloadPostError::NotSent)?;
    send_to(client, base, "Optional/Report", guid, payload)
}

/// The most bytes of a theme archive the Publish step uploads: 90 MiB (the legacy `LimitSize`; the server's own limit is 100 MiB).
pub const UPLOAD_MAX_BYTES: u64 = 90 * 1024 * 1024;

/// The longest category the server takes, in characters (legacy `UploadOptionalController`).
const UPLOAD_CATEGORY_MAX: usize = 100;

/// The longest app version the server takes, in characters.
const UPLOAD_VERSION_MAX: usize = 15;

/// Why an upload check or an upload did not succeed: the same cases as the Download post's.
pub type UploadError = DownloadPostError;

/// Asks the server whether this identity may upload a theme now: `GET <base>/v8/Optional/Upload/Theme/Check/<guid>`. The server answers
/// 200, or 422 when it refuses the identity or its daily limit (3 uploads a day); the check creates the person's record on the
/// server, so it is made only when the person pressed Publish Theme. Returns 200 when the server agreed.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request (the all-zero GUID, which the server refuses, is never sent), or
/// [`DownloadPostError::Http`] with the request's error (a refusal is [`HttpError::Status`]).
pub fn check_upload(client: &Client, base: &str, guid: &str) -> Result<u16, UploadError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    let url = format!("{}/v8/Optional/Upload/Theme/Check/{guid}", base.trim_end_matches('/'));
    client.get_bytes(&url, ANSWER_CAP)?;
    Ok(200)
}

/// Uploads the archive at `path` as `file_name` to `<base>/v8/Optional/Upload/Theme/<guid>/<category>/<app_version>` and returns the
/// status the server answered. The upload is checked first (a `category` of 1 to 100 characters with no `/`, an `app_version` of 1 to
/// 15 characters, a file of 1 byte to [`UPLOAD_MAX_BYTES`]) and never tried again; the all-zero GUID is never sent. `progress` and
/// `cancel` are those of [`Client::post_file`]; a stop is [`HttpError::Cancelled`] inside [`DownloadPostError::Http`].
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
#[allow(clippy::too_many_arguments, reason = "the parts of one upload")]
pub fn post_upload(
    client: &Client,
    base: &str,
    guid: &str,
    category: &str,
    app_version: &str,
    file_name: &str,
    path: &Path,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<u16, UploadError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    let characters = category.encode_utf16().count();
    if characters == 0 || characters > UPLOAD_CATEGORY_MAX || category.contains('/') || category.contains('\\') {
        return Err(DownloadPostError::NotSent("category"));
    }
    let characters = app_version.encode_utf16().count();
    if characters == 0 || characters > UPLOAD_VERSION_MAX || app_version.contains('/') {
        return Err(DownloadPostError::NotSent("appVersion"));
    }
    match path.metadata() {
        Ok(meta) if meta.is_file() && meta.len() > 0 && meta.len() <= UPLOAD_MAX_BYTES => {}
        _ => return Err(DownloadPostError::NotSent("file")),
    }
    let url = format!(
        "{}/v8/Optional/Upload/Theme/{guid}/{}/{}",
        base.trim_end_matches('/'),
        percent_encode(category),
        percent_encode(app_version)
    );
    let (status, _) = client.post_file(
        &url,
        "file",
        file_name,
        "application/zip",
        path,
        ANSWER_CAP,
        cancel,
        progress,
    )?;
    Ok(status)
}

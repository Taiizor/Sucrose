//! The release list of the update server, the channel choice and the package of this build (SVC-03).
//!
//! The list is the GitHub-like JSON of `GET /v8/Kernel/Release`, newest first. Its text is untrusted until the signature
//! checks of a later step accept the package: this module only reads names, sizes and addresses.

use serde::Deserialize;
use sucrose_core::version::LegacyVersion;
use thiserror::Error;

use crate::naming::{ArchToken, Extension, installer_name, parse_tag, release_text, signature_name};

/// The most bytes a release list may have; the live list of six releases is about 22 KiB.
const MAX_LIST_BYTES: usize = 4 * 1024 * 1024;

/// One file of a release.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Asset {
    /// The file name.
    pub name: String,
    /// The size in bytes the server states.
    pub size: u64,
    /// Where the file is downloaded from.
    #[serde(rename = "browser_download_url")]
    pub url: String,
}

/// One entry of the list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Release {
    /// The tag, `v` and four numbers.
    #[serde(rename = "tag_name")]
    pub tag: String,
    /// Whether the entry is a pre-release.
    #[serde(default)]
    pub prerelease: bool,
    /// The files of the release.
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// The update channel (the legacy `ChannelType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Stable releases only.
    Release,
    /// The newest entry, pre-releases included.
    PreRelease,
}

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Nothing newer is installable: the newest entry of the channel is not greater than the running version, the
    /// channel has no entry or its tag is not a four-part version.
    UpToDate,
    /// A greater version, with the package and the signature file of this architecture.
    Update {
        /// The version of the release.
        version: LegacyVersion,
        /// The installer or archive.
        installer: Asset,
        /// The `.sig` file.
        signature: Asset,
    },
    /// A greater version that holds no package or no signature for this architecture.
    NoAssetForArch,
}

/// Why a list is refused.
#[derive(Debug, Error)]
pub enum ReleaseError {
    /// The list is too large or not the expected JSON.
    #[error("the release list is not valid: {0}")]
    Malformed(String),
}

/// Reads a release list; fields the update needs are required, any other field is ignored.
pub fn parse_releases(bytes: &[u8]) -> Result<Vec<Release>, ReleaseError> {
    if bytes.len() > MAX_LIST_BYTES {
        return Err(ReleaseError::Malformed("the list is too large".to_owned()));
    }
    serde_json::from_slice(bytes).map_err(|error| ReleaseError::Malformed(error.to_string()))
}

/// The release a channel takes (legacy `services.md` section 8): the first entry that is not a pre-release for
/// [`Channel::Release`], the first entry for [`Channel::PreRelease`].
fn newest(list: &[Release], channel: Channel) -> Option<&Release> {
    match channel {
        Channel::Release => list.iter().find(|release| !release.prerelease),
        Channel::PreRelease => list.first(),
    }
}

/// Chooses what to install: the newest release of the channel when its version is greater than `running`, with the
/// exact asset names of this build's architecture and `extension` (D-06).
pub fn choose(
    list: &[Release],
    channel: Channel,
    running: LegacyVersion,
    arch: ArchToken,
    extension: Extension,
) -> Choice {
    let Some(release) = newest(list, channel) else {
        return Choice::UpToDate;
    };
    let Some(version) = parse_tag(&release.tag) else {
        return Choice::UpToDate;
    };
    if version <= running {
        return Choice::UpToDate;
    }
    let Some(text) = release_text(version) else {
        return Choice::UpToDate;
    };
    let installer_name = installer_name(arch, &text, extension);
    let signature_name = signature_name(arch, &text);
    let find = |wanted: &str| release.assets.iter().find(|asset| asset.name == wanted);
    match (find(&installer_name), find(&signature_name)) {
        (Some(installer), Some(signature)) => Choice::Update {
            version,
            installer: installer.clone(),
            signature: signature.clone(),
        },
        _ => Choice::NoAssetForArch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signature::Arch;

    fn asset(name: String) -> Asset {
        Asset {
            size: 10,
            url: format!("https://example.invalid/{name}"),
            name,
        }
    }

    fn release(tag: &str, prerelease: bool, arches: &[Arch]) -> Release {
        let text = tag.trim_start_matches('v');
        let mut assets = Vec::new();
        for arch in arches {
            assets.push(asset(installer_name(*arch, text, Extension::Executable)));
            assets.push(asset(installer_name(*arch, text, Extension::Compressed)));
            assets.push(asset(signature_name(*arch, text)));
        }
        Release {
            tag: tag.to_owned(),
            prerelease,
            assets,
        }
    }

    fn all() -> [Arch; 3] {
        [Arch::X64, Arch::X86, Arch::Arm64]
    }

    fn running() -> LegacyVersion {
        LegacyVersion::new(26, 11, 22, 0)
    }

    fn chosen(list: &[Release], channel: Channel) -> Choice {
        choose(list, channel, running(), Arch::X64, Extension::Executable)
    }

    fn version_of(choice: &Choice) -> Option<LegacyVersion> {
        match choice {
            Choice::Update { version, .. } => Some(*version),
            _ => None,
        }
    }

    #[test]
    fn the_release_channel_takes_the_first_non_prerelease() {
        let list = [
            release("v26.12.9.0", true, &all()),
            release("v26.12.5.0", false, &all()),
            release("v26.12.1.0", false, &all()),
        ];
        assert_eq!(
            version_of(&chosen(&list, Channel::Release)),
            Some(LegacyVersion::new(26, 12, 5, 0))
        );
        let only_pre = [release("v26.12.9.0", true, &all())];
        assert_eq!(chosen(&only_pre, Channel::Release), Choice::UpToDate);
        assert_eq!(chosen(&[], Channel::Release), Choice::UpToDate);
    }

    #[test]
    fn the_prerelease_channel_takes_the_first_entry() {
        let list = [
            release("v26.12.9.0", true, &all()),
            release("v26.12.5.0", false, &all()),
        ];
        assert_eq!(
            version_of(&chosen(&list, Channel::PreRelease)),
            Some(LegacyVersion::new(26, 12, 9, 0))
        );
        assert_eq!(chosen(&[], Channel::PreRelease), Choice::UpToDate);
    }

    #[test]
    fn only_a_greater_version_is_an_update() {
        let same = [release("v26.11.22.0", false, &all())];
        assert_eq!(chosen(&same, Channel::Release), Choice::UpToDate);
        let older = [release("v26.11.5.0", false, &all())];
        assert_eq!(chosen(&older, Channel::Release), Choice::UpToDate);
        let newer_revision = [release("v26.11.22.1", false, &all())];
        assert!(version_of(&chosen(&newer_revision, Channel::Release)).is_some());
        // A tag the updater cannot read is nothing to install.
        let odd = [release("v26.12.9", false, &all())];
        assert_eq!(chosen(&odd, Channel::Release), Choice::UpToDate);
    }

    #[test]
    fn the_installer_and_signature_of_this_architecture_are_found() {
        let list = [release("v26.12.5.0", false, &all())];
        for arch in all() {
            for extension in [Extension::Executable, Extension::Compressed] {
                match choose(&list, Channel::Release, running(), arch, extension) {
                    Choice::Update {
                        version,
                        installer,
                        signature,
                    } => {
                        assert_eq!(version, LegacyVersion::new(26, 12, 5, 0));
                        assert_eq!(installer.name, installer_name(arch, "26.12.5.0", extension));
                        assert_eq!(signature.name, signature_name(arch, "26.12.5.0"));
                    }
                    other => panic!("expected an update, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn a_release_without_this_architecture_says_so() {
        let no_arm = [release("v26.12.5.0", false, &[Arch::X64, Arch::X86])];
        assert_eq!(
            choose(&no_arm, Channel::Release, running(), Arch::Arm64, Extension::Executable),
            Choice::NoAssetForArch
        );
        // The C# release of today has no signature: the installer alone is not enough.
        let mut unsigned = release("v26.12.5.0", false, &[Arch::X64]);
        unsigned.assets.retain(|asset| !asset.name.ends_with(".sig"));
        assert_eq!(chosen(&[unsigned], Channel::Release), Choice::NoAssetForArch);
        // Another framework's package is not this build's package.
        let mut other = release("v26.12.5.0", false, &[Arch::X64]);
        other.assets.retain(|asset| asset.name.ends_with(".sig"));
        other
            .assets
            .push(asset("Sucrose_Bundle_.NET_11.0_x64_26.12.5.0.exe".to_owned()));
        assert_eq!(chosen(&[other], Channel::Release), Choice::NoAssetForArch);
    }

    #[test]
    fn the_live_list_is_read_and_unknown_fields_are_ignored() {
        let list = parse_releases(include_bytes!("../tests/fixtures/release.json")).expect("the fixture parses");
        assert_eq!(list.len(), 6);
        assert!(!list[0].prerelease && list[1].prerelease);
        let extra = br#"[{"tag_name":"v1.2.3.4","other":1,"assets":[{"name":"a","size":1,"browser_download_url":"u","x":null}]}]"#;
        assert_eq!(parse_releases(extra).expect("parses").len(), 1);
        assert!(parse_releases(b"{}").is_err());
        assert!(parse_releases(br#"[{"prerelease":false}]"#).is_err());
    }
}

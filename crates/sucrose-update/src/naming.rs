//! Release asset and tag names (D-06) and the port of the C# updater's asset matching rule.
//!
//! A release carries, per architecture, the installer (`.exe`) and the archive (`.7z`) under the legacy name
//! `Sucrose_Bundle_.NET_Framework_4.8_<arch>_<YY.M.D.R>.<ext>` and one signature file
//! `Sucrose_Bundle_<arch>_<YY.M.D.R>.sig`. The signature name holds no framework token and no installer extension, so the C#
//! updater of every installed version, which matches an asset with `Contains`, can never pick it as its installer
//! ([`csharp_pick`] is that rule, proven in the tests over every order of a release's assets).

use sucrose_core::version::LegacyVersion;

use crate::signature::Arch;

/// The architecture token of asset names and signatures: `x64`, `x86` or `ARM64`.
pub type ArchToken = Arch;

/// The legacy application name that starts every asset name (`SMMRG.AppName`).
const APP_NAME: &str = "Sucrose";

/// The legacy bundle word of asset names (`SMMRG.Bundle`).
const BUNDLE: &str = "Bundle";

/// The framework token the C# updater tries first (`FrameworkType.NET_11_0`).
pub const FRAMEWORK_NET_11: &str = ".NET_11.0";

/// The framework token of the Rust packages (D-06) and the C# updater's fallback (`DefaultFrameworkType`).
pub const FRAMEWORK_NET_FRAMEWORK_48: &str = ".NET_Framework_4.8";

/// What a package is: the installer or the archive (the legacy `ExtensionType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extension {
    /// The installer, `.exe`.
    Executable,
    /// The archive, `.7z`.
    Compressed,
}

impl Extension {
    /// The suffix of an asset name, with its dot.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Executable => ".exe",
            Self::Compressed => ".7z",
        }
    }
}

/// The architecture token of a Rust target architecture name (`std::env::consts::ARCH`); `None` for an
/// architecture Sucrose publishes no package for.
pub fn arch_of_target(target_arch: &str) -> Option<ArchToken> {
    match target_arch {
        "x86_64" => Some(Arch::X64),
        "x86" => Some(Arch::X86),
        "aarch64" => Some(Arch::Arm64),
        _ => None,
    }
}

/// The architecture token of this build.
pub fn this_build_arch() -> Option<ArchToken> {
    arch_of_target(std::env::consts::ARCH)
}

/// The four-part release text (`YY.M.D.R`) of a version; `None` when it has fewer than four parts.
pub fn release_text(version: LegacyVersion) -> Option<String> {
    (version.build >= 0 && version.revision >= 0).then(|| version.to_string())
}

/// The tag of a release: `v` and the four numbers; `None` when the version has fewer than four parts.
pub fn tag_of(version: LegacyVersion) -> Option<String> {
    release_text(version).map(|text| format!("v{text}"))
}

/// The version of a tag: `v`, then four dot-separated numbers and nothing else. A suffix such as `-rc1` is refused
/// because the C# rule ([`csharp_clear`]) would turn its digit into a fifth number of the version.
pub fn parse_tag(tag: &str) -> Option<LegacyVersion> {
    let text = tag.strip_prefix('v')?;
    if text.split('.').count() != 4 || !text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.') {
        return None;
    }
    LegacyVersion::parse(text).ok()
}

/// The name of the installer or archive of a release under the legacy scheme (D-06).
pub fn installer_name(arch: ArchToken, release: &str, extension: Extension) -> String {
    format!(
        "{APP_NAME}_{BUNDLE}_{FRAMEWORK_NET_FRAMEWORK_48}_{}_{release}{}",
        arch.as_str(),
        extension.as_str()
    )
}

/// The name of the signature file of a release (D-06): no framework token and no installer extension.
pub fn signature_name(arch: ArchToken, release: &str) -> String {
    format!("{APP_NAME}_{BUNDLE}_{}_{release}.sig", arch.as_str())
}

/// `Versionly.Clear`: every character but digits and dots is dropped, then the text is read as a `System.Version`
/// (two to four numbers); `None` where the C# constructor throws.
pub fn csharp_clear(text: &str) -> Option<LegacyVersion> {
    let kept: String = text.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    LegacyVersion::parse(&kept).ok()
}

/// The asset the C# updater picks (MainWindow.xaml.cs, `StepSearching`): the first name that contains
/// `Sucrose_Bundle_<framework>_<arch>_<latest><ext>` for the `.NET_11.0` token, else the first for
/// `.NET_Framework_4.8`. It is a port of the legacy rule for the tests and for nothing else: the Rust updater picks
/// an exact name ([`installer_name`]).
pub fn csharp_pick<'a>(
    names: &[&'a str],
    arch: ArchToken,
    latest: LegacyVersion,
    extension: Extension,
) -> Option<&'a str> {
    [FRAMEWORK_NET_11, FRAMEWORK_NET_FRAMEWORK_48]
        .into_iter()
        .find_map(|framework| {
            let wanted = format!(
                "{APP_NAME}_{BUNDLE}_{framework}_{}_{latest}{}",
                arch.as_str(),
                extension.as_str()
            );
            names.iter().copied().find(|name| name.contains(&wanted))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::parse_releases;

    const ARCHES: [ArchToken; 3] = [Arch::X64, Arch::X86, Arch::Arm64];
    const RELEASE: &str = "26.12.3.1";

    fn permutations(items: &[String]) -> Vec<Vec<String>> {
        if items.len() <= 1 {
            return vec![items.to_vec()];
        }
        let mut all = Vec::new();
        for index in 0..items.len() {
            let mut rest = items.to_vec();
            let head = rest.remove(index);
            for mut tail in permutations(&rest) {
                tail.insert(0, head.clone());
                all.push(tail);
            }
        }
        all
    }

    #[test]
    fn the_csharp_rule_picks_the_rust_installer_and_never_the_sig() {
        let latest = parse_tag(&format!("v{RELEASE}")).expect("a four-part tag");
        for arch in ARCHES {
            let assets = vec![
                installer_name(arch, RELEASE, Extension::Executable),
                installer_name(arch, RELEASE, Extension::Compressed),
                signature_name(arch, RELEASE),
            ];
            let orders = permutations(&assets);
            assert_eq!(orders.len(), 6);
            for order in orders {
                let names: Vec<&str> = order.iter().map(String::as_str).collect();
                for extension in [Extension::Executable, Extension::Compressed] {
                    let picked = csharp_pick(&names, arch, latest, extension);
                    assert_eq!(picked, Some(installer_name(arch, RELEASE, extension).as_str()));
                    assert!(!picked.is_some_and(|name| name.ends_with(".sig")));
                }
            }
            // The other architectures' packages in the same release never match.
            let all: Vec<String> = ARCHES
                .iter()
                .flat_map(|other| {
                    [
                        installer_name(*other, RELEASE, Extension::Executable),
                        signature_name(*other, RELEASE),
                    ]
                })
                .collect();
            let names: Vec<&str> = all.iter().map(String::as_str).collect();
            assert_eq!(
                csharp_pick(&names, arch, latest, Extension::Executable),
                Some(installer_name(arch, RELEASE, Extension::Executable).as_str())
            );
        }
        // The framework tokens: .NET_11.0 wins over the fallback, the fallback is used when it is absent.
        let net11 = format!("Sucrose_Bundle_.NET_11.0_x64_{RELEASE}.exe");
        let fallback = installer_name(Arch::X64, RELEASE, Extension::Executable);
        assert_eq!(
            csharp_pick(
                &[fallback.as_str(), net11.as_str()],
                Arch::X64,
                latest,
                Extension::Executable
            ),
            Some(net11.as_str())
        );
        assert_eq!(
            csharp_pick(&[fallback.as_str()], Arch::X64, latest, Extension::Executable),
            Some(fallback.as_str())
        );
        // A signature never names an installer, whatever the release.
        assert_eq!(
            csharp_pick(
                &[signature_name(Arch::X64, RELEASE).as_str()],
                Arch::X64,
                latest,
                Extension::Executable
            ),
            None
        );
    }

    #[test]
    fn the_live_release_list_still_gives_the_csharp_assets_to_the_csharp_rule() {
        let list = parse_releases(include_bytes!("../tests/fixtures/release.json")).expect("the fixture parses");
        assert!(list.len() >= 2);
        for release in &list {
            let latest = csharp_clear(&release.tag).expect("a live tag is a version");
            let names: Vec<&str> = release.assets.iter().map(|asset| asset.name.as_str()).collect();
            for arch in ARCHES {
                for extension in [Extension::Executable, Extension::Compressed] {
                    let expected = installer_name(arch, &latest.to_string(), extension);
                    assert_eq!(csharp_pick(&names, arch, latest, extension), Some(expected.as_str()));
                }
            }
            assert!(
                names.iter().all(|name| !name.ends_with(".sig")),
                "the live list holds no signature yet"
            );
        }
    }

    #[test]
    fn a_tag_needs_four_numeric_parts_and_no_digits_in_a_suffix() {
        assert_eq!(parse_tag("v26.12.3.1"), Some(LegacyVersion::new(26, 12, 3, 1)));
        for refused in [
            "v26.12.3",
            "v26.12.3.1-rc1",
            "26.12.3.1",
            "v26.12.3.1.5",
            "v26..3.1",
            "v26.12.3.",
            "vx.1.2.3",
            "",
        ] {
            assert_eq!(parse_tag(refused), None, "{refused}");
        }
        // What the C# rule would have made of the refused suffix: a different version.
        assert_eq!(csharp_clear("v26.12.3.1-rc1"), Some(LegacyVersion::new(26, 12, 3, 11)));
        assert_eq!(csharp_clear("v26.12.3.1"), Some(LegacyVersion::new(26, 12, 3, 1)));
        assert_eq!(csharp_clear("v26.12.3-rc1"), Some(LegacyVersion::new(26, 12, 31, -1)));
        assert_eq!(csharp_clear("v26.12.3.1.5"), None);
        assert_eq!(csharp_clear("none"), None);
    }

    #[test]
    fn the_version_of_this_build_has_four_parts() {
        let version = sucrose_core::version::app_version();
        let text = release_text(version).expect("the build version has four parts");
        assert_eq!(text.split('.').count(), 4);
        assert_eq!(tag_of(version), Some(format!("v{text}")));
        assert_eq!(parse_tag(&format!("v{text}")), Some(version));
        assert_eq!(release_text(LegacyVersion::new(26, 12, 3, -1)), None);
        assert_eq!(tag_of(LegacyVersion::new(26, 12, -1, -1)), None);
    }

    #[test]
    fn the_names_are_the_legacy_ones() {
        assert_eq!(
            installer_name(Arch::Arm64, RELEASE, Extension::Compressed),
            "Sucrose_Bundle_.NET_Framework_4.8_ARM64_26.12.3.1.7z"
        );
        assert_eq!(signature_name(Arch::X86, RELEASE), "Sucrose_Bundle_x86_26.12.3.1.sig");
        assert_eq!(arch_of_target("x86_64"), Some(Arch::X64));
        assert_eq!(arch_of_target("x86"), Some(Arch::X86));
        assert_eq!(arch_of_target("aarch64"), Some(Arch::Arm64));
        assert_eq!(arch_of_target("riscv64"), None);
    }
}

//! The legacy prerequisite thresholds and how a found version is compared with them (D-15, ENG-06). Pure text
//! comparison, the same on every OS: reading the registry or asking a runtime for its version is the platform's job.

use std::cmp::Ordering;

use sucrose_platform::Arch;

/// The oldest Visual C++ Redistributable CEF accepts, as the legacy app required (`engines.md` §9).
pub const VC_REDIST_MIN: &str = "14.40.33816.0";

/// The command line of the Visual C++ Redistributable installer: no questions, Microsoft's own progress window, no restart.
/// The service's prerequisite dialog and the setup run it the same way.
pub const VC_REDIST_ARGS: &str = "/install /passive /norestart";

/// Exit codes of a Microsoft installer that are not a failure: success, "another version is already installed"
/// (ERROR_PRODUCT_VERSION) and "success, restart needed" (ERROR_SUCCESS_REBOOT_REQUIRED). Whether the prerequisite is
/// there now is decided by looking again.
pub const ACCEPTED_EXIT_CODES: [i32; 3] = [0, 1638, 3010];

/// The official Microsoft download of the Visual C++ Redistributable for `arch` (the short link the C# app uses); `None`
/// for a processor without one.
#[must_use]
pub fn vc_redist_url(arch: Arch) -> Option<String> {
    let suffix = match arch {
        Arch::X86 => "x86",
        Arch::X64 => "x64",
        Arch::Arm64 => "arm64",
        Arch::Other => return None,
    };
    Some(format!("https://aka.ms/vc14/vc_redist.{suffix}.exe"))
}

/// The WebView2 Runtime has to be newer than this (legacy threshold, `engines.md` §9).
pub const WEBVIEW2_FLOOR: &str = "131.0.2903.70";

/// The numeric components of a version: a leading `v` (the registry's spelling) is ignored and every component has
/// to be digits, otherwise the text is not a version.
fn components(version: &str) -> Option<Vec<u64>> {
    let text = version.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    text.split('.')
        .map(|part| {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            part.parse::<u64>().ok()
        })
        .collect()
}

/// How `found` compares with `other`, component by component with missing components counting as 0; `None` when
/// either is not a version.
fn compare(found: &str, other: &str) -> Option<Ordering> {
    let (found, other) = (components(found)?, components(other)?);
    for index in 0..found.len().max(other.len()) {
        let left = found.get(index).copied().unwrap_or(0);
        let right = other.get(index).copied().unwrap_or(0);
        match left.cmp(&right) {
            Ordering::Equal => {}
            decided => return Some(decided),
        }
    }
    Some(Ordering::Equal)
}

/// Whether `found` is `needed` or newer. Text that is not a version is never enough.
pub fn version_at_least(found: &str, needed: &str) -> bool {
    matches!(compare(found, needed), Some(Ordering::Equal | Ordering::Greater))
}

/// Whether `found` is newer than `floor` (equal does not count). Text that is not a version is never newer.
pub fn version_newer_than(found: &str, floor: &str) -> bool {
    compare(found, floor) == Some(Ordering::Greater)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_least_accepts_the_threshold_itself_and_anything_newer() {
        assert!(version_at_least("14.40.33816.0", VC_REDIST_MIN));
        assert!(version_at_least("14.44.35211.0", VC_REDIST_MIN));
        assert!(version_at_least("15.0.0.0", VC_REDIST_MIN));
    }

    #[test]
    fn at_least_refuses_anything_older_component_by_component() {
        assert!(!version_at_least("14.40.33815.9", VC_REDIST_MIN));
        assert!(!version_at_least("14.39.99999.0", VC_REDIST_MIN));
        assert!(!version_at_least("13.99.99999.99", VC_REDIST_MIN));
    }

    #[test]
    fn the_registry_spelling_with_a_leading_v_and_padded_zeros_counts() {
        assert!(version_at_least("v14.44.35211.0", VC_REDIST_MIN));
        assert!(version_at_least("v14.44.35211.00", VC_REDIST_MIN));
        assert!(version_at_least("V14.40.33816.00", VC_REDIST_MIN));
    }

    #[test]
    fn missing_components_count_as_zero() {
        assert!(version_at_least("14.40.33816", VC_REDIST_MIN));
        assert!(!version_at_least("14.40", VC_REDIST_MIN));
        assert!(version_at_least("14.41", VC_REDIST_MIN));
    }

    #[test]
    fn text_that_is_not_a_version_is_never_at_least_anything() {
        assert!(!version_at_least("garbage", VC_REDIST_MIN));
        assert!(!version_at_least("", VC_REDIST_MIN));
        assert!(!version_at_least("14.x.1", VC_REDIST_MIN));
        assert!(!version_at_least("99999999999999999999999.0", VC_REDIST_MIN));
        assert!(!version_at_least("14.40.33816.0", "garbage"));
        assert!(!version_newer_than("garbage", WEBVIEW2_FLOOR));
    }

    #[test]
    fn newer_than_excludes_the_floor_itself() {
        assert!(!version_newer_than("131.0.2903.70", WEBVIEW2_FLOOR));
        assert!(version_newer_than("131.0.2903.71", WEBVIEW2_FLOOR));
        assert!(version_newer_than("158.0.4370.33", WEBVIEW2_FLOOR));
        assert!(!version_newer_than("131.0.2903.69", WEBVIEW2_FLOOR));
        assert!(!version_newer_than("130.9.9999.99", WEBVIEW2_FLOOR));
    }

    #[test]
    fn the_vc_address_and_the_accepted_codes_are_the_service_ones() {
        assert_eq!(
            vc_redist_url(Arch::X86).as_deref(),
            Some("https://aka.ms/vc14/vc_redist.x86.exe")
        );
        assert_eq!(
            vc_redist_url(Arch::X64).as_deref(),
            Some("https://aka.ms/vc14/vc_redist.x64.exe")
        );
        assert_eq!(
            vc_redist_url(Arch::Arm64).as_deref(),
            Some("https://aka.ms/vc14/vc_redist.arm64.exe")
        );
        assert_eq!(
            vc_redist_url(Arch::Other),
            None,
            "a processor without a runtime has no address"
        );
        assert_eq!(VC_REDIST_ARGS, "/install /passive /norestart");
        assert_eq!(ACCEPTED_EXIT_CODES, [0, 1638, 3010]);
    }

    #[test]
    fn the_thresholds_are_the_legacy_ones() {
        assert_eq!(VC_REDIST_MIN, "14.40.33816.0");
        assert_eq!(WEBVIEW2_FLOOR, "131.0.2903.70");
    }
}

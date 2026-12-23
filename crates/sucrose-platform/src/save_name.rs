//! The name of a file chosen in the OS's save dialog: the legacy filter form `Text|*.ext|Text|*.ext` read into its
//! extensions, and the first of them put on a name that has none of them. Pure: compiled and tested on every OS; macOS uses
//! it (Windows' dialog does this itself).

use std::path::PathBuf;

/// The extensions `filter` names, in its order and each once, in lower case. `*.*` and any other pattern that is no plain
/// extension name none.
pub(crate) fn filter_extensions(filter: &str) -> Vec<String> {
    let parts: Vec<&str> = filter.split('|').collect();
    let mut extensions: Vec<String> = Vec::new();
    for [_, patterns] in parts.as_chunks::<2>().0 {
        for pattern in patterns.split(';') {
            let Some(extension) = pattern.trim().strip_prefix("*.") else {
                continue;
            };
            let extension = extension.to_lowercase();
            if !extension.is_empty() && !extension.contains(['*', '?']) && !extensions.contains(&extension) {
                extensions.push(extension);
            }
        }
    }
    extensions
}

/// `path` with the first extension of `filter` added when its name ends in none of them (letter case aside).
pub(crate) fn with_filter_extension(path: PathBuf, filter: &str) -> PathBuf {
    let extensions = filter_extensions(filter);
    let Some(first) = extensions.first() else {
        return path;
    };
    let Some(name) = path.file_name() else {
        return path;
    };
    let name = name.to_string_lossy().to_lowercase();
    if extensions
        .iter()
        .any(|extension| name.ends_with(&format!(".{extension}")))
    {
        return path;
    }
    let mut named = path.into_os_string();
    named.push(".");
    named.push(first);
    PathBuf::from(named)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZIP: &str = "Zip Files|*.zip";

    #[test]
    fn the_extensions_of_a_legacy_filter_are_read() {
        assert_eq!(filter_extensions(ZIP), ["zip"]);
        assert_eq!(filter_extensions("Zip|*.zip|Text|*.txt"), ["zip", "txt"]);
        assert_eq!(filter_extensions("Images|*.JPG;*.png|Again|*.jpg"), ["jpg", "png"]);
        // A trailing name without a pattern is ignored, as is a filter with no pair at all.
        assert_eq!(filter_extensions("Zip|*.zip|Text"), ["zip"]);
        assert!(filter_extensions("Zip").is_empty());
        assert!(filter_extensions("").is_empty());
    }

    #[test]
    fn a_name_without_the_extension_gets_the_first_one() {
        let named = |path: &str, filter: &str| with_filter_extension(PathBuf::from(path), filter);

        assert_eq!(named("/a/log", ZIP), PathBuf::from("/a/log.zip"));
        assert_eq!(named("/a/log.txt", ZIP), PathBuf::from("/a/log.txt.zip"));
        assert_eq!(named("/a/logzip", ZIP), PathBuf::from("/a/logzip.zip"));
        assert_eq!(named("/a.zip/log", ZIP), PathBuf::from("/a.zip/log.zip"));
        assert_eq!(named("/a/log", "Text|*.txt|Zip|*.zip"), PathBuf::from("/a/log.txt"));
    }

    #[test]
    fn a_name_with_an_allowed_extension_stays_as_it_is() {
        for (path, filter) in [
            ("/a/log.zip", ZIP),
            ("/a/log.ZIP", ZIP),
            ("/a/log.txt", "Zip|*.zip|Text|*.txt"),
        ] {
            assert_eq!(
                with_filter_extension(PathBuf::from(path), filter),
                PathBuf::from(path),
                "{filter}"
            );
        }
    }

    #[test]
    fn a_filter_for_every_file_adds_nothing() {
        for filter in ["All Files (*.*)|*.*", "All|*", ""] {
            assert!(filter_extensions(filter).is_empty(), "{filter}");
            assert_eq!(
                with_filter_extension(PathBuf::from("/a/log"), filter),
                PathBuf::from("/a/log"),
                "{filter}"
            );
        }
    }
}

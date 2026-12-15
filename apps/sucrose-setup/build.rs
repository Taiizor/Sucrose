//! Rebuilds the setup when a locale file or the privacy policy changes: rust-i18n embeds the files of `locales/` at compile
//! time but tells cargo about none of them, and the consent page embeds `.github/PRIVACY_POLICY.md` with `include_str!`.

fn main() {
    // Cargo scans a folder recursively, so an added, edited or removed file counts.
    println!("cargo::rerun-if-changed=locales");
    println!("cargo::rerun-if-changed=../../.github/PRIVACY_POLICY.md");
}

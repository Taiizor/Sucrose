//! Rebuilds the Portal when a locale file changes: rust-i18n embeds the files of `locales/` at compile time but tells
//! cargo about none of them, so an added or edited file would leave the old texts in the binary.

fn main() {
    // Cargo scans a folder recursively, so an added, edited or removed file counts.
    println!("cargo::rerun-if-changed=locales");
}

//! Loads the libVLC that `cargo xtask fetch-engines --engine libvlc` extracted under `target/engines/vlc` (ignored by
//! default, so CI needs no libVLC).
#![cfg(windows)]

use std::path::PathBuf;

use sucrose_engine_vlc::loader;

/// `<target>/engines/vlc/<arch>/dist/libvlc.dll`, where `fetch-engines` leaves the verified files.
fn fetched_dll() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            root.ancestors()
                .nth(2)
                .expect("crate sits two folders below the workspace root")
                .join("target")
        },
        PathBuf::from,
    );
    let arch = match std::env::consts::ARCH {
        "x86" => "i686",
        other => other,
    };
    target
        .join("engines")
        .join("vlc")
        .join(arch)
        .join("dist")
        .join("libvlc.dll")
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc"]
fn loads_the_fetched_libvlc_by_absolute_path_and_reports_a_3_x_version() {
    let path = fetched_dll();
    let vlc = loader::load(&path).unwrap_or_else(|error| panic!("{error} ({})", error.hint()));
    assert_eq!(vlc.path, path);
    assert!(
        vlc.version.starts_with("3.0.24"),
        "the pinned build is 3.0.24, got {}",
        vlc.version
    );
}

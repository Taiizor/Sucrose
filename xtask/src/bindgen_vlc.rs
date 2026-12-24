//! `cargo xtask bindgen-vlc`: regenerate `crates/sucrose-engine-vlc/src/sys.rs` from the pinned libVLC headers.
//!
//! The generated file is committed, so CI and normal builds need no libclang (D-013). Only this task, built with
//! the `bindgen` cargo feature, uses it.

use std::process::ExitCode;

/// `cargo xtask bindgen-vlc [--header <path>]`; defaults to the `vlc.h` that `fetch-engines --engine libvlc` extracted
/// for x86_64.
pub fn run(args: &[String]) -> ExitCode {
    match generate(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("failed: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "bindgen"))]
fn generate(_args: &[String]) -> Result<(), String> {
    Err("rebuild with: cargo run -p xtask --features bindgen -- bindgen-vlc".to_owned())
}

/// Functions the engine crate may call; everything else in the headers stays out of the bindings. The player's own
/// mute call is deliberately absent: every silence is a volume or an audio track, never a session mute (D-045).
#[cfg(feature = "bindgen")]
const FUNCTIONS: &[&str] = &[
    "libvlc_new",
    "libvlc_release",
    "libvlc_get_version",
    "libvlc_errmsg",
    "libvlc_media_new_path",
    "libvlc_media_add_option",
    "libvlc_media_release",
    "libvlc_media_tracks_get",
    "libvlc_media_tracks_release",
    "libvlc_media_player_new",
    "libvlc_media_player_release",
    "libvlc_media_player_set_media",
    "libvlc_media_player_set_hwnd",
    "libvlc_media_player_set_nsobject",
    "libvlc_media_player_play",
    "libvlc_media_player_stop",
    "libvlc_media_player_set_pause",
    "libvlc_media_player_get_state",
    "libvlc_media_player_get_time",
    "libvlc_media_player_set_time",
    "libvlc_media_player_get_length",
    "libvlc_media_player_set_rate",
    "libvlc_media_player_get_rate",
    "libvlc_media_player_event_manager",
    "libvlc_event_attach",
    "libvlc_event_detach",
    "libvlc_audio_set_volume",
    "libvlc_audio_get_volume",
    "libvlc_audio_set_track",
    "libvlc_audio_get_track",
    "libvlc_audio_get_track_description",
    "libvlc_track_description_list_release",
    "libvlc_video_set_aspect_ratio",
    "libvlc_video_set_crop_geometry",
    "libvlc_video_set_scale",
    "libvlc_video_set_adjust_int",
    "libvlc_video_set_adjust_float",
    "libvlc_video_get_adjust_int",
    "libvlc_video_get_adjust_float",
    "libvlc_audio_output_set",
    "libvlc_media_player_is_playing",
    "libvlc_video_set_key_input",
    "libvlc_video_set_mouse_input",
    "libvlc_video_get_size",
];

/// Types (and the constants of the enums among them) the engine crate reads.
#[cfg(feature = "bindgen")]
const TYPES: &[&str] = &[
    "libvlc_instance_t",
    "libvlc_media_t",
    "libvlc_media_player_t",
    "libvlc_event_manager_t",
    "libvlc_event_t",
    "libvlc_event_e",
    "libvlc_callback_t",
    "libvlc_state_t",
    "libvlc_video_adjust_option_t",
    "libvlc_media_track_t",
    "libvlc_track_type_t",
    "libvlc_track_description_t",
];

/// `libvlc.h` includes `<stdio.h>` for `FILE` only, `libvlc_media.h` includes `<basetsd.h>` for `SSIZE_T` (an unbound
/// read callback), and `-ffreestanding` has no C library or Windows SDK. This writes the declarations they need into a
/// folder under `target/` that goes on the include path, so the run needs neither a C library nor a Windows SDK.
#[cfg(feature = "bindgen")]
fn stub_headers() -> Result<std::path::PathBuf, String> {
    let folder = crate::target_dir().join("engines").join("vlc").join("bindgen-stubs");
    std::fs::create_dir_all(&folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let stubs = [
        (
            "stdio.h",
            "#ifndef SUCROSE_STUB_STDIO_H\n#define SUCROSE_STUB_STDIO_H\n#include <stddef.h>\n#include <stdarg.h>\ntypedef struct _iobuf FILE;\n#endif\n",
        ),
        (
            "basetsd.h",
            "#ifndef SUCROSE_STUB_BASETSD_H\n#define SUCROSE_STUB_BASETSD_H\ntypedef long long SSIZE_T;\n#endif\n",
        ),
    ];
    for (name, text) in stubs {
        let path = folder.join(name);
        std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(folder)
}

#[cfg(feature = "bindgen")]
fn generate(args: &[String]) -> Result<(), String> {
    use std::path::PathBuf;

    let header = match args {
        [] => crate::target_dir()
            .join("engines")
            .join("vlc")
            .join("x86_64")
            .join("dist")
            .join("sdk")
            .join("include")
            .join("vlc")
            .join("vlc.h"),
        [flag, path] if flag == "--header" => PathBuf::from(path),
        _ => return Err("usage: cargo xtask bindgen-vlc [--header <path>]".to_owned()),
    };
    if !header.is_file() {
        return Err(format!(
            "{} not found; run cargo xtask fetch-engines --engine libvlc first",
            header.display()
        ));
    }
    // The headers include each other as <vlc/...>: the folder two levels up is the include root.
    let include_root = header
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or_else(|| format!("{} has no include folder", header.display()))?;
    let provenance = crate::fetch_engines::pin_summary("libvlc", "x86_64")?;
    let stubs = stub_headers()?;

    let mut builder = bindgen::Builder::default()
        .header(header.to_string_lossy())
        // The pinned DLL is a Windows build; -ffreestanding keeps clang from wanting a system C library.
        .clang_args([
            "--target=x86_64-pc-windows-msvc".to_owned(),
            "-ffreestanding".to_owned(),
            format!("-I{}", include_root.display()),
            format!("-I{}", stubs.display()),
        ])
        .dynamic_library_name("Vlc")
        .dynamic_link_require_all(true)
        // x86_64 layout asserts would fail to compile for the i686 build.
        .layout_tests(false)
        // Edition 2024 denies unsafe_op_in_unsafe_fn; the generated wrappers must carry their own unsafe blocks.
        .wrap_unsafe_ops(true)
        // The C doc comments hold indented example code that rustdoc would run as Rust doctests; the headers are the reference.
        .generate_comments(false)
        .disable_header_comment();
    for function in FUNCTIONS {
        builder = builder.allowlist_function(function);
    }
    for ty in TYPES {
        builder = builder.allowlist_type(ty);
    }
    let bindings = builder.generate().map_err(|e| format!("bindgen failed: {e}"))?;

    let text = format!(
        "// Generated by `cargo xtask bindgen-vlc` from the headers of {provenance}.\n\
         // Do not edit by hand; change xtask/src/bindgen_vlc.rs and regenerate.\n\n{bindings}"
    );
    let destination = crate::workspace_root()
        .join("crates")
        .join("sucrose-engine-vlc")
        .join("src")
        .join("sys.rs");
    if let Some(folder) = destination.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    std::fs::write(&destination, text).map_err(|e| format!("cannot write {}: {e}", destination.display()))?;
    println!("wrote {}", destination.display());
    Ok(())
}

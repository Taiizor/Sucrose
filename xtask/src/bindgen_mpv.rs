//! `cargo xtask bindgen-mpv`: regenerate `crates/sucrose-engine-mpv/src/sys.rs` from the pinned `client.h`,
//! `render.h` and `render_gl.h`.
//!
//! The generated file is committed, so CI and normal builds need no libclang (D-013). Only this task, built with
//! the `bindgen` cargo feature, uses it.

use std::process::ExitCode;

/// `cargo xtask bindgen-mpv [--header <client.h>]`; defaults to the headers that `fetch-engines` extracted for
/// x86_64. `render.h` and `render_gl.h` are read from the folder of `client.h`.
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
    Err("rebuild with: cargo run -p xtask --features bindgen -- bindgen-mpv".to_owned())
}

/// Functions the engine crate may call; everything else in the headers stays out of the bindings. The render API
/// (`mpv_render_*`) is for the macOS player (06-07), where mpv cannot take a window; its types are target-neutral, so
/// bindings generated for the Windows target serve macOS too.
#[cfg(feature = "bindgen")]
const FUNCTIONS: &[&str] = &[
    "mpv_client_api_version",
    "mpv_error_string",
    "mpv_free",
    "mpv_create",
    "mpv_initialize",
    "mpv_terminate_destroy",
    "mpv_set_option_string",
    "mpv_set_property",
    "mpv_set_property_string",
    "mpv_get_property",
    "mpv_get_property_string",
    "mpv_command",
    "mpv_observe_property",
    "mpv_wait_event",
    "mpv_wakeup",
    "mpv_set_wakeup_callback",
    "mpv_load_config_file",
    "mpv_request_log_messages",
    // render.h
    "mpv_render_context_create",
    "mpv_render_context_set_update_callback",
    "mpv_render_context_update",
    "mpv_render_context_render",
    "mpv_render_context_report_swap",
    "mpv_render_context_free",
];

/// Types (and the constants of the enums among them) the engine crate reads.
#[cfg(feature = "bindgen")]
const TYPES: &[&str] = &[
    "mpv_handle",
    "mpv_event",
    "mpv_event_id",
    "mpv_event_property",
    "mpv_event_end_file",
    "mpv_event_log_message",
    "mpv_format",
    "mpv_error",
    "mpv_end_file_reason",
    // render.h
    "mpv_render_context",
    "mpv_render_param",
    "mpv_render_param_type",
    "mpv_render_update_flag",
    // render_gl.h
    "mpv_opengl_fbo",
    "mpv_opengl_init_params",
];

/// String constants of `render.h` that name the render API to use (`MPV_RENDER_PARAM_API_TYPE`).
#[cfg(feature = "bindgen")]
const VARIABLES: &[&str] = &["MPV_RENDER_API_TYPE_OPENGL", "MPV_RENDER_API_TYPE_SW"];

/// The headers the bindings come from, in include order; all sit in one folder.
#[cfg(feature = "bindgen")]
const HEADERS: &[&str] = &["client.h", "render.h", "render_gl.h"];

#[cfg(feature = "bindgen")]
fn generate(args: &[String]) -> Result<(), String> {
    use std::path::PathBuf;

    let header = match args {
        [] => crate::target_dir()
            .join("engines")
            .join("x86_64")
            .join("include")
            .join("mpv")
            .join("client.h"),
        [flag, path] if flag == "--header" => PathBuf::from(path),
        _ => return Err("usage: cargo xtask bindgen-mpv [--header <path>]".to_owned()),
    };
    let folder = match header.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let mut headers = vec![header];
    headers.extend(HEADERS[1..].iter().map(|name| folder.join(name)));
    if let Some(missing) = headers.iter().find(|header| !header.is_file()) {
        return Err(format!(
            "{} not found; run cargo xtask fetch-engines first",
            missing.display()
        ));
    }
    let provenance = crate::fetch_engines::pin_summary("libmpv", "x86_64")?;

    let mut builder = bindgen::Builder::default()
        // The pinned DLL is a Windows build; -ffreestanding keeps clang from wanting a system C library.
        .clang_args(["--target=x86_64-pc-windows-msvc", "-ffreestanding"])
        // render.h includes client.h by name.
        .clang_arg(format!("-I{}", folder.display()))
        .dynamic_library_name("Mpv")
        .dynamic_link_require_all(true)
        // x86_64 layout asserts would fail to compile for the i686 build.
        .layout_tests(false)
        // Edition 2024 denies unsafe_op_in_unsafe_fn; the generated wrappers must carry their own unsafe blocks.
        .wrap_unsafe_ops(true)
        // The C doc comments hold indented example code that rustdoc would run as Rust doctests; client.h is the reference.
        .generate_comments(false)
        .disable_header_comment();
    for header in &headers {
        builder = builder.header(header.to_string_lossy());
    }
    for function in FUNCTIONS {
        builder = builder.allowlist_function(function);
    }
    for ty in TYPES {
        builder = builder.allowlist_type(ty);
    }
    for variable in VARIABLES {
        builder = builder.allowlist_var(variable);
    }
    let bindings = builder.generate().map_err(|e| format!("bindgen failed: {e}"))?;

    let text = format!(
        "// Generated by `cargo xtask bindgen-mpv` from client.h, render.h and render_gl.h of {provenance}.\n\
         // Do not edit by hand; change xtask/src/bindgen_mpv.rs and regenerate.\n\n{bindings}"
    );
    let destination = crate::workspace_root()
        .join("crates")
        .join("sucrose-engine-mpv")
        .join("src")
        .join("sys.rs");
    std::fs::write(&destination, text).map_err(|e| format!("cannot write {}: {e}", destination.display()))?;
    println!("wrote {}", destination.display());
    Ok(())
}

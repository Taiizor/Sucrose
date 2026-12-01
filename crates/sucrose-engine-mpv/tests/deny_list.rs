//! Sweeps every option of the pinned libmpv against the refused property names (04-84, T-04-110, WR-16): an alias of a
//! refused name and an option that expects a file path must be refused too. Ignored by default: it loads the libmpv that
//! `cargo xtask fetch-engines` placed under `target/engines`. It opens no window, plays nothing and reads no file.
#![cfg(windows)]
// The sweep talks to a raw libmpv handle, as the option check of tests/options.rs does.
#![allow(unsafe_code)]

use std::{
    ffi::{CStr, CString},
    path::PathBuf,
};

use sucrose_engine_mpv::{
    loader::{self, Mpv},
    properties::{REFUSED_PROPERTIES, is_refused},
    sys::mpv_handle,
};

/// `<target>/engines/<arch>/libmpv-2.dll`, where `fetch-engines` leaves the verified DLL.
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
    target.join("engines").join(arch).join("libmpv-2.dll")
}

/// The value of a property as mpv formats it, or None when it is unavailable.
fn property(mpv: &Mpv, handle: *mut mpv_handle, name: &str) -> Option<String> {
    let c_name = CString::new(name).ok()?;
    // SAFETY: the handle is valid and initialized; the name is NUL-terminated and outlives the call.
    let raw = unsafe { mpv.api.mpv_get_property_string(handle, c_name.as_ptr()) };
    if raw.is_null() {
        return None;
    }
    // SAFETY: a non-NULL result is a NUL-terminated string owned by the caller until mpv_free.
    let text = unsafe { CStr::from_ptr(raw) }.to_string_lossy().into_owned();
    // SAFETY: raw came from mpv_get_property_string and is freed exactly once, here.
    unsafe { mpv.api.mpv_free(raw.cast()) };
    Some(text)
}

/// MPV_ERROR_OPTION_NOT_FOUND: what libmpv answers to an option name it does not know.
const OPTION_NOT_FOUND: i32 = -5;

/// Whether libmpv rejects `name` as an unknown option, so a theme key of that name can set nothing. libmpv still lists
/// removed options (`script`, `sub-file`, `glsl-shader`, ...) in `options` but has no option-info for them. The name is
/// tried on a throw-away handle first (an empty value), and on the running handle only when that rejected it.
fn is_unknown_to_libmpv(mpv: &Mpv, handle: *mut mpv_handle, name: &str) -> bool {
    let (Ok(c_name), Ok(c_value)) = (CString::new(name), CString::new("")) else {
        return false;
    };
    // SAFETY: mpv_create has no preconditions; NULL is checked right below.
    let fresh = unsafe { mpv.api.mpv_create() };
    assert!(!fresh.is_null(), "mpv_create failed");
    // SAFETY: the handle is valid and not initialized; both strings are NUL-terminated and outlive the call.
    let option = unsafe { mpv.api.mpv_set_option_string(fresh, c_name.as_ptr(), c_value.as_ptr()) };
    // SAFETY: the handle is valid and never used again.
    unsafe { mpv.api.mpv_terminate_destroy(fresh) };
    if option != OPTION_NOT_FOUND {
        return false;
    }
    // SAFETY: the handle is valid and initialized; both strings are NUL-terminated and outlive the call.
    let property = unsafe {
        mpv.api
            .mpv_set_property_string(handle, c_name.as_ptr(), c_value.as_ptr())
    };
    property < 0
}

/// A handle with no window, no sound, no scripts, no config file and no file to play.
fn headless(mpv: &Mpv) -> *mut mpv_handle {
    // SAFETY: mpv_create has no preconditions; NULL is checked right below.
    let handle = unsafe { mpv.api.mpv_create() };
    assert!(!handle.is_null(), "mpv_create failed");
    for (name, value) in [
        ("config", "no"),
        ("load-scripts", "no"),
        ("terminal", "no"),
        ("vo", "null"),
        ("ao", "null"),
        ("idle", "yes"),
    ] {
        let c_name = CString::new(name).expect("no NUL");
        let c_value = CString::new(value).expect("no NUL");
        // SAFETY: the handle is valid and not initialized; both strings are NUL-terminated and outlive the call.
        let status = unsafe { mpv.api.mpv_set_option_string(handle, c_name.as_ptr(), c_value.as_ptr()) };
        assert!(status >= 0, "libmpv refused {name}={value}");
    }
    // SAFETY: the handle is valid and every option was set before the first initialize.
    let status = unsafe { mpv.api.mpv_initialize(handle) };
    assert!(status >= 0, "mpv_initialize failed with {status}");
    handle
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
#[allow(clippy::print_stderr)] // the counts are the test's report
fn no_alias_or_file_option_of_the_pinned_libmpv_escapes_the_list() {
    let path = fetched_dll();
    let mpv = loader::load(&path).unwrap_or_else(|error| panic!("{error} ({})", error.hint()));
    let handle = headless(&mpv);

    let options = property(&mpv, handle, "options").expect("libmpv lists its options");
    let names: Vec<&str> = options.split(',').filter(|name| !name.is_empty()).collect();

    let mut aliases = 0_usize;
    let mut file_options = 0_usize;
    let mut alias_escapes = Vec::new();
    let mut file_escapes = Vec::new();
    let mut removed = 0_usize;
    let mut unreadable = Vec::new();
    for name in &names {
        let (Some(resolved), Some(expects_file)) = (
            property(&mpv, handle, &format!("option-info/{name}/name")),
            property(&mpv, handle, &format!("option-info/{name}/expects-file")),
        ) else {
            if is_unknown_to_libmpv(&mpv, handle, name) {
                removed += 1;
            } else {
                unreadable.push((*name).to_owned());
            }
            continue;
        };
        if resolved != *name {
            aliases += 1;
        }
        if is_refused(&resolved) && !is_refused(name) {
            alias_escapes.push(format!("{name} (is {resolved})"));
        }
        if expects_file == "yes" {
            file_options += 1;
            if !is_refused(name) {
                file_escapes.push((*name).to_owned());
            }
        }
    }

    // A refused name spelled with a non-ASCII look-alike (a dotless i, U+0131) is no mpv option.
    let mut lookalikes = Vec::new();
    for name in REFUSED_PROPERTIES.iter().filter(|name| name.contains('i')) {
        let spelled = name.replace('i', "\u{131}");
        if property(&mpv, handle, &format!("option-info/{spelled}/name")).is_some() {
            lookalikes.push(spelled);
        }
    }

    // SAFETY: the handle is valid and never used again.
    unsafe { mpv.api.mpv_terminate_destroy(handle) };

    eprintln!(
        "checked options={} aliases={aliases} file_options={file_options} removed={removed}",
        names.len()
    );
    assert!(
        unreadable.is_empty(),
        "option-info cannot be read for an option libmpv accepts: {unreadable:?}"
    );
    assert!(names.len() >= 300, "read only {} option names", names.len());
    assert!(
        alias_escapes.is_empty(),
        "aliases of a refused name that escape the list: {alias_escapes:?}"
    );
    assert!(
        file_escapes.is_empty(),
        "options that expect a file and escape the list: {file_escapes:?}"
    );
    assert!(
        lookalikes.is_empty(),
        "libmpv accepts a non-ASCII spelling of: {lookalikes:?}"
    );
}

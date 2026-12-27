//! Project automation: `cargo xtask <task>` (D-014). Runs the same from PowerShell, WSL, macOS and Linux.

#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

mod app_bundle;
mod audio_probe;
mod bindgen_mpv;
mod bindgen_vlc;
mod engines_mac;
mod fetch_engines;
mod localize;
mod lockscreen;
mod lockscreen_spike;
mod measure;
mod media;
mod media_adapter;
mod mirror_libmpv;
mod package;
mod pe_imports;
mod sandbox;
mod serve_update;
mod synth_library;
mod update_keys;

const USAGE: &str = "usage: cargo xtask <task>

tasks:
  app-bundle     build the development Sucrose.app from already built programs and the placed libmpv set, signed ad hoc (--profile debug|release, --out <folder>, --sign adhoc|identity with SUCROSE_MAC_SIGN_IDENTITY; macOS only)
  audio-probe    read the audio sessions of the Sucrose process tree: level, peak, audible (read-only; --label, --duration-ms, --interval-ms, --out)
  bindgen-mpv    regenerate the libmpv bindings from client.h and render*.h (needs --features bindgen)
  bindgen-vlc    regenerate the libVLC bindings from the pinned vlc.h (needs --features bindgen; --header <path>)
  check-imports  list the imported libraries of Windows executables and fail on any outside KnownDLLs, ntdll and the API sets (<exe>...; Windows only; the elevated helper, D-054); --no-vc-runtime fails only on a Visual C++ runtime import (the setup)
  ci             run the checks CI runs: fmt, clippy, test (and check-imports on the elevated helper and the lock screen DLL on Windows)
  fetch-engines  download, verify and place pinned engine binaries (xtask/engines.toml; --engine libmpv|cef|libvlc|mediaremote-adapter|all, --os, --arch, --from, --print-sha256); mediaremote-adapter, the now playing reader, is built from its source on macOS
  lockscreen     the development client of the lock screen on the production helper: apply, remove (both raise the OS's UAC prompt; never run by a test or CI) and status (read only; Windows only)
  lockscreen-spike  package: build the DESK-10 lock screen spike (exp/LockScreen) with the static C runtime and write target/lockscreen-spike/package (DLL, spike.exe, runbook, test PNG, SHA256SUMS.txt); installs nothing
  localize       convert the legacy XAML strings of the 25 languages to the rust-i18n YAML of the Portal and the service (--lang <XX>|all, --target portal|service, --check; --review-check, --review-mark <xx>, --review-clear <xx>; --extract-branch-strings reads the lock screen texts of the pinned C# branch commit into xtask/data, opt-in, needs git)
  mirror-libmpv-macos
                 download the macOS libmpv dylib set from IINA and pack the three mirror archives (--out <dir>; refuses
                 another snapshot than the pinned one; uploads nothing; 06-CONTEXT D-39)
  media-fixtures write the animated GIF, APNG and WebP test fixtures (--out <dir>; default crates/sucrose-engine-gif/tests/fixtures)
  measure        sample RAM, CPU and GPU of the running wallpaper processes (--side rust|csharp|portal incl. the WebView2 process trees (roles webview2, webview, webview-subprocess), --row, --portal-summary, --portal-row, --portal-log; the log-split summary attributes the growth)
  package        build the release binaries of one Windows architecture and write its installer and .7z (--arch x86_64|i686|aarch64, --stage all|binaries|installer|archive, --binaries, --installer, --version <YY.M.D.R>, --print-version, --sign-dev, --out; D-06, D-14)
  sandbox        write the Windows Sandbox trial folder: the .wsb, the payload (C# and Rust packages, update trial packages, tools) and the step files; opens nothing (--trial round-e --packages <dir>, --arch x64, --rebuild; --trial round-f-early --app <dir> --media <dir>; D-08)
  serve-update   serve the update trial's release list and files from a folder on 127.0.0.1 with Range (--root <dir>, --port <n>; the Sandbox trials, D-08)
  synth-library  write a synthetic library and prepared settings for UI runs (--out, --count, --seed, --force, --web-fixtures, --select, --engine <Type>=<EngineType>, --set <Section>.<Key>=<JSON value>)
  update-keys    make the active and the backup update key pair in a folder outside the workspace and print the two public keys (--out <dir>, --embed writes them into sucrose-update's RELEASE_KEYS; D-12)
  verify-package check an installer: trailer, payload files, machine types, version resources, import tables of the helper and the lock screen DLL, signers, --require-signed for a release (<installer>; the last line is package ok <file name>)
  update-sign    write the .sig file of a release (--release <YY.M.D.R>, --arch x64|x86|ARM64, <asset>...; the key file comes from SUCROSE_UPDATE_KEY, or --test-key uses the committed test key)
  update-verify  check a .sig file and its assets against the embedded release keys (<sig> <asset>...; --test-keys uses the committed test pair instead)
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("app-bundle") => app_bundle::run(&args[2..]),
        Some("audio-probe") => audio_probe::run(&args[2..]),
        Some("bindgen-mpv") => bindgen_mpv::run(&args[2..]),
        Some("bindgen-vlc") => bindgen_vlc::run(&args[2..]),
        Some("check-imports") => pe_imports::run(&args[2..]),
        Some("ci") => ci(),
        Some("fetch-engines") => fetch_engines::run(&args[2..]),
        Some("localize") => localize::run(&args[2..]),
        Some("lockscreen") => lockscreen::run(&args[2..]),
        Some("lockscreen-spike") => lockscreen_spike::run(&args[2..]),
        Some("measure") => measure::run(&args[2..]),
        Some("media-fixtures") => media::run(&args[2..]),
        Some("mirror-libmpv-macos") => mirror_libmpv::run(&args[2..]),
        Some("package") => package::run(&args[2..]),
        Some("sandbox") => sandbox::run(&args[2..]),
        Some("serve-update") => serve_update::run(&args[2..]),
        Some("synth-library") => synth_library::run(&args[2..]),
        Some("verify-package") => package::run_verify(&args[2..]),
        Some("update-keys") => update_keys::run_keys(&args[2..]),
        Some("update-sign") => update_keys::run_sign(&args[2..]),
        Some("update-verify") => update_keys::run_verify(&args[2..]),
        _ => {
            eprint!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the same checks as `.github/workflows/rust.yml`, stopping at the first failure.
fn ci() -> ExitCode {
    // Every build reads CEF from CEF_PATH (.cargo/config.toml); without the dist cef-dll-sys would download CEF itself.
    if !fetch_engines::cef_fetched(&target_dir()) {
        eprintln!("CEF is not fetched: run cargo xtask fetch-engines --engine cef");
        return ExitCode::FAILURE;
    }
    let steps: [&[&str]; 3] = [
        &["fmt", "--all", "--check"],
        &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        &["test", "--workspace"],
    ];
    for args in steps {
        println!("$ cargo {}", args.join(" "));
        let passed = Command::new(cargo())
            .args(args)
            .status()
            .is_ok_and(|status| status.success());
        if !passed {
            eprintln!("failed: cargo {}", args.join(" "));
            return ExitCode::FAILURE;
        }
    }
    // D-054: the elevated helper loads nothing from the user-writable App folder. `cargo test` builds its test harness, not
    // the executable, so it is built here; the import table is only a Windows image's.
    if cfg!(windows) {
        println!("$ cargo build -p sucrose-elevate");
        let built = Command::new(cargo())
            .args(["build", "-p", "sucrose-elevate"])
            .status()
            .is_ok_and(|status| status.success());
        if !built {
            eprintln!("failed: cargo build -p sucrose-elevate");
            return ExitCode::FAILURE;
        }
        let helper = target_dir().join("debug").join("sucrose-elevate.exe");
        println!("$ cargo xtask check-imports {}", helper.display());
        if pe_imports::run(&[helper.display().to_string()]) != ExitCode::SUCCESS {
            eprintln!("failed: check-imports");
            return ExitCode::FAILURE;
        }
        // The lock screen DLL is loaded by LogonUI as SYSTEM (D-054's rule): no Visual C++ runtime import, so nothing has to be
        // installed beside it.
        println!("$ cargo build -p sucrose-lockscreen");
        let built = Command::new(cargo())
            .args(["build", "-p", "sucrose-lockscreen"])
            .status()
            .is_ok_and(|status| status.success());
        if !built {
            eprintln!("failed: cargo build -p sucrose-lockscreen");
            return ExitCode::FAILURE;
        }
        let dll = target_dir().join("debug").join("sucrose_lockscreen.dll");
        println!("$ cargo xtask check-imports --no-vc-runtime {}", dll.display());
        if pe_imports::run(&["--no-vc-runtime".to_owned(), dll.display().to_string()]) != ExitCode::SUCCESS {
            eprintln!("failed: check-imports --no-vc-runtime");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// The workspace root, the parent of this crate.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Cargo's target folder: `CARGO_TARGET_DIR` when set, else `<root>/target`.
fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| workspace_root().join("target"), PathBuf::from)
}

/// The cargo that started xtask, so the pinned toolchain is used.
fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned())
}

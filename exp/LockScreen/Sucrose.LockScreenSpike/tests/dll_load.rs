//! Loads the built cdylib by its path, like LogonUI would, and talks to it through its COM exports.
//!
//! It calls no registration entry and writes nothing: only `LoadLibraryExW`, `DllGetClassObject`, `DllCanUnloadNow` and
//! the provider's read-only answers. The DLL is built by a nested `cargo build --lib` into the same target folder (the
//! test binary's profile folder), because `cargo test` links the rlib and does not produce the cdylib itself.

use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;

use sucrose_lockscreen_spike::SPIKE_CLSID;
use windows::Win32::Foundation::{FreeLibrary, S_FALSE, S_OK};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::Win32::UI::Shell::{CREDENTIAL_PROVIDER_NO_DEFAULT, ICredentialProvider};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, Interface, PCSTR};

/// Builds the cdylib next to the test binary and returns its path.
fn built_dll() -> PathBuf {
    let exe = std::env::current_exe().expect("the test executable path");
    let profile_dir = exe
        .parent()
        .and_then(|deps| deps.parent())
        .expect("the profile folder")
        .to_path_buf();
    let target_dir = profile_dir.parent().expect("the target folder").to_path_buf();
    let mut build = Command::new(env!("CARGO"));
    build
        .args(["build", "--lib", "--manifest-path"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    build.arg("--target-dir").arg(&target_dir);
    if profile_dir.file_name().is_some_and(|name| name == "release") {
        build.arg("--release");
    }
    let status = build.status().expect("cargo build --lib starts");
    assert!(status.success(), "cargo build --lib failed");
    let dll = profile_dir.join("sucrose_lockscreen_spike.dll");
    assert!(dll.is_file(), "{} was not built", dll.display());
    dll
}

#[test]
fn the_built_dll_loads_exports_its_entries_and_answers_as_a_no_tile_provider() {
    let dll = built_dll();
    let wide = HSTRING::from(dll.to_string_lossy().as_ref());
    // SAFETY: loads the DLL this test just built, by full path; every entry is called with its documented COM signature;
    // the module is freed at the end, after all interface pointers from it are dropped.
    unsafe {
        let module = LoadLibraryExW(&wide, None, LOAD_WITH_ALTERED_SEARCH_PATH).expect("the DLL loads");
        let entry = |name: &str| {
            let cname = std::ffi::CString::new(name).expect("a name");
            GetProcAddress(module, PCSTR(cname.as_ptr().cast()))
        };
        for name in [
            "DllGetClassObject",
            "DllCanUnloadNow",
            "DllRegisterServer",
            "DllUnregisterServer",
        ] {
            assert!(entry(name).is_some(), "{name} is not exported");
        }

        let can_unload: extern "system" fn() -> HRESULT =
            std::mem::transmute(entry("DllCanUnloadNow").expect("exported"));
        assert_eq!(can_unload(), S_FALSE, "the DLL stays resident");

        let get_class_object: extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(entry("DllGetClassObject").expect("exported"));
        let mut object: *mut c_void = std::ptr::null_mut();
        assert_eq!(get_class_object(&SPIKE_CLSID, &IClassFactory::IID, &mut object), S_OK);
        let factory = IClassFactory::from_raw(object);
        let provider: ICredentialProvider = factory.CreateInstance(None).expect("the provider");
        assert_eq!(provider.GetFieldDescriptorCount().expect("fields"), 0);
        let (mut count, mut default, mut auto) = (9u32, 9u32, BOOL(1));
        provider
            .GetCredentialCount(&mut count, &mut default, &mut auto)
            .expect("credentials");
        assert_eq!(
            (count, default, auto.as_bool()),
            (0, CREDENTIAL_PROVIDER_NO_DEFAULT, false)
        );
        // Outside LogonUI the scenario call must be harmless and start nothing.
        provider
            .SetUsageScenario(windows::Win32::UI::Shell::CREDENTIAL_PROVIDER_USAGE_SCENARIO(1), 0)
            .expect("scenario");
        drop(provider);
        drop(factory);
        let _ = FreeLibrary(module);
    }
}

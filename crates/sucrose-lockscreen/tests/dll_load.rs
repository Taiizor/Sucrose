//! Loads the built cdylib by its path, like LogonUI would, and talks to it through its COM exports.
//!
//! It loads the DLL into this test process only. It calls no registration entry (there is none) and writes nothing: only
//! `LoadLibraryExW`, `DllGetClassObject`, `DllCanUnloadNow` and the provider's read-only answers. The DLL is built by a
//! nested `cargo build --lib` into the same target folder (the test binary's profile folder), because `cargo test` links
//! the rlib and does not produce the cdylib itself.

#![cfg(windows)]
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;

use sucrose_core::lock_screen::{DLL_FILE, PROVIDER_CLSID, guid_u128};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, FreeLibrary, S_FALSE, S_OK};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::Win32::UI::Shell::{CREDENTIAL_PROVIDER_NO_DEFAULT, ICredentialProvider};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, Interface, PCSTR};

/// Builds the cdylib next to the test binary and returns its path.
fn built_dll() -> PathBuf {
    // The test binary sits somewhere under the profile folder (target/debug, in a deps or a build folder depending on the
    // cargo layout): the nearest ancestor named debug or release is the profile folder the cdylib is built into.
    let exe = std::env::current_exe().expect("the test executable path");
    let profile_dir = exe
        .ancestors()
        .find(|folder| {
            folder
                .file_name()
                .is_some_and(|name| name == "debug" || name == "release")
        })
        .expect("a debug or release folder above the test executable")
        .to_path_buf();
    let mut target_dir = profile_dir.parent().expect("the target folder").to_path_buf();
    let mut build = Command::new(env!("CARGO"));
    build
        .args(["build", "--lib", "--manifest-path"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    // A test built with `--target <triple>` (the i686 and aarch64 CI legs) sits under target/<triple>/<profile>: build the
    // cdylib for that same triple, or this process would load a DLL of the host's machine type (0x800700C1).
    let triple = target_dir
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| name.contains("-windows-"))
        .map(str::to_owned);
    if let Some(triple) = triple {
        build.arg("--target").arg(&triple);
        target_dir = target_dir
            .parent()
            .expect("the target folder above the triple")
            .to_path_buf();
    }
    build.arg("--target-dir").arg(&target_dir);
    if profile_dir.file_name().is_some_and(|name| name == "release") {
        build.arg("--release");
    }
    let status = build.status().expect("cargo build --lib starts");
    assert!(status.success(), "cargo build --lib failed");
    let dll = profile_dir.join(DLL_FILE);
    assert!(dll.is_file(), "{} was not built", dll.display());
    dll
}

fn clsid(text: &str) -> GUID {
    GUID::from_u128(guid_u128(text))
}

#[test]
fn the_built_dll_answers_for_its_own_clsid_only() {
    let dll = built_dll();
    let wide = HSTRING::from(dll.to_string_lossy().as_ref());
    // The foreign CLSIDs are assembled from parts, so that no line of this crate carries them whole.
    let spike = ["{5C5047F6", "977C", "449E", "9D72", "B73D5EB9B72F}"].join("-");
    let legacy = ["{7C4B13B8", "439D", "4F18", "A7F0", "18DCEE32A001}"].join("-");
    // SAFETY: loads the DLL this test just built, by full path; every entry is called with its documented COM signature;
    // the module is freed at the end, after all interface pointers from it are dropped.
    unsafe {
        let module = LoadLibraryExW(&wide, None, LOAD_WITH_ALTERED_SEARCH_PATH).expect("the DLL loads");
        let entry = |name: &str| {
            let cname = std::ffi::CString::new(name).expect("a name");
            GetProcAddress(module, PCSTR(cname.as_ptr().cast()))
        };
        for name in ["DllGetClassObject", "DllCanUnloadNow"] {
            assert!(entry(name).is_some(), "{name} is not exported");
        }
        for name in ["DllMain", "DllRegisterServer", "DllUnregisterServer"] {
            assert!(entry(name).is_none(), "{name} must not be exported");
        }

        let can_unload: extern "system" fn() -> HRESULT =
            std::mem::transmute(entry("DllCanUnloadNow").expect("exported"));
        assert_eq!(can_unload(), S_FALSE, "the DLL stays resident");

        let get_class_object: extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(entry("DllGetClassObject").expect("exported"));
        for foreign in [clsid(&spike), clsid(&legacy)] {
            let mut object: *mut c_void = std::ptr::null_mut();
            assert_eq!(
                get_class_object(&foreign, &IClassFactory::IID, &mut object),
                CLASS_E_CLASSNOTAVAILABLE
            );
            assert!(object.is_null());
        }

        let mut object: *mut c_void = std::ptr::null_mut();
        assert_eq!(
            get_class_object(&clsid(PROVIDER_CLSID), &IClassFactory::IID, &mut object),
            S_OK
        );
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

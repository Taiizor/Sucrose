//! Sucrose lock screen spike (DESK-10, D-16): a dummy credential provider that LogonUI loads.
//!
//! The provider has no tile (0 fields, 0 credentials, no default, no auto-logon); it exists so LogonUI loads this DLL.
//! The worker that swaps the lock screen images for synthetic frames starts from `SetUsageScenario` (never from
//! `DllMain`, so never under the loader lock), only inside `LogonUI.exe` and only while the config in the admin-only data
//! folder says enabled with a `valid_until` in the future (the 30-minute dead-man timer).
//!
//! This crate is an FFI crate in the sense of CLAUDE.md non-negotiable 5: it implements a COM credential provider and
//! calls WinRT XAML and Win32 hooks, which is the rule that lets it use `unsafe` (D-011, D-039); it sits outside the
//! workspace like `exp/GPUI`, which keeps it out of the product, not out of the rule: every unsafe block has a
//! `// SAFETY:` comment. Nothing in the product depends on it.
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper; modified: ported from C++/Windhawk to Rust
//! (the LogonUI host check and the crash guard around every entry point), D-19.
//!
//! Safety design (05-RESEARCH T7): every `extern "system"` entry runs inside `catch_unwind` and returns a benign value, the
//! DLL writes only its log under `%ProgramData%\Sucrose\LockScreenSpike\Logs` (a folder the installer created with an
//! admin-and-SYSTEM ACL; the DLL never creates folders), and it reads no theme medium at all (D-18 holds trivially).

#![warn(clippy::undocumented_unsafe_blocks)]

pub mod config;
pub mod hook;
pub mod paths;
pub mod registry;
#[allow(warnings, clippy::all, clippy::pedantic, unsafe_op_in_unsafe_fn)]
mod xaml;

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, HMODULE, S_FALSE,
    S_OK,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows::Win32::UI::Shell::{
    CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION, CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR, CREDENTIAL_PROVIDER_NO_DEFAULT,
    CREDENTIAL_PROVIDER_USAGE_SCENARIO, ICredentialProvider, ICredentialProvider_Impl, ICredentialProviderCredential,
    ICredentialProviderEvents,
};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, Result, implement};

/// The spike's CLSID in braced text form: the one spelling used for every registry key name. It is NEVER the legacy
/// provider's CLSID, and it is not the production CLSID of Round F (that choice stays open).
pub const SPIKE_CLSID_TEXT: &str = "{5C5047F6-977C-449E-9D72-B73D5EB9B72F}";

/// The spike's CLSID.
pub const SPIKE_CLSID: GUID = GUID::from_u128(0x5C5047F6977C449E9D72B73D5EB9B72F);

/// The display name of the provider.
pub const SPIKE_NAME: &str = "Sucrose Lock Screen Spike";

/// The host image the provider acts in; every other host (CredUI prompts also enumerate providers) stays inert.
const HOST_IMAGE: &str = "logonui.exe";

/// What `SetUsageScenario` decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Decision {
    /// Nothing decided yet.
    None = 0,
    /// The host is not `LogonUI.exe`: nothing starts.
    NotLogonUi = 1,
    /// LogonUI, but the config is missing, off, expired or too far in the future: nothing starts.
    Disarmed = 2,
    /// LogonUI and armed: the worker may start.
    Armed = 3,
}

impl Decision {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::NotLogonUi,
            2 => Self::Disarmed,
            3 => Self::Armed,
            _ => Self::None,
        }
    }
}

static LAST_DECISION: AtomicU8 = AtomicU8::new(0);

/// The decision of the last `SetUsageScenario` call in this process ([`Decision::None`] before the first).
#[must_use]
pub fn last_decision() -> Decision {
    Decision::from_u8(LAST_DECISION.load(Ordering::SeqCst))
}

/// True when `image_path` names `LogonUI.exe` (the file name without case, either slash).
#[must_use]
pub fn is_logonui_image(image_path: &str) -> bool {
    image_path
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case(HOST_IMAGE))
}

/// The pure decision: host first (the config is not even read outside LogonUI), then the switch.
#[must_use]
pub fn decide(image_path: &str, config: Option<&config::SpikeConfig>, now: u64) -> Decision {
    if !is_logonui_image(image_path) {
        Decision::NotLogonUi
    } else if config::is_armed(config, now) {
        Decision::Armed
    } else {
        Decision::Disarmed
    }
}

/// The path of the host process image.
fn host_image_path() -> String {
    let mut buffer = vec![0u16; 1024];
    // SAFETY: the buffer is valid for writes of its whole length; the call returns the number of units written.
    let length = unsafe { GetModuleFileNameW(None, &mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
}

/// The path of this DLL (the module that contains this function).
fn own_module_path() -> Result<PathBuf> {
    let mut module = HMODULE::default();
    // SAFETY: FROM_ADDRESS makes the second argument an address inside the module; UNCHANGED_REFCOUNT means no handle to
    // release; `module` is a valid out pointer.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(own_module_path as *const () as *const u16),
            &mut module,
        )?;
    }
    let mut buffer = vec![0u16; 2048];
    // SAFETY: the buffer is valid for writes of its whole length; the call returns the number of units written.
    let length = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(E_FAIL.into());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

/// The log of the spike: appended to `Logs\spike.log` only when the installer's folder exists. Never creates a folder,
/// never writes elsewhere, stops at 1 MiB (it never deletes anything).
pub fn log(message: &str) {
    static LOCK: Mutex<()> = Mutex::new(());
    const MAX_LOG_BYTES: u64 = 1024 * 1024;
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(dir) = paths::logs_dir().filter(|dir| dir.is_dir()) else {
            return;
        };
        let path = dir.join("spike.log");
        if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
            return;
        }
        let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
            use std::io::Write;
            let _ = writeln!(file, "{} pid={} {message}", config::now(), std::process::id());
        }
    }));
}

/// Runs `body` so that no panic crosses an `extern "system"` boundary: a panic is logged and becomes `E_FAIL`.
fn guard<T>(body: impl FnOnce() -> Result<T>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(result) => result,
        Err(_) => {
            log("a panic was caught at an entry point");
            Err(E_FAIL.into())
        }
    }
}

/// What the provider does when LogonUI hands it a usage scenario.
fn on_usage_scenario() {
    let image = host_image_path();
    let in_logonui = is_logonui_image(&image);
    let config = if in_logonui {
        paths::config_file().and_then(|path| config::load(&path))
    } else {
        None
    };
    let decision = decide(&image, config.as_ref(), config::now());
    LAST_DECISION.store(decision as u8, Ordering::SeqCst);
    log(&format!(
        "SetUsageScenario: decision={decision:?} in_logonui={in_logonui}"
    ));
    if decision == Decision::Armed {
        let started = hook::start_worker();
        log(&format!("SetUsageScenario: worker started={started}"));
    }
}

/// The dummy credential provider: no tile, ever.
#[implement(ICredentialProvider)]
struct Provider;

impl ICredentialProvider_Impl for Provider_Impl {
    fn SetUsageScenario(&self, _scenario: CREDENTIAL_PROVIDER_USAGE_SCENARIO, _flags: u32) -> Result<()> {
        guard(|| {
            on_usage_scenario();
            Ok(())
        })
    }

    fn SetSerialization(&self, _serialization: *const CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION) -> Result<()> {
        guard(|| Err(E_NOTIMPL.into()))
    }

    fn Advise(&self, _events: Ref<ICredentialProviderEvents>, _context: usize) -> Result<()> {
        guard(|| Ok(()))
    }

    fn UnAdvise(&self) -> Result<()> {
        guard(|| Ok(()))
    }

    fn GetFieldDescriptorCount(&self) -> Result<u32> {
        guard(|| Ok(0))
    }

    fn GetFieldDescriptorAt(&self, _index: u32) -> Result<*mut CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR> {
        guard(|| Err(E_INVALIDARG.into()))
    }

    fn GetCredentialCount(&self, count: *mut u32, default: *mut u32, auto_logon_with_default: *mut BOOL) -> Result<()> {
        guard(|| {
            if count.is_null() || default.is_null() || auto_logon_with_default.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: LogonUI passes three valid out pointers (checked non-null above) that the callee fills.
            unsafe {
                *count = 0;
                *default = CREDENTIAL_PROVIDER_NO_DEFAULT;
                *auto_logon_with_default = BOOL(0);
            }
            Ok(())
        })
    }

    fn GetCredentialAt(&self, _index: u32) -> Result<ICredentialProviderCredential> {
        guard(|| Err(E_INVALIDARG.into()))
    }
}

/// The class factory of the spike's CLSID.
#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        guard(|| {
            if object.is_null() || iid.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: `object` was checked non-null and is the caller's out pointer.
            unsafe { *object = std::ptr::null_mut() };
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let provider: IUnknown = Provider.into();
            // SAFETY: `iid` and `object` are valid pointers (checked above); query writes an owned interface pointer.
            unsafe { provider.query(iid, object).ok() }
        })
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        guard(|| Ok(()))
    }
}

/// COM entry: the class factory for [`SPIKE_CLSID`] only.
///
/// # Safety
/// Called by COM with valid pointers (or null, which is refused).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    catch_unwind(AssertUnwindSafe(|| {
        if clsid.is_null() || iid.is_null() || object.is_null() {
            return E_POINTER;
        }
        // SAFETY: the pointers are non-null (checked) and COM guarantees they are valid for the call.
        unsafe {
            *object = std::ptr::null_mut();
            if *clsid != SPIKE_CLSID {
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            let factory: IClassFactory = Factory.into();
            factory.query(iid, object)
        }
    }))
    .unwrap_or(E_FAIL)
}

/// COM entry: the DLL stays resident in LogonUI, as the legacy one did.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    catch_unwind(|| S_FALSE).unwrap_or(S_FALSE)
}

/// COM entry: registers the spike for this DLL's own path (refused unless it lies under `%ProgramFiles%`).
#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    catch_unwind(|| match own_module_path().and_then(|path| registry::register(&path)) {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    })
    .unwrap_or(E_FAIL)
}

/// COM entry: deletes exactly the two registry keys of the spike's CLSID.
#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    catch_unwind(|| match registry::unregister() {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    })
    .unwrap_or(E_FAIL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SpikeConfig;

    #[test]
    fn no_worker_starts_outside_logonui_even_with_an_armed_config() {
        // The test process is not LogonUI.exe: whatever the config says, SetUsageScenario must not start the worker.
        on_usage_scenario();
        assert!(!hook::worker_started());
        assert_eq!(last_decision(), Decision::NotLogonUi);
        let armed = SpikeConfig {
            enabled: true,
            valid_until: config::now() + 600,
        };
        assert_eq!(
            decide("C:\\Users\\x\\app.exe", Some(&armed), config::now()),
            Decision::NotLogonUi
        );
        assert!(!hook::worker_started());
    }

    #[test]
    fn the_clsid_text_and_the_guid_agree_and_it_is_not_the_legacy_one() {
        let text = SPIKE_CLSID_TEXT.trim_matches(|c| c == '{' || c == '}');
        assert_eq!(format!("{:?}", SPIKE_CLSID).to_uppercase(), text.to_uppercase());
        assert_ne!(
            SPIKE_CLSID_TEXT.to_uppercase(),
            ["{7C4B13B8", "439D", "4F18", "A7F0", "18DCEE32A001}"].join("-")
        );
    }

    #[test]
    fn only_logonui_is_the_host() {
        assert!(is_logonui_image("C:\\Windows\\System32\\LogonUI.exe"));
        assert!(is_logonui_image("c:/windows/system32/logonui.EXE"));
        assert!(!is_logonui_image("C:\\Windows\\System32\\credwiz.exe"));
        assert!(!is_logonui_image("C:\\x\\notlogonui.exe"));
        assert!(!is_logonui_image(""));
    }

    #[test]
    fn the_decision_checks_the_host_before_the_switch() {
        let armed = SpikeConfig {
            enabled: true,
            valid_until: 2000,
        };
        assert_eq!(decide("C:\\app\\test.exe", Some(&armed), 1000), Decision::NotLogonUi);
        assert_eq!(
            decide("C:\\Windows\\System32\\LogonUI.exe", Some(&armed), 1000),
            Decision::Armed
        );
        assert_eq!(
            decide("C:\\Windows\\System32\\LogonUI.exe", None, 1000),
            Decision::Disarmed
        );
        assert_eq!(
            decide("C:\\Windows\\System32\\LogonUI.exe", Some(&armed), 2000),
            Decision::Disarmed
        );
    }

    #[test]
    fn dll_can_unload_now_stays_resident() {
        assert_eq!(DllCanUnloadNow(), S_FALSE);
    }

    #[test]
    fn the_provider_answers_with_no_tile_and_starts_nothing_outside_logonui() {
        let mut object: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid pointers to a static GUID constant, an IID and a local out pointer.
        let hr = unsafe { DllGetClassObject(&SPIKE_CLSID, &IClassFactory::IID, &mut object) };
        assert_eq!(hr, S_OK);
        // SAFETY: on S_OK the out pointer holds an owned IClassFactory pointer that this takes over.
        let factory = unsafe { IClassFactory::from_raw(object) };
        // SAFETY: a plain call on a live factory.
        let provider: ICredentialProvider = unsafe { factory.CreateInstance(None) }.expect("the provider");

        // SAFETY: plain calls on a live provider with valid out pointers.
        unsafe {
            assert_eq!(provider.GetFieldDescriptorCount().expect("fields"), 0);
            let (mut count, mut default, mut auto) = (7u32, 7u32, BOOL(1));
            provider
                .GetCredentialCount(&mut count, &mut default, &mut auto)
                .expect("credentials");
            assert_eq!(
                (count, default, auto.as_bool()),
                (0, CREDENTIAL_PROVIDER_NO_DEFAULT, false)
            );
            assert!(provider.GetFieldDescriptorAt(0).is_err());
            assert!(provider.GetCredentialAt(0).is_err());
            assert_eq!(
                provider
                    .SetSerialization(std::ptr::null())
                    .map_err(|error| error.code()),
                Err(E_NOTIMPL)
            );
            assert!(provider.Advise(None, 0).is_ok());
            assert!(provider.UnAdvise().is_ok());
            assert!(factory.LockServer(true).is_ok());
            provider
                .SetUsageScenario(CREDENTIAL_PROVIDER_USAGE_SCENARIO(1), 0)
                .expect("scenario");
        }
        assert_eq!(last_decision(), Decision::NotLogonUi, "the test process is not LogonUI");
    }

    /// The text of the item that starts at `start` in `source`, up to its closing brace at the start of a line.
    fn item_text<'a>(source: &'a str, start: &str) -> &'a str {
        let at = source.find(start).expect("the item is in the source");
        let rest = &source[at..];
        &rest[..rest.find("\n}\n").expect("the end of the item")]
    }

    #[test]
    fn every_com_entry_runs_inside_the_crash_guard() {
        // A panic must never unwind out of an `extern "system"` entry (it would abort LogonUI): every provider and factory
        // method starts with `guard(`, every export calls `catch_unwind`. Checked on the source, so a new entry without
        // the guard fails here.
        let source = include_str!("lib.rs");
        for block in [
            "impl ICredentialProvider_Impl for Provider_Impl {",
            "impl IClassFactory_Impl for Factory_Impl {",
        ] {
            let lines: Vec<&str> = item_text(source, block).lines().collect();
            let mut methods = 0;
            for (index, line) in lines.iter().enumerate() {
                if !line.trim_start().starts_with("fn ") {
                    continue;
                }
                methods += 1;
                let open = lines[index..]
                    .iter()
                    .position(|line| line.trim_end().ends_with('{'))
                    .expect("the method body");
                assert!(
                    lines[index + open + 1].trim_start().starts_with("guard("),
                    "{} does not start with guard(",
                    line.trim()
                );
            }
            assert!(methods >= 2, "{block} has its methods");
        }
        for export in [
            "fn DllGetClassObject(",
            "fn DllCanUnloadNow(",
            "fn DllRegisterServer(",
            "fn DllUnregisterServer(",
        ] {
            assert!(
                item_text(source, export).contains("catch_unwind("),
                "{export} runs outside catch_unwind"
            );
        }
    }

    #[test]
    fn another_clsid_is_refused() {
        let mut object: *mut c_void = std::ptr::null_mut();
        let other = GUID::from_u128(1);
        // SAFETY: valid pointers to local values.
        let hr = unsafe { DllGetClassObject(&other, &IClassFactory::IID, &mut object) };
        assert_eq!(hr, CLASS_E_CLASSNOTAVAILABLE);
        assert!(object.is_null());
    }
}

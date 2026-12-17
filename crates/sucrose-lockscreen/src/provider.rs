//! The dummy credential provider LogonUI loads (D-15, D-068): no tile, ever, and nothing that acts outside `LogonUI.exe`.
//!
//! `SetUsageScenario` decides once: the host image must be `LogonUI.exe` (a CredUI prompt in another process also
//! enumerates providers and must stay inert and read nothing) and the folder of this DLL must pass [`crate::trust`]. What
//! it starts after a positive decision (05-110): the config, the medium and the checks of [`crate::driver::preflight`] decide
//! whether [`crate::hook::start_worker`] runs.
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0, through the Round A spike; modified:
//! ported from C++/Windhawk to Rust, the LogonUI host check and the crash guard around every entry point (D-19).

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU8, Ordering};

use sucrose_core::lock_screen::{PROVIDER_CLSID, guid_u128};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, S_FALSE,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::UI::Shell::{
    CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION, CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR, CREDENTIAL_PROVIDER_NO_DEFAULT,
    CREDENTIAL_PROVIDER_USAGE_SCENARIO, ICredentialProvider, ICredentialProvider_Impl, ICredentialProviderCredential,
    ICredentialProviderEvents,
};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

use sucrose_core::lock_screen::{MEDIA_EXTENSIONS, MEDIA_FOLDER, MEDIUM_STEM, MediumKind};

use crate::driver::{Preflight, RecordSink, preflight};
use crate::hook::{self, Start};
use crate::record::{FileRecords, windows_build};
use crate::trust::{Open, PROTECTED, Trust};
use crate::{paths, trust};

/// The provider's CLSID as a GUID, built from [`PROVIDER_CLSID`] (the one place the CLSID is written).
pub const PROVIDER_GUID: GUID = GUID::from_u128(guid_u128(PROVIDER_CLSID));

/// The host image the provider acts in; every other host stays inert.
const HOST_IMAGE: &str = "logonui.exe";

/// What `SetUsageScenario` decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Decision {
    /// Nothing decided yet.
    None = 0,
    /// The host is not `LogonUI.exe`: nothing starts and nothing is read.
    NotLogonUi = 1,
    /// LogonUI, but the folder of this DLL is not a protected one: nothing starts.
    Untrusted = 2,
    /// LogonUI and a protected folder: the DLL may act.
    Ready = 3,
}

impl Decision {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::NotLogonUi,
            2 => Self::Untrusted,
            3 => Self::Ready,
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

/// The pure decision: the host first (the folder is not even looked at outside LogonUI), then the protected folder.
#[must_use]
pub fn decide(image_path: &str, folder_is_trusted: impl FnOnce() -> bool) -> Decision {
    if !is_logonui_image(image_path) {
        Decision::NotLogonUi
    } else if folder_is_trusted() {
        Decision::Ready
    } else {
        Decision::Untrusted
    }
}

/// The path of the host process image.
fn host_image_path() -> String {
    let mut buffer = vec![0u16; 1024];
    // SAFETY: the buffer is valid for writes of its whole length; the call returns the number of units written.
    let length = unsafe { GetModuleFileNameW(None, &mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
}

/// Runs `body` so that no panic crosses an `extern "system"` boundary: a panic becomes `E_FAIL`.
fn guard<T>(body: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_| Err(E_FAIL.into()))
}

/// What the provider does when LogonUI hands it a usage scenario.
fn on_usage_scenario() {
    let image = host_image_path();
    let decision = decide(&image, || {
        paths::own_folder().is_some_and(|folder| trust::folder_is_trusted(&folder))
    });
    LAST_DECISION.store(decision as u8, Ordering::SeqCst);
    if decision == Decision::Ready {
        start_live();
    }
}

/// True when `name` is what the helper calls the protected copy: `Medium.` and a media extension, no folder part.
#[must_use]
pub fn medium_name_is_plain(name: &str) -> bool {
    name.strip_prefix(MEDIUM_STEM)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|extension| {
            !name.contains(['\\', '/', ':'])
                && MEDIA_EXTENSIONS
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(extension))
        })
}

/// After a positive decision: starts the worker when the config asks for live playback, the protected medium is there and
/// the guard and the status do not keep the DLL inert. Every refusal is one log line; nothing is created.
fn start_live() {
    if hook::worker_started() {
        return;
    }
    let Some(folder) = paths::own_folder() else {
        return;
    };
    let mut records = FileRecords::new(&PROTECTED, folder.clone());
    let Some(config) = records.read_config() else {
        return;
    };
    if !config.enabled {
        records.log("hook: inert, live playback is off");
        return;
    }
    let Some(medium) = config.medium.as_deref().filter(|name| medium_name_is_plain(name)) else {
        records.log("hook: inert, the config names no medium");
        return;
    };
    let extension = medium.rsplit('.').next().unwrap_or_default();
    if MediumKind::for_extension(extension) != Some(config.kind) {
        records.log("hook: inert, the medium does not fit its kind");
        return;
    }
    let path = folder.join(MEDIA_FOLDER).join(medium);
    if PROTECTED.open_existing(&path, Open::Read).is_none() {
        records.log("hook: inert, the medium is missing or not protected");
        return;
    }
    let (build, ubr) = windows_build();
    if preflight(&mut records, build, ubr) != Preflight::Run {
        return;
    }
    hook::start_worker(Start {
        folder,
        medium: path,
        kind: config.kind,
        sha256: config.sha256.clone(),
        fit: config.fit,
        muted: config.muted,
        build,
        ubr,
    });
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

/// The class factory of the provider's CLSID.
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

/// COM entry: the class factory for [`PROVIDER_GUID`] only.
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
            if *clsid != PROVIDER_GUID {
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use windows::Win32::Foundation::S_OK;

    use super::*;

    /// A CLSID text assembled from parts, as a GUID (the foreign ones never appear whole in a source line).
    fn foreign(parts: [&str; 5]) -> GUID {
        GUID::from_u128(guid_u128(&parts.join("-")))
    }

    #[test]
    fn the_guid_is_the_contracts_clsid_and_not_a_foreign_one() {
        assert_eq!(format!("{{{PROVIDER_GUID:?}}}"), PROVIDER_CLSID);
        let spike = foreign(["5C5047F6", "977C", "449E", "9D72", "B73D5EB9B72F"]);
        let legacy = foreign(["7C4B13B8", "439D", "4F18", "A7F0", "18DCEE32A001"]);
        assert_ne!(PROVIDER_GUID, spike);
        assert_ne!(PROVIDER_GUID, legacy);
    }

    #[test]
    fn only_logonui_is_the_host() {
        assert!(is_logonui_image("C:\\Windows\\System32\\LogonUI.exe"));
        assert!(is_logonui_image("c:/windows/system32/logonui.EXE"));
        assert!(!is_logonui_image("C:\\Windows\\System32\\credwiz.exe"));
        assert!(!is_logonui_image("C:\\x\\notlogonui.exe"));
        assert!(!is_logonui_image(""));
        // The folder is not looked at outside LogonUI, and decides inside it.
        let looked = Cell::new(false);
        assert_eq!(
            decide("C:\\app\\test.exe", || {
                looked.set(true);
                true
            }),
            Decision::NotLogonUi
        );
        assert!(!looked.get(), "nothing is read outside LogonUI");
        assert_eq!(decide("C:\\Windows\\System32\\LogonUI.exe", || true), Decision::Ready);
        assert_eq!(
            decide("C:\\Windows\\System32\\LogonUI.exe", || false),
            Decision::Untrusted
        );
    }

    #[test]
    fn only_the_production_clsid_has_a_class_factory() {
        let mut object: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid pointers to a constant GUID, an IID and a local out pointer.
        let hr = unsafe { DllGetClassObject(&PROVIDER_GUID, &IClassFactory::IID, &mut object) };
        assert_eq!(hr, S_OK);
        // SAFETY: on S_OK the out pointer holds an owned IClassFactory pointer that this takes over.
        drop(unsafe { IClassFactory::from_raw(object) });
        for other in [
            foreign(["5C5047F6", "977C", "449E", "9D72", "B73D5EB9B72F"]),
            foreign(["7C4B13B8", "439D", "4F18", "A7F0", "18DCEE32A001"]),
            GUID::from_u128(1),
        ] {
            let mut object: *mut c_void = std::ptr::null_mut();
            // SAFETY: valid pointers to local values.
            let hr = unsafe { DllGetClassObject(&other, &IClassFactory::IID, &mut object) };
            assert_eq!(hr, CLASS_E_CLASSNOTAVAILABLE);
            assert!(object.is_null());
        }
        // SAFETY: null pointers are refused, not dereferenced.
        let hr = unsafe { DllGetClassObject(std::ptr::null(), &IClassFactory::IID, std::ptr::null_mut()) };
        assert_eq!(hr, E_POINTER);
        assert_eq!(DllCanUnloadNow(), S_FALSE, "the DLL stays resident");
    }

    #[test]
    fn the_provider_has_no_tile_and_starts_nothing_outside_logonui() {
        let mut object: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid pointers to a constant GUID, an IID and a local out pointer.
        let hr = unsafe { DllGetClassObject(&PROVIDER_GUID, &IClassFactory::IID, &mut object) };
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

    #[test]
    fn the_medium_name_is_the_protected_copy_and_nothing_else() {
        for plain in ["Medium.gif", "Medium.mp4", "Medium.MKV"] {
            assert!(medium_name_is_plain(plain), "{plain}");
        }
        for odd in [
            "",
            "Medium",
            "Medium.",
            "Medium.exe",
            "Other.gif",
            "..\\Medium.gif",
            "Medium.gif\\x",
            "sub/Medium.gif",
            "C:Medium.gif",
            "Medium.gif:stream",
        ] {
            assert!(!medium_name_is_plain(odd), "{odd:?}");
        }
    }

    /// The text of the item that starts at `start` in `source`, up to its closing brace at the start of a line.
    fn item_text<'a>(source: &'a str, start: &str) -> &'a str {
        let at = source.find(start).expect("the item is in the source");
        let rest = &source[at..];
        &rest[..rest.find("\n}\n").expect("the end of the item")]
    }

    #[test]
    fn every_com_entry_runs_inside_the_crash_guard() {
        // A panic must never unwind out of an extern "system" entry (it would abort LogonUI): every provider and factory
        // method starts with guard(, every export calls catch_unwind. Checked on the source, so a new entry without the
        // guard fails here.
        let source = include_str!("provider.rs");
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
        for export in ["fn DllGetClassObject(", "fn DllCanUnloadNow("] {
            assert!(
                item_text(source, export).contains("catch_unwind("),
                "{export} runs outside catch_unwind"
            );
        }
        // Exactly the two exports, and none of the entries the helper and the loader do not need.
        let attribute = concat!("#[unsafe(", "no_mangle)]");
        assert_eq!(source.matches(attribute).count(), 2, "the two exports and nothing else");
        for forbidden in ["DllMain", "DllRegisterServer", "DllUnregisterServer"] {
            let definition = format!("fn {forbidden}");
            assert_eq!(source.matches(&definition).count(), 0, "{forbidden} is not defined");
        }
    }
}

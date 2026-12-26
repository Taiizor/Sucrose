//! The IOKit registry reads the macOS readers share. Every object IOKit hands out is held in an [`Entry`], which releases
//! it exactly once when dropped, also on the early returns. A property is a copy of the caller's own (IOKit's Create
//! rule), released when dropped, and its type is checked before it is used: the names and values of the properties are
//! what the drivers publish, and Apple documents few of them.

use std::ffi::{CStr, c_char};

use mach2::kern_return::KERN_SUCCESS;
use objc2_core_foundation::{CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_io_kit::{
    IO_OBJECT_NULL, IOIteratorNext, IOObjectConformsTo, IOObjectRelease, IORegistryEntryCopyFromPath,
    IORegistryEntryCreateCFProperty, IORegistryEntryGetChildIterator, IORegistryEntryGetRegistryEntryID,
    IORegistryEntryInPlane, IORegistryEntrySearchCFProperty, IOServiceGetMatchingServices, IOServiceMatching,
    io_object_t, kIORegistryIterateParents, kIORegistryIterateRecursively, kIOServicePlane,
};

use crate::{SysInfoError, wmi_info::MacFirmware};

/// IOKit's default main port (`kIOMainPortDefault`), which the calls take as 0.
const DEFAULT_PORT: libc::mach_port_t = 0;

/// An object of the IOKit registry that this value owns.
pub(crate) struct Entry(io_object_t);

impl Entry {
    /// Takes over an object IOKit handed to the caller; `None` for the null object.
    fn owned(object: io_object_t) -> Option<Self> {
        (object != IO_OBJECT_NULL).then(|| Self(object))
    }

    /// The id of the entry, the same for every program until the Mac restarts.
    pub(crate) fn id(&self) -> Option<u64> {
        let mut id = 0_u64;
        // SAFETY: `self.0` is an object this value holds, and `id` is a valid out pointer.
        let status = unsafe { IORegistryEntryGetRegistryEntryID(self.0, &mut id) };
        (status == KERN_SUCCESS).then_some(id)
    }

    /// Whether the device of the entry is still there. IOKit takes an entry out of the service plane when its device goes, but
    /// an entry that is held keeps the last properties it had (`IOService::detach` in XNU's IOService.cpp).
    pub(crate) fn is_attached(&self) -> bool {
        let mut plane = name(kIOServicePlane);
        // SAFETY: `self.0` is an object this value holds, and `plane` is the buffer of a plane's name, NUL-terminated.
        unsafe { IORegistryEntryInPlane(self.0, &mut plane) }
    }

    /// A copy of the property named `key`.
    fn property(&self, key: &str) -> Option<CFRetained<CFType>> {
        let key = CFString::from_str(key);
        // SAFETY: `self.0` is an object this value holds, `key` is a CFString that lives through the call, no allocator
        // means the default one, and no option is defined.
        unsafe { IORegistryEntryCreateCFProperty(self.0, Some(&key), None, 0) }
    }

    /// The property named `key` when it is a dictionary.
    pub(crate) fn dictionary(&self, key: &str) -> Option<Dictionary> {
        self.property(key)?.downcast::<CFDictionary>().ok().map(Dictionary)
    }

    /// The dictionary named `key` of this entry or, in the service plane, of the nearest entry above it that has one.
    pub(crate) fn dictionary_above(&self, key: &str) -> Option<Dictionary> {
        let mut plane = name(kIOServicePlane);
        let key = CFString::from_str(key);
        // SAFETY: `self.0` is an object this value holds, `plane` is the buffer of a plane's name, NUL-terminated, `key` is a
        // CFString that lives through the call, and no allocator means the default one. The copy is the caller's.
        let value = unsafe {
            IORegistryEntrySearchCFProperty(
                self.0,
                &mut plane,
                Some(&key),
                None,
                kIORegistryIterateParents | kIORegistryIterateRecursively,
            )
        };
        value?.downcast::<CFDictionary>().ok().map(Dictionary)
    }

    /// The property named `key` as a text: a string, or the bytes of a data value up to their first NUL, which is how
    /// the device tree holds its texts.
    pub(crate) fn text(&self, key: &str) -> Option<String> {
        let value = self.property(key)?;
        if let Some(text) = value.downcast_ref::<CFString>() {
            return Some(text.to_string());
        }
        let bytes = value.downcast_ref::<CFData>()?.to_vec();
        let text = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
        Some(String::from_utf8_lossy(text).into_owned())
    }

    /// The text `key` of the first child of this entry, in the service plane, that is of the class `class`.
    pub(crate) fn child_text(&self, class: &CStr, key: &str) -> Option<String> {
        let mut plane = name(kIOServicePlane);
        let mut iterator = IO_OBJECT_NULL;
        // SAFETY: `self.0` is an object this value holds, `plane` is the buffer of a plane's name, NUL-terminated, and
        // `iterator` is a valid out pointer.
        let status = unsafe { IORegistryEntryGetChildIterator(self.0, &mut plane, &mut iterator) };
        if status != KERN_SUCCESS {
            return None;
        }
        let children = Entry::owned(iterator)?;
        let mut class = name(class);
        std::iter::from_fn(|| Entry::owned(IOIteratorNext(children.0)))
            // SAFETY: `child.0` is an object the entry holds, and `class` is the buffer of a class's name, NUL-terminated.
            .filter(|child| unsafe { IOObjectConformsTo(child.0, &mut class) })
            .find_map(|child| child.text(key))
    }
}

/// The registry entry at `path`, such as `IODeviceTree:/chosen`.
pub(crate) fn at_path(path: &str) -> Option<Entry> {
    let path = CFString::from_str(path);
    // SAFETY: `path` is a CFString that lives through the call, and the entry it returns is the caller's to release.
    Entry::owned(unsafe { IORegistryEntryCopyFromPath(DEFAULT_PORT, Some(&path)) })
}

/// The firmware and board entries of this Mac: the platform expert device, the model identifier, and the device tree's
/// `chosen` (Apple silicon) and `rom` (Intel) nodes. An entry that is not there stays an empty text.
pub(crate) fn firmware() -> Result<MacFirmware, SysInfoError> {
    let platform = services(c"IOPlatformExpertDevice")
        .into_iter()
        .next()
        .ok_or_else(|| SysInfoError::Os {
            call: "IOServiceGetMatchingServices",
            message: "no platform expert device".to_owned(),
        })?;
    let chosen = at_path("IODeviceTree:/chosen");
    let rom = at_path("IODeviceTree:/rom");
    let text = |entry: Option<&Entry>, key: &str| entry.and_then(|entry| entry.text(key)).unwrap_or_default();
    Ok(MacFirmware {
        manufacturer: text(Some(&platform), "manufacturer"),
        board_version: text(Some(&platform), "version"),
        serial_number: text(Some(&platform), "IOPlatformSerialNumber"),
        model: crate::mac_sysctl::text(c"hw.model").unwrap_or_default(),
        system_firmware_version: text(chosen.as_ref(), "system-firmware-version"),
        rom_vendor: text(rom.as_ref(), "vendor"),
        rom_version: text(rom.as_ref(), "version"),
        rom_release_date: text(rom.as_ref(), "release-date"),
    })
}

/// `text` in the fixed buffer IOKit takes a plane's or a class's name in (`io_name_t`), cut to leave a NUL at its end.
fn name(text: &CStr) -> [c_char; 128] {
    let mut buffer = [0; 128];
    for (slot, byte) in buffer.iter_mut().take(127).zip(text.to_bytes()) {
        *slot = c_char::from_ne_bytes([*byte]);
    }
    buffer
}

impl Drop for Entry {
    fn drop(&mut self) {
        IOObjectRelease(self.0);
    }
}

/// A dictionary among the properties of an entry.
pub(crate) struct Dictionary(CFRetained<CFDictionary>);

impl Dictionary {
    /// The value named `key`.
    fn value(&self, key: &str) -> Option<CFRetained<CFType>> {
        // SAFETY: a dictionary of an IOKit property has CFString keys and CoreFoundation values; the callers check the type
        // of the value.
        let values = unsafe { self.0.cast_unchecked::<CFString, CFType>() };
        values.get(&CFString::from_str(key))
    }

    /// The whole number named `key`; `None` when it is missing or is no number that fits.
    pub(crate) fn number(&self, key: &str) -> Option<i64> {
        self.value(key)?.downcast_ref::<CFNumber>()?.as_i64()
    }

    /// The text named `key`; `None` when it is missing or is no string.
    pub(crate) fn text(&self, key: &str) -> Option<String> {
        self.value(key)?.downcast_ref::<CFString>().map(ToString::to_string)
    }
}

/// The services of the IOKit class named `class` and of its subclasses; empty when there is none.
pub(crate) fn services(class: &CStr) -> Vec<Entry> {
    // SAFETY: `class` is NUL-terminated.
    let Some(matching) = (unsafe { IOServiceMatching(class.as_ptr()) }) else {
        return Vec::new();
    };
    let matching = CFRetained::<CFDictionary>::from(&matching);
    let mut iterator = IO_OBJECT_NULL;
    // SAFETY: `matching` is a matching dictionary, one reference of which the call consumes (the one handed over), and
    // `iterator` is a valid out pointer.
    let status = unsafe { IOServiceGetMatchingServices(DEFAULT_PORT, Some(matching), &mut iterator) };
    if status != KERN_SUCCESS {
        return Vec::new();
    }
    let Some(iterator) = Entry::owned(iterator) else {
        return Vec::new();
    };
    std::iter::from_fn(|| Entry::owned(IOIteratorNext(iterator.0))).collect()
}

//! The IOKit registry reads the macOS readers share. Every object IOKit hands out is held in an [`Entry`], which releases
//! it exactly once when dropped, also on the early returns. A property is a copy of the caller's own (IOKit's Create
//! rule), released when dropped, and its type is checked before it is used: the names and values of the properties are
//! what the drivers publish, and Apple documents few of them.

use std::ffi::CStr;

use mach2::kern_return::KERN_SUCCESS;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_io_kit::{
    IO_OBJECT_NULL, IOIteratorNext, IOObjectRelease, IORegistryEntryCreateCFProperty,
    IORegistryEntryGetRegistryEntryID, IOServiceGetMatchingServices, IOServiceMatching, io_object_t,
};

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
}

impl Drop for Entry {
    fn drop(&mut self) {
        IOObjectRelease(self.0);
    }
}

/// A dictionary among the properties of an entry.
pub(crate) struct Dictionary(CFRetained<CFDictionary>);

impl Dictionary {
    /// The whole number named `key`; `None` when it is missing or is no number that fits.
    pub(crate) fn number(&self, key: &str) -> Option<i64> {
        // SAFETY: a dictionary of an IOKit property has CFString keys and CoreFoundation values; the type of the value is
        // checked below.
        let values = unsafe { self.0.cast_unchecked::<CFString, CFType>() };
        values
            .get(&CFString::from_str(key))?
            .downcast_ref::<CFNumber>()?
            .as_i64()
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

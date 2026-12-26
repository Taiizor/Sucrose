//! The `sysctl` reads the macOS readers share. Each one compares the length the kernel answered with before it uses a byte
//! of the value, so a Mac that answers with another size is a reading that failed, never a number made of half a value.

use std::{
    ffi::{CStr, c_int, c_uint},
    mem::MaybeUninit,
    ptr,
};

/// The number named `name` (`hw.memsize`), of 4 or of 8 bytes; `None` where the Mac has no such name or answers with
/// another size.
pub(crate) fn number(name: &CStr) -> Option<u64> {
    let mut bytes = [0_u8; 8];
    let mut length: libc::size_t = bytes.len();
    // SAFETY: `name` is NUL-terminated, `bytes` has room for the `length` bytes the call is told of, and no new value is
    // given.
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            bytes.as_mut_ptr().cast(),
            &mut length,
            ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    match length {
        4 => {
            let [a, b, c, d, ..] = bytes;
            Some(u64::from(u32::from_ne_bytes([a, b, c, d])))
        }
        8 => Some(u64::from_ne_bytes(bytes)),
        _ => None,
    }
}

/// The structure the MIB `mib` (`CTL_VM`, `VM_SWAPUSAGE`) names; `None` when the call fails or writes another size.
///
/// # Safety
/// `T` is plain data that the kernel fills: every bit pattern of its size is a value of it.
pub(crate) unsafe fn value<T: Copy>(mib: &[c_int]) -> Option<T> {
    let names = c_uint::try_from(mib.len()).ok()?;
    let mut value = MaybeUninit::<T>::zeroed();
    let mut length: libc::size_t = size_of::<T>();
    // SAFETY: `mib` holds the `names` integers the call is told of, which it only reads; `value` has room for `length`
    // bytes, and no new value is given.
    let status = unsafe {
        libc::sysctl(
            mib.as_ptr().cast_mut(),
            names,
            value.as_mut_ptr().cast(),
            &mut length,
            ptr::null_mut(),
            0,
        )
    };
    if status != 0 || length != size_of::<T>() {
        return None;
    }
    // SAFETY: the memory was zeroed and then written in full, and the caller says every bit pattern is a `T`.
    Some(unsafe { value.assume_init() })
}

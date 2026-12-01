//! The few libVLC core (libvlccore) functions the player calls beyond libVLC's public API, to change the loop of the input
//! that plays.
//!
//! libVLC 3 takes an input's repeat count from its media (`:input-repeat`) when the input is created, and its public API
//! has no call that changes it later. The input reads the count from its own `input-repeat` variable at the end of every
//! pass (`MainLoopTryRepeat`, src/input/input.c of libVLC 3.0), so setting that variable changes the loop of the pass that
//! plays without a new media, which would end the input and start another one (debug libvlc-loop-and-resume-black). The
//! functions are libvlccore's exported variable and object API, declared as the pinned SDK headers declare them
//! (`sdk/include/vlc/plugins/vlc_common.h`, `vlc_variables.h`, `vlc_objects.h`). They are not libVLC's public API, so
//! two guards watch them (D-047): `cargo xtask fetch-engines` refuses a libVLC pin whose core library does not export
//! every one of [`SYMBOLS`], and the player reads every count it sets back and builds a new media instead when that fails.

use std::ffi::{CStr, c_char, c_int, c_void};

/// `VLC_VAR_INTEGER` (vlc_variables.h).
const VAR_INTEGER: c_int = 0x0030;
/// `VLC_VAR_CLASS` (vlc_variables.h): the bits of a variable's type that name its class.
const VAR_CLASS: c_int = 0x00f0;

/// `vlc_value_t` (vlc_common.h): an 8-byte union, of which the player uses these two members.
#[repr(C)]
#[derive(Clone, Copy)]
union Value {
    int: i64,
    address: *mut c_void,
}

/// `vlc_list_t` (vlc_common.h).
#[repr(C)]
struct List {
    kind: c_int,
    count: c_int,
    values: *mut Value,
}

/// `int var_Type(vlc_object_t *, const char *)`.
type VarTypeFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;
/// `int var_SetChecked(vlc_object_t *, const char *, int, vlc_value_t)`.
type VarSetCheckedFn = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, Value) -> c_int;
/// `int var_GetChecked(vlc_object_t *, const char *, int, vlc_value_t *)`.
type VarGetCheckedFn = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut Value) -> c_int;
/// `vlc_list_t *vlc_list_children(vlc_object_t *)`.
type ListChildrenFn = unsafe extern "C" fn(*mut c_void) -> *mut List;
/// `void vlc_list_release(vlc_list_t *)`.
type ListReleaseFn = unsafe extern "C" fn(*mut List);

/// The exported name of `var_Type`.
const VAR_TYPE: &str = "var_Type";
/// The exported name of `var_SetChecked`.
const VAR_SET_CHECKED: &str = "var_SetChecked";
/// The exported name of `var_GetChecked`.
const VAR_GET_CHECKED: &str = "var_GetChecked";
/// The exported name of `vlc_list_children`.
const LIST_CHILDREN: &str = "vlc_list_children";
/// The exported name of `vlc_list_release`.
const LIST_RELEASE: &str = "vlc_list_release";

/// Every libvlccore function the player calls, by its exported name. `cargo xtask fetch-engines --engine libvlc` checks
/// that a pinned core library exports them all (D-047).
pub const SYMBOLS: [&str; 5] = [VAR_TYPE, VAR_SET_CHECKED, VAR_GET_CHECKED, LIST_CHILDREN, LIST_RELEASE];

/// `VLC_SUCCESS` (vlc_common.h).
const SUCCESS: c_int = 0;

/// What setting an integer variable on the children of an object came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChildrenWrite {
    /// Children whose variable reads back the value that was set.
    pub held: usize,
    /// Children that have the variable but refused the value or read back another one.
    pub refused: usize,
}

impl ChildrenWrite {
    /// Whether the value is on at least one child and on every child that has the variable.
    #[must_use]
    pub fn took(self) -> bool {
        self.held > 0 && self.refused == 0
    }
}

/// libvlccore's variable and object functions, resolved from the core library that libVLC loaded.
pub struct Core {
    var_type: VarTypeFn,
    var_set_checked: VarSetCheckedFn,
    var_get_checked: VarGetCheckedFn,
    list_children: ListChildrenFn,
    list_release: ListReleaseFn,
    /// Keeps the functions above loaded.
    _library: libloading::Library,
}

impl Core {
    /// Resolves the functions from the core `library`.
    ///
    /// # Errors
    /// When the library lacks one of them.
    pub(crate) fn resolve(library: libloading::Library) -> Result<Self, libloading::Error> {
        // SAFETY: the names and signatures are those of the pinned SDK headers (see the type aliases); the copied
        // function pointers are only called while `_library` keeps the library loaded.
        unsafe {
            let var_type = *library.get::<VarTypeFn>(VAR_TYPE.as_bytes())?;
            let var_set_checked = *library.get::<VarSetCheckedFn>(VAR_SET_CHECKED.as_bytes())?;
            let var_get_checked = *library.get::<VarGetCheckedFn>(VAR_GET_CHECKED.as_bytes())?;
            let list_children = *library.get::<ListChildrenFn>(LIST_CHILDREN.as_bytes())?;
            let list_release = *library.get::<ListReleaseFn>(LIST_RELEASE.as_bytes())?;
            Ok(Self {
                var_type,
                var_set_checked,
                var_get_checked,
                list_children,
                list_release,
                _library: library,
            })
        }
    }

    /// Sets the integer variable `name` to `value` on every direct child of `parent` that has such a variable of its own,
    /// reads each back, and says on how many it holds and on how many it does not.
    ///
    /// # Safety
    /// `parent` is a live VLC object, such as a `libvlc_media_player_t` (it begins with `VLC_COMMON_MEMBERS`).
    pub(crate) unsafe fn set_children_integer(&self, parent: *mut c_void, name: &CStr, value: i64) -> ChildrenWrite {
        let mut write = ChildrenWrite::default();
        // SAFETY: `parent` is a live VLC object by this function's contract; the list holds a reference to every
        // child until it is released below.
        let list = unsafe { (self.list_children)(parent) };
        if list.is_null() {
            return write;
        }
        // SAFETY: a non-null list from `vlc_list_children` has `count` values, each a held child object.
        let (count, values) = unsafe { ((*list).count, (*list).values) };
        for index in 0..usize::try_from(count).unwrap_or(0) {
            // SAFETY: `index` is below `count`, and every value of the list is an object address.
            let child = unsafe { (*values.add(index)).address };
            if child.is_null() {
                continue;
            }
            // SAFETY: `child` is a live object (the list holds it) and `name` is NUL-terminated; `var_Type` looks only
            // at the object's own variables and returns 0 when it has none of that name.
            let kind = unsafe { (self.var_type)(child, name.as_ptr()) };
            if kind & VAR_CLASS != VAR_INTEGER {
                continue;
            }
            // SAFETY: as above; the variable exists on `child` with the integer class the value is given in.
            let set = unsafe { (self.var_set_checked)(child, name.as_ptr(), VAR_INTEGER, Value { int: value }) };
            let mut read = Value { int: i64::MIN };
            // SAFETY: as above; `read` is a value libvlccore writes the variable's integer into.
            let got = unsafe { (self.var_get_checked)(child, name.as_ptr(), VAR_INTEGER, &raw mut read) };
            // SAFETY: `read` was initialised as an integer and `var_GetChecked` writes only the integer member of an
            // integer variable.
            if set == SUCCESS && got == SUCCESS && unsafe { read.int } == value {
                write.held += 1;
            } else {
                write.refused += 1;
            }
        }
        // SAFETY: the list came from `vlc_list_children` and is released once, which lets go of its children.
        unsafe { (self.list_release)(list) };
        write
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_union_and_the_list_have_the_sdk_layout() {
        // vlc_value_t is 8 bytes (int64_t, pointers, a pair of int32_t) and vlc_list_t is two ints and a pointer.
        assert_eq!(size_of::<Value>(), 8);
        assert_eq!(size_of::<List>(), 8 + size_of::<*mut Value>());
        assert_eq!(std::mem::offset_of!(List, values), 8);
    }

    #[test]
    fn a_count_holds_only_where_every_child_with_the_variable_reads_it_back() {
        assert!(ChildrenWrite { held: 1, refused: 0 }.took());
        assert!(
            !ChildrenWrite { held: 0, refused: 0 }.took(),
            "no child has the variable"
        );
        assert!(!ChildrenWrite { held: 0, refused: 1 }.took(), "the read-back differs");
        assert!(!ChildrenWrite { held: 1, refused: 1 }.took(), "one child refused it");
    }

    #[test]
    fn the_symbol_list_names_every_function_the_core_resolves() {
        assert_eq!(
            SYMBOLS,
            [
                "var_Type",
                "var_SetChecked",
                "var_GetChecked",
                "vlc_list_children",
                "vlc_list_release"
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_core_library_without_the_functions_is_refused() {
        // A library that exports none of them stands in for a libvlccore of another version.
        // SAFETY: kernel32.dll is loaded in every Windows process already; loading it runs no new initializer.
        let library = unsafe { libloading::Library::new("kernel32.dll") }.expect("kernel32 is loaded");

        assert!(Core::resolve(library).is_err(), "kernel32 has no var_Type");
    }
}

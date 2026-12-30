//! Libraries of the system on a computer that only some apps need, or only their tests. They are
//! looked for when a module is used, so an app starts without them, and says which one is missing.

#[cfg(not(target_os = "windows"))]
use std::ffi::c_int;
use std::ffi::{CString, c_char, c_void};
#[cfg(target_os = "windows")]
use std::ptr::null_mut;

/// Opens a library that stays open for as long as the app runs.
#[cfg(not(target_os = "windows"))]
pub(crate) fn open(file: &str) -> Option<*mut c_void> {
    #[cfg_attr(target_os = "linux", link(name = "dl"))]
    unsafe extern "C" {
        fn dlopen(file: *const c_char, how: c_int) -> *mut c_void;
    }
    const NOW: c_int = 2;
    let file = CString::new(file).ok()?;
    // SAFETY: the name ends with a zero. The libraries are those of the system, which may run code
    // of their own when they are opened.
    let library = unsafe { dlopen(file.as_ptr(), NOW) };
    (!library.is_null()).then_some(library)
}

/// Opens a library of Windows that stays open for as long as the app runs.
#[cfg(target_os = "windows")]
pub(crate) fn open(file: &str) -> Option<*mut c_void> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExA(file: *const c_char, nothing: *mut c_void, how: u32) -> *mut c_void;
    }
    /// Not from the folder of the app or of a file that it opens, where anybody could put one.
    const ONLY_OF_THE_SYSTEM: u32 = 0x800;
    let file = CString::new(file).ok()?;
    // SAFETY: the name ends with a zero, and the second place has to be null.
    let library = unsafe { LoadLibraryExA(file.as_ptr(), null_mut(), ONLY_OF_THE_SYSTEM) };
    (!library.is_null()).then_some(library)
}

/// The address of a function.
pub(crate) fn find(library: *mut c_void, name: &str) -> Option<*mut c_void> {
    #[cfg(not(target_os = "windows"))]
    unsafe extern "C" {
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    #[cfg(target_os = "windows")]
    #[link(name = "kernel32")]
    unsafe extern "system" {
        #[link_name = "GetProcAddress"]
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    let name = CString::new(name).ok()?;
    // SAFETY: `open` has given the library, and it is never closed.
    let found = unsafe { dlsym(library, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

/// Makes a struct with functions of a C library. `get` finds them once. The types have to be those
/// of the header.
macro_rules! library {
    ($name:ident, $file:expr, { $(fn $function:ident($($argument:ty),*) $(-> $answer:ty)?;)* }) => {
        pub(crate) struct $name {
            $(pub(crate) $function: unsafe extern "C" fn($($argument),*) $(-> $answer)?,)*
        }

        impl $name {
            pub(crate) fn get() -> Result<&'static $name, String> {
                static FOUND: std::sync::OnceLock<Option<$name>> = std::sync::OnceLock::new();
                let find = || {
                    let library = $crate::library::open($file)?;
                    Some($name {
                        $($function: {
                            let found = $crate::library::find(library, stringify!($function))?;
                            // SAFETY: the function with this name has this type in the header.
                            unsafe {
                                std::mem::transmute::<
                                    *mut std::ffi::c_void,
                                    unsafe extern "C" fn($($argument),*) $(-> $answer)?,
                                >(found)
                            }
                        },)*
                    })
                };
                FOUND.get_or_init(find).as_ref().ok_or_else(|| format!("The library {} is not on this computer", $file))
            }
        }
    };
}
pub(crate) use library;

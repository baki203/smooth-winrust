//! Every function of Windows in the `windows` crates is declared with the macro of this crate. The original ties them to
//! their libraries, and Windows then loads all of those before the program begins, wanted or not: 45 of them, which is
//! 1.5 MB of memory for every copy of the program, also the one that does nothing but wait. Here a library is loaded with
//! the first call of one of its functions. The option of Microsoft's linker for this does not exist for the others.
#![no_std]
use core::ffi::{c_char, c_void, CStr};
use core::sync::atomic::{AtomicPtr, Ordering::Relaxed};

/// Declare a function of Windows. Those of the two libraries that every program has are tied to it as usual.
#[macro_export]
macro_rules! link {
    ("kernel32.dll" $($rest:tt)*) => ($crate::tied!("kernel32.dll" $($rest)*););
    ("ntdll.dll" $($rest:tt)*) => ($crate::tied!("ntdll.dll" $($rest)*););
    ($library:literal $abi:literal fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?) => (
        $crate::late!($library $abi (concat!(stringify!($name), "\0")) fn $name($($arg: $ty),*) $(-> $ret)?);
    );
    ($library:literal $abi:literal $export:literal fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?) => (
        $crate::late!($library $abi (concat!($export, "\0")) fn $name($($arg: $ty),*) $(-> $ret)?);
    );
}
#[doc(hidden)]
#[macro_export]
macro_rules! tied {
    ($library:literal $abi:literal $($export:literal)? fn $($function:tt)*) => (
        #[link(name = $library, kind = "raw-dylib", modifiers = "+verbatim")]
        extern $abi {
            $(#[link_name=$export])?
            pub fn $($function)*;
        }
    )
}
#[doc(hidden)]
#[macro_export]
macro_rules! late {
    ($library:literal $abi:literal ($export:expr) fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => (
        #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
        pub unsafe extern $abi fn $name($($arg: $ty),*) $(-> $ret)? {
            static AT: $crate::Place = $crate::Place::new();
            // SAFETY: the name says what is found there, as it would for the linker.
            unsafe { core::mem::transmute::<*mut core::ffi::c_void, unsafe extern $abi fn($($ty),*) $(-> $ret)?>(AT.of(concat!($library, "\0"), $export))($($arg),*) }
        }
    )
}

#[link(name = "kernel32.dll", kind = "raw-dylib", modifiers = "+verbatim")]
extern "system" {
    fn LoadLibraryExA(name: *const c_char, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn GetLastError() -> u32;
    fn SetLastError(code: u32);
}
const FROM_SYSTEM32: u32 = 0x800;

/// Where a function is, once it has been called.
#[doc(hidden)]
pub struct Place(AtomicPtr<c_void>);
impl Place {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Place {
        Place(AtomicPtr::new(core::ptr::null_mut()))
    }
    /// Both names end with a zero.
    #[inline]
    pub fn of(&self, library: &str, name: &str) -> *mut c_void {
        let p = self.0.load(Relaxed);
        if p.is_null() {
            self.find(library, name)
        } else {
            p
        }
    }
    #[cold]
    fn find(&self, library: &str, name: &str) -> *mut c_void {
        let c = |s: &str| CStr::from_bytes_until_nul(s.as_bytes()).map_or(core::ptr::null(), CStr::as_ptr);
        // SAFETY: both are texts that end with a zero.
        let p = unsafe {
            // What went wrong before this call may still be asked for.
            let error = GetLastError();
            let p = GetProcAddress(LoadLibraryExA(c(library), core::ptr::null_mut(), FROM_SYSTEM32), c(name));
            SetLastError(error);
            p
        };
        assert!(!p.is_null(), "this Windows has no {name} in {library}");
        self.0.store(p, Relaxed);
        p
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    link!("version.dll" "system" fn GetFileVersionInfoSizeW(name: *const u16, zero: *mut u32) -> u32);
    link!("advapi32.dll" "system" "SystemFunction036" fn random(to: *mut u8, len: u32) -> bool);
    link!("kernel32.dll" "system" fn SetLastError(code: u32));
    link!("kernel32.dll" "system" fn GetLastError() -> u32);
    link!("version.dll" "system" fn NotThere());

    #[test]
    fn functions_are_found_when_they_are_called() {
        extern crate std;
        let name: std::vec::Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
        let mut b = [0; 16];
        unsafe {
            assert!(GetFileVersionInfoSizeW(name.as_ptr(), core::ptr::null_mut()) > 0);
            SetLastError(1234);
            // Loads a library, and calls something that has a name of its own there.
            assert!(random(b.as_mut_ptr(), 16) && b != [0; 16]);
            assert_eq!(GetLastError(), 1234);
        }
    }
    #[test]
    fn what_is_missing_has_a_name() {
        extern crate std;
        let at = super::Place::new();
        let e = std::panic::catch_unwind(|| at.of("version.dll\0", "NotThere\0")).unwrap_err();
        assert!(e.downcast_ref::<std::string::String>().unwrap().contains("NotThere"));
        let _ = NotThere;
    }
}

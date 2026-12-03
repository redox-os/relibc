//! `dlfcn.h` implementation.
//!
//! See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/dlfcn.h.html>.

// FIXME(andypython): remove this when #![allow(warnings, unused_variables)] is
// dropped from src/lib.rs.
#![warn(warnings, unused_variables)]

use core::{
    ptr, str,
    sync::atomic::{AtomicUsize, Ordering},
};

use alloc::sync::Arc;

use crate::{
    c_str::CStr,
    ld_so::{
        dso::DSO,
        linker::{DlError, Linker, Resolve, ScopeKind},
        tcb::Tcb,
    },
    platform::types::{c_char, c_int, c_void},
};

/// Relocations are performed at an implementation-defined time.
pub const RTLD_LAZY: c_int = 1 << 0;
/// Relocations are performed when the object is loaded.
pub const RTLD_NOW: c_int = 1 << 1;
/// Non-POSIX, see <https://www.man7.org/linux/man-pages/man3/dlopen.3.html>.
/// Don't load the shared object.
pub const RTLD_NOLOAD: c_int = 1 << 2;
/// All symbols are available for relocation processing of other modules.
pub const RTLD_GLOBAL: c_int = 1 << 8;
/// All symbold are not made available for relocation processing by other
/// modules.
pub const RTLD_LOCAL: c_int = 0x0000;

/// Special purpose value for `handle` for `dlsym()` reserved by POSIX for
/// future use.
/// The identifier lookup happens in the normal global scope; that is, a
/// search for an identifier using `handle` would find the same definition
/// as a direct use of this identifier in the program code.
#[expect(
    clippy::zero_ptr,
    reason = "cbindgen issue: https://github.com/mozilla/cbindgen/issues/948"
)]
pub const RTLD_DEFAULT: *mut c_void = 0 as *mut c_void; // XXX: cbindgen doesn't like ptr::null_mut() for publically exported constants

static ERROR_NOT_SUPPORTED: &core::ffi::CStr = c"dlfcn not supported";

#[thread_local]
static ERROR: AtomicUsize = AtomicUsize::new(0);

fn set_last_error(error: DlError) {
    ERROR.store(error.repr().as_ptr() as usize, Ordering::SeqCst);
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/dlfcn.h.html>.
#[repr(C)]
pub struct Dl_info_t {
    /// Pathname of mapped object file.
    pub dli_fname: *const c_char,
    /// Base of mapped address range.
    pub dli_fbase: *mut c_void,
    /// Symbol name or null pointer.
    pub dli_sname: *const c_char,
    /// Symbol address of null pointer.
    pub dli_saddr: *mut c_void,
}

/// alias as per spec update: <https://www.austingroupbugs.net/view.php?id=1847>
pub type Dl_info = Dl_info_t;

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/dladdr.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dladdr(addr: *const c_void, dlip: *mut Dl_info_t) -> c_int {
    let Some(tcb) = (unsafe { Tcb::current() }) else {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return 0;
    };

    if tcb.linker_ptr.is_null() {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return 0;
    }

    let linker = unsafe { (*tcb.linker_ptr).lock() };

    let dlip_mut = unsafe { dlip.as_mut() };

    if !linker.dladdr(addr, dlip_mut) {
        let Some(dlip_mut) = (unsafe { dlip.as_mut() }) else {
            return 0;
        };

        dlip_mut.dli_fname = ptr::null();
        dlip_mut.dli_fbase = ptr::null_mut();
        dlip_mut.dli_sname = ptr::null();
        dlip_mut.dli_saddr = ptr::null_mut();
        return 0;
    }
    1
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/dlopen.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dlopen(cfilename: *const c_char, flags: c_int) -> *mut c_void {
    //TODO support all sort of flags
    let resolve = if flags & RTLD_NOW == RTLD_NOW {
        Resolve::Now
    } else {
        Resolve::Lazy
    };

    let scope = if flags & RTLD_GLOBAL == RTLD_GLOBAL {
        ScopeKind::Global
    } else {
        ScopeKind::Local
    };

    let noload = flags & RTLD_NOLOAD == RTLD_NOLOAD;

    let filename = if cfilename.is_null() {
        None
    } else {
        unsafe {
            Some(str::from_utf8_unchecked(
                CStr::from_ptr(cfilename).to_bytes(),
            ))
        }
    };

    let Some(tcb) = (unsafe { Tcb::current() }) else {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return ptr::null_mut();
    };

    if tcb.linker_ptr.is_null() {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return ptr::null_mut();
    }

    let result = {
        let mut linker = unsafe { (*tcb.linker_ptr).lock() };
        linker.load_library(filename, resolve, scope, noload)
    };

    match result {
        Ok((handle, new_objects)) => {
            for obj in new_objects {
                Linker::run_init(&obj);
            }
            Arc::into_raw(handle).cast::<c_void>().cast_mut()
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/dlsym.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void {
    let handle = unsafe { handle.cast::<DSO>().as_ref() };

    if symbol.is_null() {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return ptr::null_mut();
    }

    let symbol_str = unsafe { str::from_utf8_unchecked(CStr::from_ptr(symbol).to_bytes()) };

    // FIXME(andypython): just call obj.scope.get_sym() directly or search the
    // global scope.  The rest is unnecessary as Linker::get_sym() does not
    // depend on the Linker state.
    let Some(tcb) = (unsafe { Tcb::current() }) else {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return ptr::null_mut();
    };

    if tcb.linker_ptr.is_null() {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return ptr::null_mut();
    }

    let linker = unsafe { (*tcb.linker_ptr).lock() };

    match linker.get_sym(handle, symbol_str) {
        Some(sym) => sym,
        _ => {
            ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
            ptr::null_mut()
        }
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/dlclose.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dlclose(handle: *mut c_void) -> c_int {
    let Some(tcb) = (unsafe { Tcb::current() }) else {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return -1;
    };

    if tcb.linker_ptr.is_null() {
        ERROR.store(ERROR_NOT_SUPPORTED.as_ptr() as usize, Ordering::SeqCst);
        return -1;
    };

    if handle.is_null() {
        set_last_error(DlError::InvalidHandle);
        return -1;
    }

    let mut linker = unsafe { (*tcb.linker_ptr).lock() };
    let obj = unsafe { Arc::from_raw(handle.cast::<DSO>()) };
    linker.unload(obj);
    0
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/dlerror.html>.
#[unsafe(no_mangle)]
pub extern "C" fn dlerror() -> *mut c_char {
    ERROR.swap(0, Ordering::SeqCst) as *mut c_char
}

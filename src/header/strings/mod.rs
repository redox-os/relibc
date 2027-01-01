//! `strings.h` implementation.
//!
//! See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/strings.h.html>.

use core::{arch, ptr};

use crate::{
    c_str::{self, CStr, Locale},
    header::{bits_locale_t::locale_t, locale, string},
    platform::types::{c_char, c_int, c_long, c_longlong, c_void, size_t},
};

/// See <https://pubs.opengroup.org/onlinepubs/009695399/functions/bcmp.html>.
///
/// # Deprecation
/// The `bcmp()` function was marked legacy in the Open Group Base
/// Specifications Issue 6, and removed in Issue 7.
#[deprecated]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bcmp(first: *const c_void, second: *const c_void, n: size_t) -> c_int {
    unsafe { string::memcmp(first, second, n) }
}

/// See <https://pubs.opengroup.org/onlinepubs/009695399/functions/bcopy.html>.
///
/// # Deprecation
/// The `bcopy()` function was marked legacy in the Open Group Base
/// Specifications Issue 6, and removed in Issue 7.
#[deprecated]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bcopy(src: *const c_void, dst: *mut c_void, n: size_t) {
    unsafe {
        ptr::copy(src.cast::<u8>(), dst.cast::<u8>(), n);
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/009695399/functions/bzero.html>.
///
/// # Deprecation
/// The `bzero()` function was marked legacy in the Open Group Base
/// Specifications Issue 6, and removed in Issue 7.
#[deprecated]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bzero(dst: *mut c_void, n: size_t) {
    unsafe {
        ptr::write_bytes(dst.cast::<u8>(), 0, n);
    }
}

/// Non-POSIX, see <https://man7.org/linux/man-pages/man3/bzero.3.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn explicit_bzero(s: *mut c_void, n: size_t) {
    for i in 0..n {
        unsafe {
            *s.cast::<u8>().add(i) = 0_u8;
        }
    }
    unsafe {
        arch::asm!("");
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/ffs.html>.
#[unsafe(no_mangle)]
pub extern "C" fn ffs(i: c_int) -> c_int {
    if i == 0 {
        return 0;
    }
    1 + c_int::try_from(i.trailing_zeros()).expect("amount of zeros always within c_int::MAX")
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/ffs.html>.
#[unsafe(no_mangle)]
pub extern "C" fn ffsl(i: c_long) -> c_int {
    if i == 0 {
        return 0;
    }
    1 + c_int::try_from(i.trailing_zeros()).expect("amount of zeros always within c_int::MAX")
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/ffs.html>.
#[unsafe(no_mangle)]
pub extern "C" fn ffsll(i: c_longlong) -> c_int {
    if i == 0 {
        return 0;
    }
    1 + c_int::try_from(i.trailing_zeros()).expect("amount of zeros always within c_int::MAX")
}

/// See <https://pubs.opengroup.org/onlinepubs/009695399/functions/index.html>.
///
/// # Deprecation
/// The `index()` function was marked legacy in the Open Group Base
/// Specifications Issue 6, and removed in Issue 7.
#[deprecated]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn index(s: *const c_char, c: c_int) -> *mut c_char {
    unsafe { string::strchr(s, c) }
}

/// See <https://pubs.opengroup.org/onlinepubs/009695399/functions/rindex.html>.
///
/// # Deprecation
/// The `rindex()` function was marked legacy in the Open Group Base
/// Specifications Issue 6, and removed in Issue 7.
#[deprecated]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rindex(s: *const c_char, c: c_int) -> *mut c_char {
    unsafe { string::strrchr(s, c) }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/strcasecmp.html>.
///
/// Compares, ignoring differences in case, the string pointed to by `s1` to
/// the string pointed to by `s2`.
///
/// Returns an integer greater than, equal to, or less than `0`, if the string
/// pointed to by `s1` is, ignoring case, greater than, equal to, or less than
/// the string pointed to by `s2`.
///
/// # Safety
/// `s1` and `s2` must point to a valid string terminated by nul.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcasecmp(s1: *const c_char, s2: *const c_char) -> c_int {
    unsafe { strncasecmp(s1, s2, usize::MAX) }
}

// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/strcasecmp.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcasecmp_l(
    s1: *const c_char,
    s2: *const c_char,
    locale: locale_t,
) -> c_int {
    unsafe { strncasecmp_l(s1, s2, usize::MAX, locale) }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/strcasecmp.html>.
///
/// Compares, ignoring differences in case, not more than `n` bytes, the string
/// pointed to by `s1` to the string pointed to by `s2`.
///
/// Returns an integer greater than, equal to, or less than `0`, if `n` bytes
/// of the string pointed to by `s1` is, ignoring case, greater than, equal to,
/// or less than the string pointed to by `s2`.
///
/// # Safety
/// `s1` and `s2` must point to a valid string terminated by nul.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strncasecmp(s1: *const c_char, s2: *const c_char, n: size_t) -> c_int {
    let (s1, s2) = unsafe { (CStr::from_ptr(s1), CStr::from_ptr(s2)) };
    let loc = locale::current_locale();
    c_str::ord_to_c_int(s1.cmp_n_with(s2, n, |c| loc.to_lower(c)))
}

// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/strcasecmp.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strncasecmp_l(
    s1: *const c_char,
    s2: *const c_char,
    n: size_t,
    locale: locale_t,
) -> c_int {
    let (s1, s2) = unsafe { (CStr::from_ptr(s1), CStr::from_ptr(s2)) };
    let loc = locale::resolve_locale(locale);
    c_str::ord_to_c_int(s1.cmp_n_with(s2, n, |c| loc.to_lower(c)))
}

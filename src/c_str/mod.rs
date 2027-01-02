//! This provides provides code for working with C string safely,
//! including support for wide strings and POSIX locales.

mod cstr;
mod locale;
mod strtof;
mod strtok;
pub use cstr::*;
pub use locale::*;
pub use strtof::*;
pub use strtok::*;

/// Utility to serialize [`core::cmp::Ordering`]
#[inline]
pub fn ord_to_c_int(ord: core::cmp::Ordering) -> core::ffi::c_int {
    match ord {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

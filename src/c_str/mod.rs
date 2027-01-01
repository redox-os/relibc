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

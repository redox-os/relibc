//! `sys/un.h` implementation.
//!
//! See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/sys_un.h.html>.

use zerocopy::{FromBytes, Immutable, IntoBytes};

use crate::{header::bits_safamily_t::sa_family_t, platform::types::c_char};

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/sys_un.h.html>.
///
/// # Implementation
/// Size of `sun_path` is `108` bytes.
#[repr(C)]
#[derive(IntoBytes, FromBytes, Immutable)]
pub struct sockaddr_un {
    /// Address family.
    pub sun_family: sa_family_t,
    /// Socket pathname storage.
    pub sun_path: [c_char; 108],
}

/// Used for link counts.
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub type nlink_t = crate::platform::types::c_uint;

/// Used for link counts.
#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
pub type nlink_t = crate::platform::types::c_ulong;

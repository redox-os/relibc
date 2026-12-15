/// Used for file block counts.
pub type blkcnt_t = crate::platform::types::c_longlong;

/// Used for block sizes.
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub type blksize_t = crate::platform::types::c_int;

/// Used for block sizes.
#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
pub type blksize_t = crate::platform::types::c_long;

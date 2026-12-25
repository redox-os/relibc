//! `net/if.h` implementation.
//!
//! See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/net_if.h.html>.

use crate::{
    error::{Errno, ResultExtPtrMut},
    header::errno,
    out::Out,
    platform::{
        self,
        types::{c_char, c_int, c_uint},
    },
};

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/net_if.h.html>.
#[repr(C)]
pub struct if_nameindex {
    /// Numeric index of the interface.
    if_index: c_uint,
    /// Null-terminated name of the interface.
    if_name: *mut c_char,
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/net_if.h.html>.
///
/// Interface name length.
pub const IF_NAMESIZE: usize = 16;

/// cbindgen:ignore
struct NetIf;

impl NetIf {
    const INTERFACES: &[(c_uint, &core::ffi::CStr)] = &[(1, c"stub")];

    fn indextoname(ifindex: c_uint, mut dst: Out<[u8]>) -> Result<*mut c_char, Errno> {
        let (_, name) = Self::INTERFACES
            .iter()
            .find(|&&(idx, _)| idx == ifindex)
            .ok_or(Errno(errno::ENXIO))?;

        let len = dst
            .subslice(0, dst.len() - 1)
            .copy_common_length_from_slice(name.to_bytes());
        dst.index(len).write(0);
        Ok(dst.as_mut_ptr().cast())
    }

    fn nametoindex(name: &core::ffi::CStr) -> Result<c_uint, Errno> {
        Self::INTERFACES
            .iter()
            .find(|&&(_, n)| n == name)
            .map(|&(idx, _)| idx)
            .ok_or(Errno(errno::ENXIO))
    }

    fn nameindex() -> Result<*mut if_nameindex, Errno> {
        let array_len = Self::INTERFACES.len() + 1;
        let array_size = array_len * core::mem::size_of::<if_nameindex>();
        let names_size: usize = Self::INTERFACES
            .iter()
            .map(|(_, s)| s.to_bytes_with_nul().len())
            .sum();

        let raw = unsafe { platform::alloc(array_size + names_size) };
        if raw.is_null() {
            return Err(Errno(errno::ENOMEM));
        }

        let (mut array, mut names) = unsafe {
            (
                Out::from_raw_parts(raw.cast::<if_nameindex>(), array_len),
                Out::from_raw_parts(raw.cast::<u8>().add(array_size), names_size),
            )
        };

        let mut offset = 0;
        for (i, &(if_index, name)) in Self::INTERFACES.iter().enumerate() {
            let bytes = name.to_bytes_with_nul();
            let mut dst = names.subslice(offset, offset + bytes.len());
            dst.copy_from_slice(bytes);

            array.index(i).write(if_nameindex {
                if_index,
                if_name: dst.as_mut_ptr().cast::<c_char>(),
            });
            offset += bytes.len();
        }

        array.index(array_len - 1).write(if_nameindex {
            if_index: 0,
            if_name: core::ptr::null_mut(),
        });

        Ok(raw.cast::<if_nameindex>())
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/if_freenameindex.html>.
///
/// # Safety
/// this is the same as free().
#[unsafe(no_mangle)]
pub unsafe extern "C" fn if_freenameindex(ptr: *mut if_nameindex) {
    unsafe { platform::free(ptr.cast()) };
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/if_indextoname.html>.
///
/// # Safety
/// Returns ifname pointer if found after allocating the ifname buf pointer.
/// Returns NULL in case of not found + ERRNO being set to ENXIO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn if_indextoname(ifindex: c_uint, ifname: *mut c_char) -> *mut c_char {
    if ifname.is_null() {
        platform::ERRNO.set(errno::EINVAL);
        return core::ptr::null_mut();
    }

    let dst = unsafe { Out::from_raw_parts(ifname.cast::<u8>(), IF_NAMESIZE) };
    NetIf::indextoname(ifindex, dst).or_errno_null_mut()
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/if_nameindex.html>.
///
/// # Safety
/// Returns a mutable pointer to a newly-allocated pre defined stub interface
/// The end of the list is determined by an if_nameindex struct having if_index 0 and if_name NULL
#[unsafe(no_mangle)]
pub unsafe extern "C" fn if_nameindex() -> *mut if_nameindex {
    NetIf::nameindex().or_errno_null_mut()
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/if_nametoindex.html>.
///
/// # Safety
/// Compares the name to a constant string and only returns an int as a result.
/// An invalid name string will return an index of 0
#[unsafe(no_mangle)]
pub unsafe extern "C" fn if_nametoindex(name: *const c_char) -> c_uint {
    if name.is_null() {
        return 0;
    }
    let name = unsafe { core::ffi::CStr::from_ptr(name) };
    NetIf::nametoindex(name).unwrap_or(0)
}

// Nonstandard, used alongside ifaddrs.h
// See https://man7.org/linux/man-pages/man7/netdevice.7.html

/// Interface is running.
pub const IFF_UP: c_int = 0x1;
/// Valid broadcast address set.
pub const IFF_BROADCAST: c_int = 0x2;
/// Internal debugging flag.
pub const IFF_DEBUG: c_int = 0x4;
/// Interface is a loopback interface.
pub const IFF_LOOPBACK: c_int = 0x8;
/// Interface is a point-to-point link.
pub const IFF_POINTOPOINT: c_int = 0x10;
/// Avoid use of trailers.
pub const IFF_NOTRAILERS: c_int = 0x20;
/// Resources allocated.
pub const IFF_RUNNING: c_int = 0x40;
/// No arp protocol, L2 destination address not set.
pub const IFF_NOARP: c_int = 0x80;
/// Interface is in promiscuous mode.
pub const IFF_PROMISC: c_int = 0x100;
/// Receive all multicast packets.
pub const IFF_ALLMULTI: c_int = 0x200;
/// Master of a load balancing bundle.
pub const IFF_MASTER: c_int = 0x400;
/// Slave of a load balancing bundle.
pub const IFF_SLAVE: c_int = 0x800;
/// Supports multicast.
pub const IFF_MULTICAST: c_int = 0x1000;
/// Is able to select media type via ifmap.
pub const IFF_PORTSEL: c_int = 0x2000;
/// Auto media selection active.
pub const IFF_AUTOMEDIA: c_int = 0x4000;
/// The addresses are lost when the interface goes down.
pub const IFF_DYNAMIC: c_int = 0x8000;
/// Driver signals L1 up.
pub const IFF_LOWER_UP: c_int = 0x10000;
/// Driver signals dormant.
pub const IFF_DORMANT: c_int = 0x20000;
/// Echo sent packets.
pub const IFF_ECHO: c_int = 0x40000;
pub const IFF_VOLATILE: c_int = IFF_LOOPBACK
    | IFF_POINTOPOINT
    | IFF_BROADCAST
    | IFF_ECHO
    | IFF_MASTER
    | IFF_SLAVE
    | IFF_RUNNING
    | IFF_LOWER_UP
    | IFF_DORMANT;

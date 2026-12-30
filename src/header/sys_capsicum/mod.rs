/*-
 * spdx-license-identifier: bsd-2-clause
 *
 * copyright (c) 2008-2010, 2015 robert n. m. watson
 * copyright (c) 2012 freebsd foundation
 * copyright (c) 2026 redox os
 * all rights reserved.
 *
 * this software was developed at the university of cambridge computer
 * laboratory with support from a grant from google, inc.
 *
 * portions of this software were developed by pawel jakub dawidek under
 * sponsorship from the freebsd foundation.
 *
 * redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions
 * are met:
 * 1. redistributions of source code must retain the above copyright
 *    notice, this list of conditions and the following disclaimer.
 * 2. redistributions in binary form must reproduce the above copyright
 *    notice, this list of conditions and the following disclaimer in the
 *    documentation and/or other materials provided with the distribution.
 *
 * this software is provided by the author and contributors ``as is'' and
 * any express or implied warranties, including, but not limited to, the
 * implied warranties of merchantability and fitness for a particular purpose
 * are disclaimed.  in no event shall the author or contributors be liable
 * for any direct, indirect, incidental, special, exemplary, or consequential
 * damages (including, but not limited to, procurement of substitute goods
 * or services; loss of use, data, or profits; or business interruption)
 * however caused and on any theory of liability, whether in contract, strict
 * liability, or tort (including negligence or otherwise) arising in any way
 * out of the use of this software, even if advised of the possibility of
 * such damage.
 */

use crate::{
    error::{Errno, ResultExt},
    header::{
        errno::{EBADF, EFAULT, EINVAL, ENOTSUP},
        fcntl::{F_GETFL, F_SETFL},
        sys_caprights::{CAP_RIGHTS_VERSION, cap_rights_t},
    },
    platform::{
        sys::caprights,
        types::{c_int, c_uint, uint64_t},
    },
};

use redox_protocols::protocol::{
    fd_type,
    rights::{SocketRights, StdFsRights},
};
use syscall::{
    data::{FdType, TypedCapRights},
    flag::CapRights,
};

pub const CAPRIGHT_IDX0: uint64_t = 0x0200_0000_0000_0000; // 1 << 57
pub const CAPRIGHT_IDX1: uint64_t = 0x0400_0000_0000_0000; // 1 << 58

/*
 * the top 7 bits are reserved in all indices.
 *   index 0 - 2 bit array size + 5 bit array element
 *   index n - 2 bits of 0 + 5 bit array element
 */
pub const CAP_RESERVED: uint64_t = 0xfe00_0000_0000_0000;

/*
 * possible rights on capabilities.
 *
 * notes:
 * some system calls don't require a capability in order to perform an
 * operation on an fd.  these include: close, dup, dup2.
 *
 * sendfile is authorized using cap_read on the file and cap_write on the
 * socket.
 *
 * mmap() and aio*() system calls will need special attention as they may
 * involve reads or writes depending a great deal on context.
 */

/* index 0 */

/*
 * general file i/o.
 */
/* allows for openat(o_rdonly), read(2), readv(2). */
pub const CAP_READ: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000001;
/* allows for openat(o_wronly | o_append), write(2), writev(2). */
pub const CAP_WRITE: uint64_t = CAPRIGHT_IDX0 | 0x0000_0000_0000_0002;
/* allows for lseek(fd, 0, seek_cur). */
pub const CAP_SEEK_TELL: uint64_t = CAPRIGHT_IDX0 | 0x0000_0000_0000_0004;
/* allows for lseek(2). */
pub const CAP_SEEK: uint64_t = CAP_SEEK_TELL | 0x0000_0000_0000_0008;
/* allows for aio_read(2), pread(2), preadv(2). */
pub const CAP_PREAD: uint64_t = CAP_SEEK | CAP_READ;
/*
 * allows for aio_write(2), openat(o_wronly) (without o_append), pwrite(2),
 * pwritev(2).
 */
pub const CAP_PWRITE: uint64_t = CAP_SEEK | CAP_WRITE;
/* allows for mmap(prot_none). */
pub const CAP_MMAP: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000010;
/* allows for mmap(prot_read). */
pub const CAP_MMAP_R: uint64_t = CAP_MMAP | CAP_SEEK | CAP_READ;
/* allows for mmap(prot_write). */
pub const CAP_MMAP_W: uint64_t = CAP_MMAP | CAP_SEEK | CAP_WRITE;
/* allows for mmap(prot_exec). */
pub const CAP_MMAP_X: uint64_t = CAP_MMAP | CAP_SEEK | 0x0000000000000020;
/* allows for mmap(prot_read | prot_write). */
pub const CAP_MMAP_RW: uint64_t = CAP_MMAP_R | CAP_MMAP_W;
/* allows for mmap(prot_read | prot_exec). */
pub const CAP_MMAP_RX: uint64_t = CAP_MMAP_R | CAP_MMAP_X;
/* allows for mmap(prot_write | prot_exec). */
pub const CAP_MMAP_WX: uint64_t = CAP_MMAP_W | CAP_MMAP_X;
/* allows for mmap(prot_read | prot_write | prot_exec). */
pub const CAP_MMAP_RWX: uint64_t = CAP_MMAP_R | CAP_MMAP_W | CAP_MMAP_X;
/* allows for openat(o_creat). */
pub const CAP_CREATE: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000040;
/* allows for openat(o_exec) and fexecve(2) in turn. */
pub const CAP_FEXECVE: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000080;
/* allows for openat(o_sync), openat(o_fsync), fsync(2), aio_fsync(2). */
pub const CAP_FSYNC: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000100;
/* allows for openat(o_trunc), ftruncate(2). */
pub const CAP_FTRUNCATE: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000200;

/* lookups - used to constrain *at() calls. */
pub const CAP_LOOKUP: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000400;

/* vfs methods. */
/* allows for fchdir(2). */
pub const CAP_FCHDIR: uint64_t = CAPRIGHT_IDX0 | 0x0000000000000800;
/* allows for fchflags(2). */
pub const CAP_FCHFLAGS: uint64_t = CAPRIGHT_IDX0 | 0x0000000000001000;
/* allows for fchflags(2) and chflagsat(2). */
pub const CAP_CHFLAGSAT: uint64_t = CAP_FCHFLAGS | CAP_LOOKUP;
/* allows for fchmod(2). */
pub const CAP_FCHMOD: uint64_t = CAPRIGHT_IDX0 | 0x0000000000002000;
/* allows for fchmod(2) and fchmodat(2). */
pub const CAP_FCHMODAT: uint64_t = CAP_FCHMOD | CAP_LOOKUP;
/* allows for fchown(2). */
pub const CAP_FCHOWN: uint64_t = CAPRIGHT_IDX0 | 0x0000000000004000;
/* allows for fchown(2) and fchownat(2). */
pub const CAP_FCHOWNAT: uint64_t = CAP_FCHOWN | CAP_LOOKUP;
/* allows for fcntl(2). */
pub const CAP_FCNTL: uint64_t = CAPRIGHT_IDX0 | 0x0000000000008000;
/*
 * allows for flock(2), openat(o_shlock), openat(o_exlock),
 * fcntl(f_setlk_remote), fcntl(f_setlkw), fcntl(f_setlk), fcntl(f_getlk).
 */
pub const CAP_FLOCK: uint64_t = CAPRIGHT_IDX0 | 0x0000000000010000;
/* allows for fpathconf(2). */
pub const CAP_FPATHCONF: uint64_t = CAPRIGHT_IDX0 | 0x0000000000020000;
/* allows for ufs background-fsck operations. */
pub const CAP_FSCK: uint64_t = CAPRIGHT_IDX0 | 0x0000000000040000;
/* allows for fstat(2). */
pub const CAP_FSTAT: uint64_t = CAPRIGHT_IDX0 | 0x0000000000080000;
/* allows for fstat(2), fstatat(2) and faccessat(2). */
pub const CAP_FSTATAT: uint64_t = CAP_FSTAT | CAP_LOOKUP;
/* allows for fstatfs(2). */
pub const CAP_FSTATFS: uint64_t = CAPRIGHT_IDX0 | 0x0000000000100000;
/* allows for futimens(2) and futimes(2). */
pub const CAP_FUTIMES: uint64_t = CAPRIGHT_IDX0 | 0x0000000000200000;
/* allows for futimens(2), futimes(2), futimesat(2) and utimensat(2). */
pub const CAP_FUTIMESAT: uint64_t = CAP_FUTIMES | CAP_LOOKUP;
/* allows for linkat(2) (target directory descriptor). */
pub const CAP_LINKAT_TARGET: uint64_t = CAP_LOOKUP | 0x0000000000400000;
/* allows for mkdirat(2). */
pub const CAP_MKDIRAT: uint64_t = CAP_LOOKUP | 0x0000000000800000;
/* allows for mkfifoat(2). */
pub const CAP_MKFIFOAT: uint64_t = CAP_LOOKUP | 0x0000000001000000;
/* allows for mknodat(2). */
pub const CAP_MKNODAT: uint64_t = CAP_LOOKUP | 0x0000000002000000;
/* allows for renameat(2) (source directory descriptor). */
pub const CAP_RENAMEAT_SOURCE: uint64_t = CAP_LOOKUP | 0x0000000004000000;
/* allows for symlinkat(2). */
pub const CAP_SYMLINKAT: uint64_t = CAP_LOOKUP | 0x0000000008000000;
/*
 * allows for unlinkat(2) and renameat(2) if destination object exists and
 * will be removed.
 */
pub const CAP_UNLINKAT: uint64_t = CAP_LOOKUP | 0x0000000010000000;

/* socket operations. */
/* allows for accept(2) and accept4(2). */
pub const CAP_ACCEPT: uint64_t = CAPRIGHT_IDX0 | 0x0000000020000000;
/* allows for bind(2). */
pub const CAP_BIND: uint64_t = CAPRIGHT_IDX0 | 0x0000000040000000;
/* allows for connect(2). */
pub const CAP_CONNECT: uint64_t = CAPRIGHT_IDX0 | 0x0000000080000000;
/* allows for getpeername(2). */
pub const CAP_GETPEERNAME: uint64_t = CAPRIGHT_IDX0 | 0x0000000100000000;
/* allows for getsockname(2). */
pub const CAP_GETSOCKNAME: uint64_t = CAPRIGHT_IDX0 | 0x0000000200000000;
/* allows for getsockopt(2). */
pub const CAP_GETSOCKOPT: uint64_t = CAPRIGHT_IDX0 | 0x0000000400000000;
/* allows for listen(2). */
pub const CAP_LISTEN: uint64_t = CAPRIGHT_IDX0 | 0x0000000800000000;
/* allows for sctp_peeloff(2). */
pub const CAP_PEELOFF: uint64_t = CAPRIGHT_IDX0 | 0x0000001000000000;
pub const CAP_RECV: uint64_t = CAP_READ;
pub const CAP_SEND: uint64_t = CAP_WRITE;
/* allows for setsockopt(2). */
pub const CAP_SETSOCKOPT: uint64_t = CAPRIGHT_IDX0 | 0x0000002000000000;
/* allows for shutdown(2). */
pub const CAP_SHUTDOWN: uint64_t = CAPRIGHT_IDX0 | 0x0000004000000000;

/* allows for bindat(2) on a directory descriptor. */
pub const CAP_BINDAT: uint64_t = CAP_LOOKUP | 0x0000008000000000;
/* allows for connectat(2) on a directory descriptor. */
pub const CAP_CONNECTAT: uint64_t = CAP_LOOKUP | 0x0000010000000000;

/* allows for linkat(2) (source directory descriptor). */
pub const CAP_LINKAT_SOURCE: uint64_t = CAP_LOOKUP | 0x0000020000000000;
/* allows for renameat(2) (target directory descriptor). */
pub const CAP_RENAMEAT_TARGET: uint64_t = CAP_LOOKUP | 0x0000040000000000;

/* allows for fchroot(2). */
pub const CAP_FCHROOT: uint64_t = CAPRIGHT_IDX0 | 0x0000080000000000;

pub const CAP_SOCK_CLIENT: uint64_t = CAP_CONNECT
    | CAP_GETPEERNAME
    // | CAP_GETSOCKNAME
    | CAP_GETSOCKOPT
    // | CAP_PEELOFF
    | CAP_RECV
    | CAP_SEND
    | CAP_SETSOCKOPT
    | CAP_SHUTDOWN;
pub const CAP_SOCK_SERVER: uint64_t = CAP_ACCEPT
    | CAP_BIND
    | CAP_GETPEERNAME
    // | CAP_GETSOCKNAME
    | CAP_GETSOCKOPT
    | CAP_LISTEN
    // | CAP_PEELOFF
    | CAP_RECV
    | CAP_SEND
    | CAP_SETSOCKOPT
    | CAP_SHUTDOWN;

pub const CAP_UNUSED0_45: uint64_t = CAPRIGHT_IDX0 | 0x0000100000000000;
pub const CAP_UNUSED0_46: uint64_t = CAPRIGHT_IDX0 | 0x0000200000000000;
pub const CAP_UNUSED0_47: uint64_t = CAPRIGHT_IDX0 | 0x0000400000000000;
pub const CAP_UNUSED0_48: uint64_t = CAPRIGHT_IDX0 | 0x0000800000000000;
pub const CAP_UNUSED0_49: uint64_t = CAPRIGHT_IDX0 | 0x0001000000000000;
pub const CAP_UNUSED0_50: uint64_t = CAPRIGHT_IDX0 | 0x0002000000000000;
pub const CAP_UNUSED0_51: uint64_t = CAPRIGHT_IDX0 | 0x0004000000000000;
pub const CAP_UNUSED0_52: uint64_t = CAPRIGHT_IDX0 | 0x0008000000000000;
pub const CAP_UNUSED0_53: uint64_t = CAPRIGHT_IDX0 | 0x0010000000000000;
pub const CAP_UNUSED0_54: uint64_t = CAPRIGHT_IDX0 | 0x0020000000000000;
pub const CAP_UNUSED0_55: uint64_t = CAPRIGHT_IDX0 | 0x0040000000000000;
pub const CAP_UNUSED0_56: uint64_t = CAPRIGHT_IDX0 | 0x0080000000000000;
pub const CAP_UNUSED0_57: uint64_t = CAPRIGHT_IDX0 | 0x0100000000000000;

/* all used bits for index 0. */
pub const CAP_ALL0: uint64_t = CAPRIGHT_IDX0 | 0x00000fffffffffff;

/* index 1 */

/* mandatory access control. */
/* allows for mac_get_fd(3). */
pub const CAP_MAC_GET: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000001;
/* allows for mac_set_fd(3). */
pub const CAP_MAC_SET: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000002;

/* methods on semaphores. */
pub const CAP_SEM_GETVALUE: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000004;
pub const CAP_SEM_POST: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000008;
pub const CAP_SEM_WAIT: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000010;

/* allows select(2) and poll(2) on descriptor. */
pub const CAP_EVENT: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000020;
/* allows for kevent(2) on kqueue descriptor with eventlist != null. */
pub const CAP_KQUEUE_EVENT: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000040;

/* strange and powerful rights that should not be given lightly. */
/* allows for ioctl(2). */
pub const CAP_IOCTL: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000080;
pub const CAP_TTYHOOK: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000100;

/* process management via process descriptors. */
/* allows for pdgetpid(2). */
pub const CAP_PDGETPID: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000200;
/* allows for pdwait(2). */
pub const CAP_PDWAIT: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000400;
/* allows for pdkill(2). */
pub const CAP_PDKILL: uint64_t = CAPRIGHT_IDX1 | 0x0000000000000800;

/* extended attributes. */
/* allows for extattr_delete_fd(2). */
pub const CAP_EXTATTR_DELETE: uint64_t = CAPRIGHT_IDX1 | 0x0000000000001000;
/* allows for extattr_get_fd(2). */
pub const CAP_EXTATTR_GET: uint64_t = CAPRIGHT_IDX1 | 0x0000000000002000;
/* allows for extattr_list_fd(2). */
pub const CAP_EXTATTR_LIST: uint64_t = CAPRIGHT_IDX1 | 0x0000000000004000;
/* allows for extattr_set_fd(2). */
pub const CAP_EXTATTR_SET: uint64_t = CAPRIGHT_IDX1 | 0x0000000000008000;

/* access control lists. */
/* allows for acl_valid_fd_np(3). */
pub const CAP_ACL_CHECK: uint64_t = CAPRIGHT_IDX1 | 0x0000000000010000;
/* allows for acl_delete_fd_np(3). */
pub const CAP_ACL_DELETE: uint64_t = CAPRIGHT_IDX1 | 0x0000000000020000;
/* allows for acl_get_fd(3) and acl_get_fd_np(3). */
pub const CAP_ACL_GET: uint64_t = CAPRIGHT_IDX1 | 0x0000000000040000;
/* allows for acl_set_fd(3) and acl_set_fd_np(3). */
pub const CAP_ACL_SET: uint64_t = CAPRIGHT_IDX1 | 0x0000000000080000;

/* allows for kevent(2) on kqueue descriptor with changelist != null. */
pub const CAP_KQUEUE_CHANGE: uint64_t = CAPRIGHT_IDX1 | 0x0000000000100000;

pub const CAP_KQUEUE: uint64_t = CAP_KQUEUE_EVENT | CAP_KQUEUE_CHANGE;

/* allows operations on inotify descriptors. */
pub const CAP_INOTIFY_ADD: uint64_t = CAPRIGHT_IDX1 | 0x0000000000200000;
pub const CAP_INOTIFY_RM: uint64_t = CAPRIGHT_IDX1 | 0x0000000000400000;

/* allows pddupfd(2). */
pub const CAP_PDDUPFD: uint64_t = CAPRIGHT_IDX1 | 0x0000000000800000;

/* allows ptrace(pt_procdesc) */
pub const CAP_PTRACE: uint64_t = CAPRIGHT_IDX1 | 0x0000000001000000;

pub const CAP_UNUSED1_26: uint64_t = CAPRIGHT_IDX1 | 0x0000000002000000;
pub const CAP_UNUSED1_27: uint64_t = CAPRIGHT_IDX1 | 0x0000000004000000;
pub const CAP_UNUSED1_28: uint64_t = CAPRIGHT_IDX1 | 0x0000000008000000;
pub const CAP_UNUSED1_29: uint64_t = CAPRIGHT_IDX1 | 0x0000000010000000;
pub const CAP_UNUSED1_30: uint64_t = CAPRIGHT_IDX1 | 0x0000000020000000;
pub const CAP_UNUSED1_31: uint64_t = CAPRIGHT_IDX1 | 0x0000000040000000;
pub const CAP_UNUSED1_32: uint64_t = CAPRIGHT_IDX1 | 0x0000000080000000;
pub const CAP_UNUSED1_33: uint64_t = CAPRIGHT_IDX1 | 0x0000000100000000;
pub const CAP_UNUSED1_34: uint64_t = CAPRIGHT_IDX1 | 0x0000000200000000;
pub const CAP_UNUSED1_35: uint64_t = CAPRIGHT_IDX1 | 0x0000000400000000;
pub const CAP_UNUSED1_36: uint64_t = CAPRIGHT_IDX1 | 0x0000000800000000;
pub const CAP_UNUSED1_37: uint64_t = CAPRIGHT_IDX1 | 0x0000001000000000;
pub const CAP_UNUSED1_38: uint64_t = CAPRIGHT_IDX1 | 0x0000002000000000;
pub const CAP_UNUSED1_39: uint64_t = CAPRIGHT_IDX1 | 0x0000004000000000;
pub const CAP_UNUSED1_40: uint64_t = CAPRIGHT_IDX1 | 0x0000008000000000;
pub const CAP_UNUSED1_41: uint64_t = CAPRIGHT_IDX1 | 0x0000010000000000;
pub const CAP_UNUSED1_42: uint64_t = CAPRIGHT_IDX1 | 0x0000020000000000;
pub const CAP_UNUSED1_43: uint64_t = CAPRIGHT_IDX1 | 0x0000040000000000;
pub const CAP_UNUSED1_44: uint64_t = CAPRIGHT_IDX1 | 0x0000080000000000;
pub const CAP_UNUSED1_45: uint64_t = CAPRIGHT_IDX1 | 0x0000100000000000;
pub const CAP_UNUSED1_46: uint64_t = CAPRIGHT_IDX1 | 0x0000200000000000;
pub const CAP_UNUSED1_47: uint64_t = CAPRIGHT_IDX1 | 0x0000400000000000;
pub const CAP_UNUSED1_48: uint64_t = CAPRIGHT_IDX1 | 0x0000800000000000;
pub const CAP_UNUSED1_49: uint64_t = CAPRIGHT_IDX1 | 0x0001000000000000;
pub const CAP_UNUSED1_50: uint64_t = CAPRIGHT_IDX1 | 0x0002000000000000;
pub const CAP_UNUSED1_51: uint64_t = CAPRIGHT_IDX1 | 0x0004000000000000;
pub const CAP_UNUSED1_52: uint64_t = CAPRIGHT_IDX1 | 0x0008000000000000;
pub const CAP_UNUSED1_53: uint64_t = CAPRIGHT_IDX1 | 0x0010000000000000;
pub const CAP_UNUSED1_54: uint64_t = CAPRIGHT_IDX1 | 0x0020000000000000;
pub const CAP_UNUSED1_55: uint64_t = CAPRIGHT_IDX1 | 0x0040000000000000;
pub const CAP_UNUSED1_56: uint64_t = CAPRIGHT_IDX1 | 0x0080000000000000;
pub const CAP_UNUSED1_57: uint64_t = CAPRIGHT_IDX1 | 0x0100000000000000;

/* all default bits for index 1. */
pub const CAP_ALL1: uint64_t = CAPRIGHT_IDX1 | 0x0000000001ffffff;

/* backward compatibility. */
pub const CAP_POLL_EVENT: uint64_t = CAP_EVENT;

/*
 * allowed fcntl(2) commands.
 */
pub const CAP_FCNTL_GETFL: uint64_t = 1 << F_GETFL;
pub const CAP_FCNTL_SETFL: uint64_t = 1 << F_SETFL;
/*
pub const CAP_FCNTL_GETOWN: uint64_t = 1 << f_getown;
pub const CAP_FCNTL_SETOWN: uint64_t = 1 << f_setown;
pub const CAP_FCNTL_ALL: uint64_t =
    CAP_FCNTL_GETFL | CAP_FCNTL_SETFL | CAP_FCNTL_GETOWN | cap_fcntl_setown;
*/

// freebsd cap_rights_version_00 uses two words, each with a mandatory
// one-hot index marker. they are not an unstructured 128-bit mask.
const payload_mask: u64 = (1u64 << 57) - 1;
const index_mask: u64 = !payload_mask;

impl cap_rights_t {
    pub const fn none() -> Self {
        Self {
            cr_rights: [CAPRIGHT_IDX0, CAPRIGHT_IDX1],
        }
    }

    pub const fn all() -> Self {
        Self {
            cr_rights: [CAP_ALL0, CAP_ALL1],
        }
    }

    pub fn set_all(&mut self) {
        *self = Self::all();
    }

    pub fn is_valid(&self) -> bool {
        self.cr_rights[0] & index_mask == CAPRIGHT_IDX0
            && self.cr_rights[1] & index_mask == CAPRIGHT_IDX1
            && CAP_RIGHTS_VERSION == 0
    }

    pub fn is_empty(&self) -> bool {
        self.is_valid()
            && self.cr_rights[0] & payload_mask == 0
            && self.cr_rights[1] & payload_mask == 0
    }

    fn word(right: u64) -> Option<usize> {
        match right & index_mask {
            CAPRIGHT_IDX0 => Some(0),
            CAPRIGHT_IDX1 => Some(1),
            _ => None,
        }
    }

    pub fn set(&mut self, right: u64) -> bool {
        let Some(i) = Self::word(right) else {
            return false;
        };
        if !self.is_valid() {
            return false;
        }
        self.cr_rights[i] |= right & payload_mask;
        true
    }

    pub fn clear(&mut self, right: u64) -> bool {
        let Some(i) = Self::word(right) else {
            return false;
        };
        if !self.is_valid() {
            return false;
        }
        self.cr_rights[i] &= !(right & payload_mask);
        true
    }

    pub fn is_set(&self, right: u64) -> bool {
        let Some(i) = Self::word(right) else {
            return false;
        };
        self.is_valid() && (self.cr_rights[i] & (right & payload_mask)) == (right & payload_mask)
    }

    pub fn contains(&self, little: &Self) -> bool {
        self.is_valid()
            && little.is_valid()
            && (self.cr_rights[0] & little.cr_rights[0]) == little.cr_rights[0]
            && (self.cr_rights[1] & little.cr_rights[1]) == little.cr_rights[1]
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cap_rights_init(
    version: c_int,
    rights: *mut cap_rights_t,
    mut ap: ...
) -> *mut cap_rights_t {
    let Some(dst) = (unsafe { rights.as_mut() }) else {
        return core::ptr::null_mut();
    };

    if version != CAP_RIGHTS_VERSION {
        return core::ptr::null_mut();
    }

    let mut candidate = cap_rights_t::none();

    loop {
        let right = unsafe { ap.next_arg::<u64>() };
        if right == 0 {
            break;
        }
        if !candidate.set(right) {
            return core::ptr::null_mut();
        }
    }

    *dst = candidate;
    rights
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cap_rights_set(
    rights: *mut cap_rights_t,
    mut ap: ...
) -> *mut cap_rights_t {
    let Some(dst) = (unsafe { rights.as_mut() }) else {
        return core::ptr::null_mut();
    };
    let mut candidate = *dst;
    loop {
        let right = unsafe { ap.next_arg::<u64>() };
        if right == 0 {
            break;
        }
        if !candidate.set(right) {
            return core::ptr::null_mut();
        }
    }
    *dst = candidate;
    rights
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cap_rights_clear(
    rights: *mut cap_rights_t,
    mut ap: ...
) -> *mut cap_rights_t {
    let Some(dst) = (unsafe { rights.as_mut() }) else {
        return core::ptr::null_mut();
    };
    let mut candidate = *dst;
    loop {
        let right = unsafe { ap.next_arg::<u64>() };
        if right == 0 {
            break;
        }
        if !candidate.clear(right) {
            return core::ptr::null_mut();
        }
    }
    *dst = candidate;
    rights
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cap_rights_is_set(rights: *const cap_rights_t, mut ap: ...) -> bool {
    let Some(src) = (unsafe { rights.as_ref() }) else {
        return false;
    };
    if !src.is_valid() {
        return false;
    }
    loop {
        let right = unsafe { ap.next_arg::<u64>() };
        if right == 0 {
            break;
        }
        if !src.is_set(right) {
            return false;
        }
    }
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_rights_is_empty(rights: *const cap_rights_t) -> bool {
    unsafe { rights.as_ref() }.is_some_and(cap_rights_t::is_empty)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_rights_is_valid(rights: *const cap_rights_t) -> bool {
    unsafe { rights.as_ref() }.is_some_and(cap_rights_t::is_valid)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_rights_contains(
    big: *const cap_rights_t,
    little: *const cap_rights_t,
) -> bool {
    match unsafe { (big.as_ref(), little.as_ref()) } {
        (Some(big), Some(little)) => big.contains(little),
        _ => false,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_rights_intersect(
    dst: *mut cap_rights_t,
    src: *const cap_rights_t,
) -> *mut cap_rights_t {
    let (Some(d), Some(s)) = (unsafe { (dst.as_mut(), src.as_ref()) }) else {
        return core::ptr::null_mut();
    };
    if !d.is_valid() || !s.is_valid() {
        return core::ptr::null_mut();
    }
    d.cr_rights[0] &= s.cr_rights[0];
    d.cr_rights[1] &= s.cr_rights[1];
    dst
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_rights_merge(
    dst: *mut cap_rights_t,
    src: *const cap_rights_t,
) -> *mut cap_rights_t {
    let (Some(d), Some(s)) = (unsafe { (dst.as_mut(), src.as_ref()) }) else {
        return core::ptr::null_mut();
    };
    if !d.is_valid() || !s.is_valid() {
        return core::ptr::null_mut();
    }
    d.cr_rights[0] |= s.cr_rights[0] & payload_mask;
    d.cr_rights[1] |= s.cr_rights[1] & payload_mask;
    dst
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_rights_remove(
    dst: *mut cap_rights_t,
    src: *const cap_rights_t,
) -> *mut cap_rights_t {
    let (Some(d), Some(s)) = (unsafe { (dst.as_mut(), src.as_ref()) }) else {
        return core::ptr::null_mut();
    };
    if !d.is_valid() || !s.is_valid() {
        return core::ptr::null_mut();
    }
    d.cr_rights[0] &= !(s.cr_rights[0] & payload_mask);
    d.cr_rights[1] &= !(s.cr_rights[1] & payload_mask);
    dst
}

const COMMON0: u64 =
    (CAP_READ | CAP_WRITE | CAP_SEEK | CAP_MMAP | CAP_MMAP_X | CAP_CREATE | CAP_LOOKUP | CAP_FCNTL)
        & payload_mask;
const COMMON1: u64 = CAP_EVENT & payload_mask;
const FILE: u64 = (CAP_FSYNC
    | CAP_FTRUNCATE
    | CAP_FCHMOD
    | CAP_FCHOWN
    | CAP_FLOCK
    | CAP_FSTAT
    | CAP_FSTATFS
    | CAP_FUTIMES
    | CAP_UNLINKAT
    | CAP_RENAMEAT_SOURCE
    | CAP_RENAMEAT_TARGET
    | CAP_LINKAT_SOURCE
    | CAP_LINKAT_TARGET
    | CAP_MKDIRAT
    | CAP_MKFIFOAT
    | CAP_SYMLINKAT)
    & payload_mask;
const SOCKET: u64 = (CAP_BIND
    | CAP_CONNECT
    | CAP_ACCEPT
    | CAP_GETPEERNAME
    | CAP_GETSOCKOPT
    | CAP_SETSOCKOPT
    | CAP_RECV
    | CAP_SEND
    | CAP_SHUTDOWN
    | CAP_LISTEN)
    & payload_mask;

pub fn to_native(fd_type: FdType, c: &cap_rights_t) -> Result<CapRights, Errno> {
    if !c.is_valid() {
        return Err(Errno(EINVAL));
    }
    let r0 = c.cr_rights[0] & payload_mask;
    let r1 = c.cr_rights[1] & payload_mask;
    let scheme_mask = match fd_type {
        fd_type::FILE => FILE,
        fd_type::SOCKET => SOCKET,
        fd_type::GENERIC => 0,
        _ => 0,
    };
    if r0 & !(COMMON0 | scheme_mask) != 0 || r1 & !COMMON1 != 0 {
        return Err(Errno(ENOTSUP));
    }

    // Unsupported rights are rejected above with ENOTSUP.

    let mut caps = CapRights::empty();
    macro_rules! add {
        ($freebsd:expr, $redox:expr) => {
            if c.is_set($freebsd) {
                caps |= $redox;
            }
        };
    }
    add!(CAP_READ, CapRights::CAP_READ);
    add!(CAP_WRITE, CapRights::CAP_WRITE);
    add!(CAP_SEEK, CapRights::CAP_SEEK);
    // Temporarily treat CAP_SEEK_TELL as CAP_SEEK.
    add!(CAP_SEEK_TELL, CapRights::CAP_SEEK);
    add!(CAP_MMAP, CapRights::CAP_MMAP);
    add!(CAP_MMAP_X, CapRights::CAP_MMAP_X);
    add!(CAP_CREATE, CapRights::CAP_CREATE);
    add!(CAP_LOOKUP, CapRights::CAP_LOOKUP);
    add!(CAP_FCNTL, CapRights::CAP_FCNTL);
    add!(CAP_EVENT, CapRights::CAP_EVENT);

    match fd_type {
        fd_type::FILE => {
            add!(CAP_FSYNC, StdFsRights::CAP_FSYNC.into_cap_rights());
            add!(CAP_FTRUNCATE, StdFsRights::CAP_FTRUNCATE.into_cap_rights());
            add!(CAP_FCHMOD, StdFsRights::CAP_FCHMOD.into_cap_rights());
            add!(CAP_FCHOWN, StdFsRights::CAP_FCHOWN.into_cap_rights());
            add!(CAP_FLOCK, StdFsRights::CAP_FLOCK.into_cap_rights());
            add!(CAP_FSTAT, StdFsRights::CAP_FSTAT.into_cap_rights());
            add!(CAP_FSTATFS, StdFsRights::CAP_FSTATVFS.into_cap_rights());
            add!(CAP_FUTIMES, StdFsRights::CAP_FUTIMENS.into_cap_rights());

            let lookup_dependent_bits = (CAP_UNLINKAT
                | CAP_RENAMEAT_SOURCE
                | CAP_RENAMEAT_TARGET
                | CAP_LINKAT_SOURCE
                | CAP_LINKAT_TARGET
                | CAP_MKDIRAT
                | CAP_MKFIFOAT
                | CAP_SYMLINKAT)
                & payload_mask
                & !(CAP_LOOKUP & payload_mask);

            if r0 & lookup_dependent_bits != 0 && !c.is_set(CAP_LOOKUP) {
                return Err(Errno(EINVAL));
            }

            add!(CAP_UNLINKAT, StdFsRights::CAP_UNLINKAT.into_cap_rights());
            add!(
                CAP_RENAMEAT_SOURCE,
                StdFsRights::CAP_RENAMEAT_SOURCE.into_cap_rights()
            );
            add!(
                CAP_RENAMEAT_TARGET,
                StdFsRights::CAP_RENAMEAT_TARGET.into_cap_rights()
            );
            add!(
                CAP_LINKAT_SOURCE,
                StdFsRights::CAP_LINKAT_SOURCE.into_cap_rights()
            );
            add!(
                CAP_LINKAT_TARGET,
                StdFsRights::CAP_LINKAT_TARGET.into_cap_rights()
            );
            add!(CAP_MKDIRAT, StdFsRights::CAP_MKDIRAT.into_cap_rights());
            add!(CAP_MKFIFOAT, StdFsRights::CAP_MKFIFOAT.into_cap_rights());
            add!(CAP_SYMLINKAT, StdFsRights::CAP_SYMLINKAT.into_cap_rights());
        }
        fd_type::SOCKET => {
            add!(CAP_BIND, SocketRights::CAP_BIND.into_cap_rights());
            add!(CAP_CONNECT, SocketRights::CAP_CONNECT.into_cap_rights());
            add!(CAP_ACCEPT, CapRights::CAP_FD_READ);
            add!(
                CAP_GETSOCKOPT,
                SocketRights::CAP_GETSOCKOPT.into_cap_rights()
            );
            add!(
                CAP_SETSOCKOPT,
                SocketRights::CAP_SETSOCKOPT.into_cap_rights()
            );
            add!(
                CAP_GETPEERNAME,
                SocketRights::CAP_GETPEERNAME.into_cap_rights()
            );
            add!(CAP_SHUTDOWN, SocketRights::CAP_SHUTDOWN.into_cap_rights());
            add!(CAP_LISTEN, SocketRights::CAP_LISTEN.into_cap_rights());
        }
        _ => {}
    }
    Ok(caps)
}

pub fn from_native(typed: &TypedCapRights) -> Result<cap_rights_t, Errno> {
    let mut result = cap_rights_t::none();
    let native = typed.rights;
    let mut used = CapRights::empty();
    macro_rules! get {
        ($redox:expr, $freebsd:expr) => {
            if native.contains($redox) {
                let _ = result.set($freebsd);
                used |= $redox;
            }
        };
    }
    get!(CapRights::CAP_READ, CAP_READ);
    get!(CapRights::CAP_WRITE, CAP_WRITE);
    get!(CapRights::CAP_SEEK, CAP_SEEK);
    get!(CapRights::CAP_SEEK, CAP_SEEK_TELL);
    get!(CapRights::CAP_MMAP, CAP_MMAP);
    get!(CapRights::CAP_MMAP_X, CAP_MMAP_X);
    get!(CapRights::CAP_CREATE, CAP_CREATE);
    get!(CapRights::CAP_LOOKUP, CAP_LOOKUP);
    get!(CapRights::CAP_FCNTL, CAP_FCNTL);
    get!(CapRights::CAP_EVENT, CAP_EVENT);

    match typed.fd_type {
        fd_type::FILE => {
            get!(StdFsRights::CAP_FSYNC.into_cap_rights(), CAP_FSYNC);
            get!(StdFsRights::CAP_FTRUNCATE.into_cap_rights(), CAP_FTRUNCATE);
            get!(StdFsRights::CAP_FCHMOD.into_cap_rights(), CAP_FCHMOD);
            get!(StdFsRights::CAP_FCHOWN.into_cap_rights(), CAP_FCHOWN);
            get!(StdFsRights::CAP_FLOCK.into_cap_rights(), CAP_FLOCK);
            get!(StdFsRights::CAP_FSTAT.into_cap_rights(), CAP_FSTAT);
            get!(StdFsRights::CAP_FSTATVFS.into_cap_rights(), CAP_FSTATFS);
            get!(StdFsRights::CAP_FUTIMENS.into_cap_rights(), CAP_FUTIMES);
            let lookup_dependent_rights = StdFsRights::CAP_UNLINKAT.into_cap_rights()
                | StdFsRights::CAP_RENAMEAT_SOURCE.into_cap_rights()
                | StdFsRights::CAP_RENAMEAT_TARGET.into_cap_rights()
                | StdFsRights::CAP_LINKAT_SOURCE.into_cap_rights()
                | StdFsRights::CAP_LINKAT_TARGET.into_cap_rights()
                | StdFsRights::CAP_MKDIRAT.into_cap_rights()
                | StdFsRights::CAP_MKFIFOAT.into_cap_rights()
                | StdFsRights::CAP_SYMLINKAT.into_cap_rights();

            if native.intersects(lookup_dependent_rights) && !native.contains(CapRights::CAP_LOOKUP)
            {
                return Err(Errno(ENOTSUP));
            }

            get!(StdFsRights::CAP_UNLINKAT.into_cap_rights(), CAP_UNLINKAT);
            get!(
                StdFsRights::CAP_RENAMEAT_SOURCE.into_cap_rights(),
                CAP_RENAMEAT_SOURCE
            );
            get!(
                StdFsRights::CAP_RENAMEAT_TARGET.into_cap_rights(),
                CAP_RENAMEAT_TARGET
            );
            get!(
                StdFsRights::CAP_LINKAT_SOURCE.into_cap_rights(),
                CAP_LINKAT_SOURCE
            );
            get!(
                StdFsRights::CAP_LINKAT_TARGET.into_cap_rights(),
                CAP_LINKAT_TARGET
            );
            get!(StdFsRights::CAP_MKDIRAT.into_cap_rights(), CAP_MKDIRAT);
            get!(StdFsRights::CAP_MKFIFOAT.into_cap_rights(), CAP_MKFIFOAT);
            get!(StdFsRights::CAP_SYMLINKAT.into_cap_rights(), CAP_SYMLINKAT);
        }
        fd_type::SOCKET => {
            get!(SocketRights::CAP_BIND.into_cap_rights(), CAP_BIND);
            get!(SocketRights::CAP_CONNECT.into_cap_rights(), CAP_CONNECT);
            get!(CapRights::CAP_FD_READ, CAP_ACCEPT);
            get!(
                SocketRights::CAP_GETSOCKOPT.into_cap_rights(),
                CAP_GETSOCKOPT
            );
            get!(
                SocketRights::CAP_SETSOCKOPT.into_cap_rights(),
                CAP_SETSOCKOPT
            );
            get!(
                SocketRights::CAP_GETPEERNAME.into_cap_rights(),
                CAP_GETPEERNAME
            );
            get!(SocketRights::CAP_SHUTDOWN.into_cap_rights(), CAP_SHUTDOWN);
            get!(SocketRights::CAP_LISTEN.into_cap_rights(), CAP_LISTEN);
        }
        _ => {}
    }
    Ok(result)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_rights_limit(fd: c_int, rights: *const cap_rights_t) -> c_int {
    (|| -> Result<c_int, Errno> {
        if fd < 0 {
            return Err(Errno(EBADF));
        }
        let Some(rights) = (unsafe { rights.as_ref() }) else {
            return Err(Errno(EFAULT));
        };
        let current = crate::platform::sys::caprights::get_typed_caps(fd as usize)?;
        let limited = to_native(current.fd_type, rights)?;
        crate::platform::sys::caprights::set_typed_caps(
            fd as usize,
            &syscall::data::TypedCapRights {
                fd_type: current.fd_type,
                rights: limited,
            },
        )?;
        let _ = redox_rt::sys::fcntl(fd as usize, syscall::flag::F_SET_MAX_UPWARD_DEPTH, 0);
        Ok(0)
    })()
    .or_minus_one_errno()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cap_rights_get(
    version: c_int,
    fd: c_int,
    rights: *mut cap_rights_t,
) -> c_int {
    (|| -> Result<c_int, Errno> {
        if version != CAP_RIGHTS_VERSION {
            return Err(Errno(EINVAL));
        }
        if fd < 0 {
            return Err(Errno(EBADF));
        }
        let Some(out) = (unsafe { rights.as_mut() }) else {
            return Err(Errno(EFAULT));
        };
        let caps = caprights::get_typed_caps(fd as usize)?;
        *out = from_native(&caps)?;
        Ok(0)
    })()
    .or_minus_one_errno()
}

#[unsafe(no_mangle)]
pub extern "C" fn cap_enter() -> c_int {
    caprights::cap_enter().map(|()| 0).or_minus_one_errno()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cap_getmode(modep: *mut c_uint) -> c_int {
    unsafe {
        caprights::cap_getmode(modep)
            .map(|()| 0)
            .or_minus_one_errno()
    }
}

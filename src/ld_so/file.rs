use core::ffi::c_void;

use alloc::{
    borrow::{Cow, ToOwned},
    collections::BTreeMap,
    ffi::CString,
    string::String,
};

use crate::{
    c_str::CStr,
    error::Errno,
    header::{errno::EISDIR, fcntl, sys_mman, sys_stat, unistd::path::PathSearchIter},
    out::Out,
    platform::{
        Pal, Sys,
        types::{dev_t, ino_t},
    },
};

pub struct StatFile {
    fd: i32,
    stat: sys_stat::stat,
}

impl StatFile {
    pub fn open(path: CStr) -> core::result::Result<Self, Errno> {
        let oflag = fcntl::O_RDONLY | fcntl::O_CLOEXEC;

        let fd = Sys::open(path, oflag, 0 /* mode */)?;
        let mut stat = sys_stat::stat::default();
        Sys::fstat(fd, Out::from_mut(&mut stat)).inspect_err(|_| {
            let _ = Sys::close(fd);
        })?;
        if (stat.st_mode & sys_stat::S_IFMT) != sys_stat::S_IFREG {
            let _ = Sys::close(fd);
            return Err(Errno(EISDIR));
        }
        Ok(Self { fd, stat })
    }
    pub fn dev_ino(&self) -> (dev_t, ino_t) {
        (self.stat.st_dev, self.stat.st_ino)
    }
    pub fn size(&self) -> usize {
        usize::try_from(self.stat.st_size).expect("st_size should be a positive value")
    }
    pub fn into_fd(self) -> i32 {
        let fd = self.fd;
        core::mem::forget(self);
        fd
    }
}

impl Drop for StatFile {
    fn drop(&mut self) {
        if self.fd != -1 {
            Sys::close(self.fd).unwrap();
        }
    }
}

pub struct MmapFile {
    fd: i32,
    ptr: *mut c_void,
    size: usize,
}

impl MmapFile {
    pub fn open(path: CStr) -> core::result::Result<Self, Errno> {
        let file = StatFile::open(path)?;
        let size = file.size();
        Self::from_fd(file.into_fd(), size)
    }

    pub fn from_fd(fd: i32, size: usize) -> core::result::Result<Self, Errno> {
        let ptr = unsafe {
            Sys::mmap(
                core::ptr::null_mut(),
                size,
                sys_mman::PROT_READ,
                sys_mman::MAP_PRIVATE,
                fd,
                0,
            )
        }?;

        Ok(Self { fd, ptr, size })
    }

    pub fn anonymous(size: usize) -> core::result::Result<Self, Errno> {
        let ptr = unsafe {
            Sys::mmap(
                core::ptr::null_mut(),
                size,
                sys_mman::PROT_READ | sys_mman::PROT_WRITE,
                sys_mman::MAP_PRIVATE | sys_mman::MAP_ANONYMOUS,
                -1,
                0,
            )
        }?;

        Ok(Self { fd: -1, ptr, size })
    }

    pub fn data(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.ptr.cast::<u8>(), self.size) }
    }

    #[expect(clippy::mut_from_ref)]
    pub fn as_mut_slice(&self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.ptr.cast::<u8>(), self.size) }
    }
}

impl Drop for MmapFile {
    fn drop(&mut self) {
        unsafe {
            Sys::munmap(self.ptr, self.size).unwrap();
            if self.fd != -1 {
                Sys::close(self.fd).unwrap();
            }
        }
    }
}

pub fn resolve_path_name<'a>(
    name_or_path: &'a str,
    envs: &BTreeMap<String, String>,
) -> Option<Cow<'a, str>> {
    if name_or_path.contains('/') {
        let cstr = CString::new(name_or_path).ok()?;
        return StatFile::open(CStr::borrow(&cstr))
            .is_ok()
            .then_some(Cow::Borrowed(name_or_path));
    }

    let path_env = envs.get("PATH")?;
    for candidate in PathSearchIter::from_bytes(name_or_path.as_bytes(), path_env.as_bytes()) {
        if let Ok(cstr) = CStr::from_bytes_with_nul(&candidate)
            && StatFile::open(cstr).is_ok()
            && let Ok(s) = cstr.to_str()
        {
            return Some(Cow::Owned(s.to_owned()));
        }
    }

    None
}

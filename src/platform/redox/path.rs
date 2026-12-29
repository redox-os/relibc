use alloc::{borrow::Cow, string::ToString};
use arrayvec::ArrayString;
use core::{
    ffi::c_int,
    str::{self, FromStr},
    sync::atomic::Ordering,
};
use redox_path::{RedoxReference, RedoxStr};
use redox_protocols::protocol::O_CLOEXEC;
use redox_rt::{
    proc::FdGuardUpper,
    signal::{TmpDisableSignalsGuard, tmp_disable_signals},
};
use syscall::{data::Stat, error::*, flag::*};

use super::{FdGuard, Pal, Sys, libcscheme};
use crate::{
    c_str::CStr,
    error::Errno,
    fs::File,
    header::{fcntl, limits, sys_file},
    out::Out,
    sync::rwlock::{ReadGuard, RwLock},
};

pub use redox_path::RedoxPath;

// POSIX states chdir is both thread-safe and signal-safe. Thus we need to synchronize access to CWD, but at the
// same time forbid signal handlers from running in the meantime, to avoid reentrant deadlock.
pub fn chdir(path: RedoxStr<'_>) -> Result<()> {
    let _siglock = tmp_disable_signals();
    if redox_rt::CAP_MODE.load(Ordering::Acquire) {
        return Err(Error::new(EPERM));
    }
    let mut cwd_guard = CWD.write();
    let (redox, fd) = match path {
        RedoxStr::Absolute(path) => {
            let path = path.to_standard_canon();
            let fd = FdGuard::open_into_upper(path.as_reference(), O_STAT);
            (path.into_owned(), fd)
        }
        RedoxStr::Relative(redox_reference) => {
            let Some(cwd) = cwd_guard.as_ref() else {
                return Err(Error::new(ENOENT));
            };
            let fd = cwd
                .fd
                .openat_into_upper(redox_reference.as_ref(), O_STAT, 0);
            let path = cwd.redox.canonicalize_as_cwd(redox_reference.into());
            (path.into_owned(), fd)
        }
    };
    log::trace!("chdir({:?}): {:?}", redox.as_reference().as_ref(), fd);
    let fd = match fd {
        Ok(fd) => fd,
        Err(e) if e == Error::new(EXDEV) => {
            let link_path =
                read_interscheme_link_content(None, redox.as_reference().as_ref(), false);
            let link_path = openat2_path(fcntl::AT_FDCWD, link_path?, 0)?;
            FdGuard::new(resolve_interscheme_symlink(link_path, O_STAT, true)?).to_upper()?
        }
        Err(e) => return Err(e),
    };
    let mut stat = Stat::default();
    if fd.fstat(&mut stat).is_err() || (stat.st_mode & MODE_TYPE) != MODE_DIR {
        return Err(Error::new(ENOTDIR));
    }
    let path = to_cwd_path(redox.as_reference().as_ref())?;
    *cwd_guard = Some(Cwd { path, redox, fd });
    Ok(())
}

pub fn fchdir(fd: c_int) -> Result<()> {
    if redox_rt::CAP_MODE.load(Ordering::Acquire) {
        return Err(Error::new(EPERM));
    }
    let mut buf = [0; limits::PATH_MAX];
    let buf = standard_fpath(fd as usize, &mut buf)?;
    let fd = FdGuard::new(redox_rt::sys::dup_into_upper(fd as usize, &[])?)
        .to_upper()
        .unwrap();
    set_cwd_manual(to_cwd_path(buf.as_ref())?, fd)?;
    Ok(())
}

// getcwd is similarly both thread-safe and signal-safe.
pub fn getcwd(mut buf: Out<[u8]>) -> Result<usize> {
    let _siglock = tmp_disable_signals();
    let guard = CWD.read();
    let cwd = guard.as_ref().ok_or(Error::new(ENOENT))?;
    let path_bytes = cwd.path.as_bytes();

    let [mut before, mut after] = buf
        .split_at_checked(path_bytes.len())
        .ok_or(Error::new(ERANGE))?;

    before.copy_from_slice(path_bytes);
    after.zero();

    Ok(path_bytes.len())
}

pub struct CwdGuard {
    guard: ReadGuard<'static, Option<Cwd<'static>>>,
    _siglock: TmpDisableSignalsGuard,
}

impl core::ops::Deref for CwdGuard {
    type Target = Option<Cwd<'static>>;
    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

// Get Cwd object
pub fn current_dir() -> Result<CwdGuard> {
    let _siglock = tmp_disable_signals();
    let guard = CWD.read();

    if guard.as_ref().is_none() {
        return Err(Error::new(if redox_rt::CAP_MODE.load(Ordering::Acquire) {
            EPERM
        } else {
            ENOENT
        }));
    }

    Ok(CwdGuard { _siglock, guard })
}

pub fn clear_cwd() {
    let _siglock = tmp_disable_signals();
    *CWD.write() = None;
}

/// Get standard UNIX path from fpath of a fildes
pub fn standard_fpath<'a>(fildes: usize, buf: &'a mut [u8]) -> Result<RedoxReference<'a>> {
    let count = syscall::fpath(fildes, &mut *buf)?;

    let abs_path = redox_path::RedoxPath::from_absolute_buf(buf, count)
        .ok_or(Errno(EINVAL))?
        .to_standard();
    // TODO: hardcoded default "file" scheme
    // TODO: move this logic to redox_path to avoid unsafe.
    if abs_path.as_ref().starts_with("/scheme/file/")
        && let Some((_, b)) = abs_path.as_ref().split_at_checked("/scheme/file".len())
    {
        return Ok(unsafe { RedoxReference::new_unchecked(b.to_string()) });
    }
    Ok(abs_path)
}

pub type CwdPath = ArrayString<{ limits::PATH_MAX }>;

pub struct Cwd<'a> {
    pub path: CwdPath,
    pub redox: RedoxPath<'a>,
    pub fd: FdGuardUpper,
}

static CWD: RwLock<Option<Cwd<'_>>> = RwLock::new(None);

pub fn to_cwd_path(path: &str) -> Result<CwdPath> {
    ArrayString::from_str(path).or(Err(Error::new(ENAMETOOLONG)))
}

pub fn set_cwd_manual(path: CwdPath, fd: FdGuardUpper) -> Result<()> {
    let Some(redox) = RedoxPath::from_absolute(path.to_string()) else {
        return Err(Error::new(EBADF));
    };
    let _siglock = tmp_disable_signals();
    *CWD.write() = Some(Cwd { path, redox, fd });
    Ok(())
}

pub fn clone_cwd() -> Option<CwdPath> {
    let _siglock = tmp_disable_signals();
    CWD.read().as_ref().map(|cwd| cwd.path)
}

fn open_absolute(path: &str, flags: usize, to_upper: bool) -> Result<usize> {
    if path.starts_with(libcscheme::LIBC_SCHEME) && !to_upper {
        libcscheme::open(path, flags)
    } else if to_upper {
        redox_rt::sys::open_into_upper(path, flags)
    } else {
        redox_rt::sys::open(path, flags)
    }
}

// Read symlink across schemes content
fn read_interscheme_link_content<'b>(
    dirfd: Option<usize>,
    path: &str,
    is_relative: bool,
) -> Result<RedoxStr<'b>> {
    let resolve_flags = O_CLOEXEC | O_SYMLINK;
    let fd = match (is_relative, dirfd) {
        (false, _) => FdGuard::open_into_upper(path, resolve_flags),
        (true, None) => {
            current_dir()?
                .as_ref()
                .unwrap()
                .fd
                .openat_into_upper(path, resolve_flags, 0)
        }
        (true, Some(dirfd)) => redox_rt::sys::openat_into_upper(dirfd, path, resolve_flags, 0)
            .and_then(|fd| FdGuard::new(fd).to_upper()),
    };
    log::trace!(
        "read_interscheme_link_content ({:?} {:?} {}): {:?}",
        dirfd,
        path,
        is_relative,
        fd
    );

    let mut resolve_buf = [0_u8; limits::PATH_MAX];
    let path: RedoxStr<'_> = standard_fpath(fd?.as_raw_fd(), &mut resolve_buf)?.into();
    Ok(path.into_owned())
}

/// Resolve symlink across schemes and open as a fd. Requires `current_path_string` as canonicalized.
fn resolve_interscheme_symlink<'a>(
    mut current_path_string: RedoxPath<'a>,
    flags: usize,
    to_upper: bool,
) -> Result<usize> {
    // TODO: using SYMLOOP_MAX is incorrect, as this loop is only happening for symlink between schemes
    for _ in 0..limits::SYMLOOP_MAX {
        let dirname = current_path_string.dirname();
        let cow: Cow<'_, str> = current_path_string.into();
        let initial_res = if to_upper {
            // TODO: libc scheme?
            redox_rt::sys::open_into_upper(&cow, flags)
        } else {
            open_absolute(&cow, flags, to_upper)
        };
        trace_log!(
            "resolve_interscheme_symlink({:?}, {}): {:?}",
            cow,
            decode_open_flags(flags),
            initial_res
        );
        match initial_res {
            Ok(fd) => return Ok(fd),
            Err(e) if e == Error::new(EXDEV) => {
                // dirfd is None because it's canonicalized
                let link_target = read_interscheme_link_content(None, &cow, false)?;
                current_path_string = dirname.canonicalize_as_cwd(link_target);
            }
            Err(e) => return Err(e),
        }
    }

    Err(Error::new(ELOOP))
}

// TODO: Move to redox-rt, or maybe part of it?
pub fn openat(dirfd: c_int, path: RedoxStr<'_>, flags: usize) -> Result<usize> {
    if path.is_empty() && flags as i32 & fcntl::AT_EMPTY_PATH != fcntl::AT_EMPTY_PATH {
        return Err(Error::new(ENOENT));
    }

    if !path.is_relative() {
        return open(path, flags, false);
    }

    let _siglock = tmp_disable_signals();
    let fcntl_flags = flags & syscall::O_FCNTL_MASK;
    let path: Cow<'_, str> = path.into();

    // First try
    let initial_res = if dirfd == fcntl::AT_FDCWD {
        current_dir()?
            .as_ref()
            .unwrap()
            .fd
            .openat(&path, flags, fcntl_flags)
            .map(|fd: FdGuard| fd.take())
    } else {
        redox_rt::sys::openat(dirfd as usize, &path, flags, fcntl_flags)
    };

    trace_log!(
        "openat({dirfd:?}, {:?}, {}): {:?}",
        &path,
        decode_open_flags(flags),
        initial_res
    );

    match initial_res {
        Ok(fd) => Ok(fd),
        Err(e) if e == Error::new(EXDEV) => {
            let link_path = read_interscheme_link_content(dirfd_cwd(dirfd), &path, true);
            let link_path = openat2_path(dirfd, link_path?, 0)?;
            resolve_interscheme_symlink(link_path, flags, false)
        }
        Err(e) => Err(e),
    }
}

fn dirfd_cwd(dirfd: i32) -> Option<usize> {
    if dirfd == fcntl::AT_FDCWD {
        None
    } else {
        Some(dirfd as usize)
    }
}

// TODO: Move to redox-rt, or maybe part of it?
pub fn open(path: RedoxStr<'_>, flags: usize, to_upper: bool) -> Result<usize> {
    if path.is_empty() {
        return Err(Error::new(ENOENT));
    }

    let is_relative = path.is_relative();
    let _siglock = tmp_disable_signals();
    let path: Cow<'_, str> = path.into();

    // First try
    let initial_res = if is_relative {
        let fcntl_flags = flags & syscall::O_FCNTL_MASK;
        let cwd = current_dir()?;
        if to_upper {
            cwd.as_ref()
                .unwrap()
                .fd
                .openat(&path, flags, fcntl_flags)
                .map(|fd| fd.take())
        } else {
            cwd.as_ref()
                .unwrap()
                .fd
                .openat_into_upper(&path, flags, fcntl_flags)
                .map(|fd| fd.take())
        }
    } else {
        open_absolute(&path, flags, to_upper)
    };

    trace_log!(
        "open({:?}, {}): {:?}",
        &path,
        decode_open_flags(flags),
        initial_res
    );

    match initial_res {
        Ok(fd) => Ok(fd),
        Err(e) if e == Error::new(EXDEV) => {
            let link_path = read_interscheme_link_content(None, &path, is_relative);
            let link_path = openat2_path(fcntl::AT_FDCWD, link_path?, 0)?;
            resolve_interscheme_symlink(link_path, flags, to_upper)
        }
        Err(e) => Err(e),
    }
}

/// "Normalize" `dir` fd to the parent of `path` to resolve all symlinks
/// across schemes in-between and return the normalized dir fd and filename.
pub fn resolve_open_to_dir<'a>(
    dir: c_int,
    path: &'a RedoxStr<'a>,
) -> Result<(FdGuardUpper, RedoxReference<'a>)> {
    let (dirname, Some(basename)) = path.dirname_split() else {
        return Err(Error::new(EINVAL));
    };
    let (fd, newpath, is_rela) = match dirname.clone() {
        RedoxStr::Absolute(abs) => (None, abs.to_standard(), false),
        RedoxStr::Relative(mut rel) => {
            if rel.as_ref().is_empty() {
                rel = RedoxReference::new(".").unwrap();
            }
            (
                Some(if dir == fcntl::AT_FDCWD {
                    let cwd_guard = current_dir()?;
                    let cwd = cwd_guard.as_ref().unwrap();
                    cwd.fd.as_raw_fd()
                } else {
                    dir as usize
                }),
                rel,
                true,
            )
        }
    };
    let flags = syscall::O_DIRECTORY | redox_protocols::protocol::O_CLOEXEC;
    let guard = match fd {
        Some(fd) => redox_rt::sys::openat_into_upper(fd, newpath.as_ref(), flags, 0),
        None => redox_rt::sys::open_into_upper(newpath.as_ref(), flags),
    };
    trace_log!(
        "resolve_open_to_dir({:?}) = [{:?}, {:?}] {:?}",
        path,
        newpath.as_ref(),
        basename.as_ref(),
        guard
    );

    match guard {
        Ok(fd) => Ok((FdGuard::new(fd).to_upper()?, basename)),
        Err(e) if e == Error::new(EXDEV) => {
            let link_path = read_interscheme_link_content(
                dirfd_cwd(dir),
                dirname.to_standard().as_ref(),
                is_rela,
            );
            let link_path = openat2_path(dir, link_path?, 0)?;
            let fd = resolve_interscheme_symlink(link_path, flags, true)?;
            Ok((FdGuard::new(fd).to_upper()?, basename))
        }
        Err(e) => Err(e),
    }
}

/// Return the directory (or scheme path) and the relative socket path to the scheme
pub fn dir_path_and_fd_path(
    socket_path: RedoxStr<'_>,
) -> Result<(RedoxPath<'_>, RedoxReference<'_>)> {
    let _siglock = tmp_disable_signals();
    let redox_path = openat2_path(fcntl::AT_FDCWD, socket_path, 0)?;

    let (scheme, ref_path) = redox_path.as_parts().ok_or(Error::new(EINVAL))?;
    if ref_path.as_ref().is_empty() {
        return Err(Error::new(EINVAL));
    }
    let ref_path = ref_path.into_owned();
    let dir_to_open = ref_path.clone().dirname();
    Ok((scheme.canonicalize_as_scheme(dir_to_open.into()), ref_path))
}

pub struct FileLock(c_int);

impl FileLock {
    pub fn lock(fd: c_int, op: c_int) -> Result<Self> {
        const LOCK_SH_NB: c_int = sys_file::LOCK_SH | sys_file::LOCK_NB;
        const LOCK_EX_NB: c_int = sys_file::LOCK_EX | sys_file::LOCK_NB;
        const LOCK_UN_NB: c_int = sys_file::LOCK_UN | sys_file::LOCK_NB;
        match op {
            sys_file::LOCK_SH
            | sys_file::LOCK_EX
            | sys_file::LOCK_UN
            | LOCK_SH_NB
            | LOCK_EX_NB
            | LOCK_UN_NB => {
                Sys::flock(fd, op)?;
                Ok(Self(fd))
            }
            _ => Err(Error::new(EINVAL)),
        }
    }

    pub fn unlock(self) -> Result<()> {
        Sys::flock(self.0, sys_file::LOCK_UN).map_err(Into::into)
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // FIXME should fd be fed into the flock call below?
        let _fd = self.0;
        self.0 = -1;
        let _ = Sys::flock(self.0, sys_file::LOCK_UN);
    }
}
/// Resolve `path` under `dirfd`.
///
/// See [`openat2`] for more information.
pub(super) fn openat2_path(
    dirfd: c_int,
    path: RedoxStr<'_>,
    at_flags: c_int,
) -> Result<RedoxPath<'_>, Errno> {
    // Ideally, the function calling this fn would check AT_EMPTY_PATH and just call fstat or
    // whatever with the fd.
    if path.is_empty() && at_flags & fcntl::AT_EMPTY_PATH != fcntl::AT_EMPTY_PATH {
        return Err(Errno(ENOENT));
    }

    // Absolute paths are passed without processing unless RESOLVE_BENEATH is used.
    // canonicalize_using_cwd checks that path is absolute so a third branch that does so here
    // isn't needed.
    if dirfd == fcntl::AT_FDCWD {
        // The special constant AT_FDCWD indicates that we should use the cwd.
        let redox_path = match path {
            RedoxStr::Absolute(redox_path) => redox_path,
            RedoxStr::Relative(redox_reference) => {
                let cwd_guard = CWD.read();
                let cwd_path = cwd_guard.as_ref().map(|c| &c.redox);
                let cwd_path = cwd_path.ok_or(Error::new(EINVAL))?;
                cwd_path.canonicalize_as_cwd(redox_reference.into())
            }
        };
        Ok(redox_path)
    } else {
        let mut buf = [0; limits::PATH_MAX];
        let len = Sys::fpath(dirfd, &mut buf)?;
        let dir = RedoxStr::new_from_buf(&buf, len)
            .and_then(|s| s.abs())
            .ok_or(Errno(EBADF))?;

        Ok(dir.canonicalize_as_cwd(path))
    }
}

fn at_flags_to_open_flags(at_flags: c_int) -> c_int {
    let mut out: c_int = 0;
    if at_flags & fcntl::AT_SYMLINK_NOFOLLOW == fcntl::AT_SYMLINK_NOFOLLOW {
        out |= fcntl::O_NOFOLLOW | fcntl::O_PATH;
    }
    out
}

/// Canonicalize and open `path` with respect to `dirfd`.
///
/// This unexported openat2 is similar to the Linux syscall but with a different interface. The
/// naming is mostly for convenience - it's not a drop in replacement for openat2.
///
/// # Arguments
/// * `dirfd` is a directory descriptor to which `path` is resolved.
/// * `path` is a relative or absolute path. Relative paths are resolved in relation to `dirfd`
///   while absolute paths skip `dirfd`.
/// * `at_flags` constrains how `path` is resolved.
/// * `oflags` are flags that are passed to open.
///
/// # Constants
/// `at_flags`:
/// * AT_EMPTY_PATH returns the path at `dirfd` itself if `path` is empty. If `path` is not
///   empty, it's resolved w.r.t `dirfd` like normal.
///
/// `dirfd`:
/// `AT_FDCWD` is a special constant for `dirfd` that resolves `path` under the current working
/// directory.
pub(super) fn openat2(
    dirfd: c_int,
    path: CStr,
    at_flags: c_int,
    oflags: c_int,
) -> Result<File, Errno> {
    // Translate at flags into open flags; openat will do this on its own most likely.
    let oflags = at_flags_to_open_flags(at_flags) | fcntl::O_CLOEXEC | oflags;
    File::openat(dirfd, path, oflags)
}

#[cfg(any(debug_assertions, not(feature = "no_trace")))]
pub fn decode_open_flags(mut value: usize) -> alloc::string::String {
    let flags = [
        ("O_NONBLOCK", O_NONBLOCK),
        ("O_APPEND", O_APPEND),
        ("O_SHLOCK", O_SHLOCK),
        ("O_EXLOCK", O_EXLOCK),
        ("O_ASYNC", O_ASYNC),
        ("O_FSYNC", O_FSYNC),
        ("O_CLOEXEC", O_CLOEXEC),
        ("O_CREAT", O_CREAT),
        ("O_TRUNC", O_TRUNC),
        ("O_EXCL", O_EXCL),
        ("O_DIRECTORY", O_DIRECTORY),
        ("O_STAT", O_STAT),
        ("O_SYMLINK", O_SYMLINK),
        ("O_NOFOLLOW", O_NOFOLLOW),
    ];

    let mut result = alloc::string::String::new();

    let accmode = value & O_ACCMODE;
    match accmode {
        O_RDONLY => result.push_str("O_RDONLY"),
        O_WRONLY => result.push_str("O_WRONLY"),
        O_RDWR => result.push_str("O_RDWR"),
        _ => {}
    }
    value &= !O_ACCMODE;
    for (name, flag) in flags.iter() {
        if (value & flag) == *flag {
            if !result.is_empty() {
                result.push_str(" | ");
            }
            result.push_str(name);
            value &= !flag;
        }
    }

    const PERM: usize = MODE_PERM as usize;
    if (value & PERM) != 0 {
        if !result.is_empty() {
            result.push_str(" | ");
        }
        result.push_str(&format!("0o{:o}", value & PERM));
    }
    value &= !PERM;
    if value != 0 {
        if !result.is_empty() {
            result.push_str(" | ");
        }
        result.push_str(&format!("0x{:x}", value));
    }

    result
}

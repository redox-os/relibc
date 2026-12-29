use crate::{
    error::{Errno, Result},
    header::errno::{EFAULT, EINVAL},
    platform::types::c_uint,
};
use alloc::vec::Vec;
use core::sync::atomic::Ordering;
use ioslice::IoSlice;
use redox_protocols::protocol::O_CLOEXEC;
use redox_rt::proc::FdGuard;
use syscall::{
    F_GETCAP, F_SETCAP, O_DIRECTORY, O_RDONLY, data::TypedCapRights, dirent::DirentIter,
};

use super::libredox::getdents;

pub fn get_typed_caps(fd: usize) -> Result<TypedCapRights> {
    let mut caps = TypedCapRights::default();
    redox_rt::sys::fcntl(
        fd,
        F_GETCAP,
        (&raw mut caps) as *mut TypedCapRights as usize,
    )?;
    Ok(caps)
}

pub fn set_typed_caps(fd: usize, caps: &TypedCapRights) -> Result<()> {
    redox_rt::sys::fcntl(fd, F_SETCAP, caps as *const TypedCapRights as usize)?;
    Ok(())
}

pub fn cap_enter() -> Result<()> {
    let _siglock = redox_rt::signal::tmp_disable_signals();

    redox_rt::clear_namespace_fd();
    crate::platform::sys::path::clear_cwd();
    redox_rt::CAP_MODE.store(true, Ordering::SeqCst);

    let fds: Vec<usize> = {
        let fdtbl_guard = redox_rt::current_filetable().inner.lock();
        fdtbl_guard.iter().map(|(fd, _)| fd).collect()
    };

    for fd in fds {
        let _ = redox_rt::sys::fcntl(fd, syscall::flag::F_SET_MAX_UPWARD_DEPTH, 0);
    }

    Ok(())
}

pub unsafe fn cap_getmode(modep: *mut c_uint) -> Result<()> {
    let Some(mode) = (unsafe { modep.as_mut() }) else {
        return Err(Errno(EFAULT));
    };

    *mode = u32::from(redox_rt::CAP_MODE.load(Ordering::SeqCst));
    Ok(())
}

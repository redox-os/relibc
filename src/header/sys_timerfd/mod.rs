use crate::{
    error::{Errno, ResultExt},
    header::{
        errno::EINVAL,
        fcntl::{O_CLOEXEC, O_NONBLOCK},
        time::itimerspec,
    },
    out::Out,
    platform::{
        Pal, Sys,
        types::{c_int, clockid_t},
    },
};

pub const TFD_CLOEXEC: c_int = O_CLOEXEC;
pub const TFD_NONBLOCK: c_int = O_NONBLOCK;
pub const TFD_TIMER_ABSTIME: c_int = 1;

/// See <https://man7.org/linux/man-pages/man2/timerfd_create.2.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn timerfd_create(clockid: clockid_t, flags: c_int) -> c_int {
    Sys::timerfd_create(clockid, flags).or_minus_one_errno()
}

/// See <https://man7.org/linux/man-pages/man2/timerfd_create.2.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn timerfd_gettime(fd: c_int, curr_value: *mut itimerspec) -> c_int {
    if curr_value.is_null() {
        return Err(Errno(EINVAL)).or_minus_one_errno();
    }
    Sys::timerfd_gettime(fd)
        .map(|spec| {
            unsafe { *curr_value = spec };
            0
        })
        .or_minus_one_errno()
}

/// See <https://man7.org/linux/man-pages/man2/timerfd_create.2.html>.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn timerfd_settime(
    fd: c_int,
    flags: c_int,
    new_value: *const itimerspec,
    old_value: *mut itimerspec,
) -> c_int {
    let Some(new_spec) = (unsafe { new_value.as_ref() }) else {
        return Err(Errno(EINVAL)).or_minus_one_errno();
    };
    let old_spec = unsafe { Out::nullable(old_value) };
    Sys::timerfd_settime(fd, flags, new_spec, old_spec)
        .map(|()| 0)
        .or_minus_one_errno()
}

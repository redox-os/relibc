//! `threads.h` implementation.
//! Based on the musl implementation, with regard for our special implementation of pthread types
//!
//! See <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/threads.h.html>.
#![allow(non_camel_case_types)]
#![allow(non_upper_case_globals)]
use super::{
    bits_limits_ptdi::PTHREAD_DESTRUCTOR_ITERATIONS,
    bits_pthread::{self, pthread_cond_t, pthread_key_t, pthread_mutex_t, pthread_mutexattr_t},
    errno::{EBUSY, EINTR, ENOMEM, ETIMEDOUT},
    pthread::{
        self, PTHREAD_MUTEX_NORMAL, PTHREAD_MUTEX_RECURSIVE, RlctCond, pthread_cond_broadcast,
        pthread_cond_destroy, pthread_cond_signal, pthread_cond_timedwait, pthread_cond_wait,
        pthread_create, pthread_detach, pthread_equal, pthread_exit, pthread_getspecific,
        pthread_join, pthread_key_create, pthread_key_delete, pthread_mutex_destroy,
        pthread_mutex_init, pthread_mutex_lock, pthread_mutex_timedlock, pthread_mutex_trylock,
        pthread_mutex_unlock, pthread_mutexattr_init, pthread_mutexattr_settype, pthread_self,
        pthread_setspecific,
    },
    sched::sched_yield,
    time::{CLOCK_REALTIME, clock_nanosleep, timespec},
};
use crate::platform::{
    ERRNO,
    types::{c_int, c_long, c_void},
};
use core::mem::MaybeUninit;

pub type thrd_t = bits_pthread::pthread_t;
pub type once_flag = bits_pthread::pthread_once_t;
pub type tss_t = bits_pthread::pthread_key_t;
pub type mtx_t = bits_pthread::pthread_mutex_t;
pub type cnd_t = bits_pthread::pthread_cond_t;

pub type thrd_start_t = extern "C" fn(*mut c_void) -> c_int;
pub type tss_dtor_t = Option<extern "C" fn(*mut c_void)>;

/// Indicates the function call was successful.
pub const thrd_success: c_int = 0;
/// Indicates the thread is busy.
pub const thrd_busy: c_int = 1;
/// Indicates the function call was unsuccessful.
pub const thrd_error: c_int = 2;
/// Indicates that memory could not be allocated.
pub const thrd_nomem: c_int = 3;
/// Indicates that a timeout occurred.
pub const thrd_timedout: c_int = 4;

/// A simple non-recursive mutex.
pub const mtx_plain: c_int = 0;
/// A recursive mutex.
pub const mtx_recursive: c_int = 1;
/// A mutex that supports timeout.
pub const mtx_timed: c_int = 2;

/// Maximum number of times that destructors will be called when a thread
/// terminates.
pub const TSS_DTOR_ITERATIONS: c_long = PTHREAD_DESTRUCTOR_ITERATIONS;

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/call_once.html>.
///
/// Uses the `once_flag` pointed to by `flag` to ensure that `init_routine` is
/// called exactly once, the first time the `call_once()`` function is called
/// with that value of `flag`.
///
/// # Safety
/// It is undefined behaviour if:
/// - the call to `init_routine` is terminated by a call to `longjmp()` or
///   `siglongjmp()`
/// - `flag` has automatic storage duration or is not initialised by
///   `ONCE_FLAG_INIT`
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call_once(flag: *mut once_flag, init_routine: extern "C" fn()) {
    unsafe {
        pthread::pthread_once(flag, init_routine);
    };
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/cnd_broadcast.html>.
///
/// Determine which threads, if any, are blocked on the condition variable
/// pointed to by `cond` and unblock all of these threads.
///
/// # Safety
/// It is undefined behaviour to call this function if `cond` is not
/// initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_broadcast(cond: *mut cnd_t) -> c_int {
    if unsafe { pthread_cond_broadcast(cond.cast::<pthread_cond_t>()) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/cnd_destroy.html>.
///
/// Release all resources used by the condition variable pointed to by `cond`.
///
/// # Safety
/// It is undefined behaviour to:
/// - call this function while `cond` is not initialised
/// - call this function while `cond` is currently blocked by other threads
/// - use `cond` after calling this function without reinitialising it with
///   `cnd_init()` first
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_destroy(cond: *mut cnd_t) {
    unsafe { pthread_cond_destroy(cond.cast::<pthread_cond_t>()) };
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/cnd_init.html>.
///
/// Initialised a condition variable.
///
/// # Safety
/// It is undefined behaviour to call this function if `cond` has already been
/// initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_init(cond: *mut cnd_t) -> c_int {
    unsafe {
        cond.cast::<RlctCond>().write(RlctCond::new());
    }
    thrd_success
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/cnd_signal.html>.
///
/// Determine which threads, if any, are blocked on the condition variable
/// pointed to by `cond` and unblock at least one of these threads.
///
/// # Safety
/// It is undefined behaviour to call this function if `cond` is not
/// initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_signal(cond: *mut cnd_t) -> c_int {
    if unsafe { pthread_cond_signal(cond.cast::<pthread_cond_t>()) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/cnd_timedwait.html>.
///
/// Atomically unlocks the mutex pointed to by `mtx` and block until the
/// condition variable pointed to by `cond` is signaled by a call to
/// `cnd_signal()` or to `cnd_broadcast()`, or until after the `TIME_UTC`-based
/// calendar time pointed to by `ts`, or until it is unblocked due to an
/// unspecified reason.
///
/// # Safety
/// It is undefined behaviour to call this function if:
/// - `cond` is uninitialised
/// - `mtx` is uninitialised
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_timedwait(
    cond: *mut cnd_t,
    mtx: *mut mtx_t,
    ts: *const timespec,
) -> c_int {
    ERRNO.set(0);
    let ret = unsafe {
        pthread_cond_timedwait(
            cond.cast::<pthread_cond_t>(),
            mtx.cast::<pthread_mutex_t>(),
            ts,
        )
    };
    let new_errno = ERRNO.get();
    match ret {
        0 => thrd_success,
        _ if new_errno == ETIMEDOUT => thrd_timedout,
        _ => thrd_error,
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/cnd_wait.html>.
///
/// Atomically unlocks the mutex pointed to by `mtx` and block until the
/// condition variable pointed to by `cond` is signaled by a call to
/// `cnd_signal()` or to `cnd_broadcast()`, or until it is unblocked due to an
/// unspecified reason.
///
/// # Safety
/// It is undefined behaviour to call this function if:
/// - `cond` is uninitialised
/// - `mtx` is uninitialised
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_wait(cond: *mut cnd_t, mtx: *mut mtx_t) -> c_int {
    if unsafe { pthread_cond_wait(cond.cast::<pthread_cond_t>(), mtx.cast::<pthread_mutex_t>()) }
        == 0
    {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/mtx_destroy.html>.
///
/// Releases any resources used by the mutex pointed to by `mtx`.
///
/// # Safety
/// It is undefined behaviour if:
/// - `mtx` is not initialised
/// - `mtx` is used after this function but before being reinitialised by
///   `mtx_init()`
/// - `mtx` is currently locked
/// - another thread is attempting to lock `mtx`
/// - another thread is calling `cnd_timedwait()` or `cnd_wait()` on `mtx`
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_destroy(mtx: *mut mtx_t) {
    unsafe {
        pthread_mutex_destroy(mtx.cast::<pthread_mutex_t>());
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/mtx_init.html>.
///
/// Initialises a mutex object with properties indicated by `ty`.
///
/// # Safety
/// It is undefined behaviour if `mtx` is already initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_init(mtx: *mut mtx_t, ty: c_int) -> c_int {
    let mut attr = MaybeUninit::<pthread_mutexattr_t>::uninit();
    unsafe {
        pthread_mutexattr_init(attr.as_mut_ptr());
    }
    let mut attr = unsafe { attr.assume_init() };

    let _ = unsafe {
        pthread_mutexattr_settype(
            &raw mut attr,
            if ty & mtx_recursive == mtx_recursive {
                PTHREAD_MUTEX_RECURSIVE
            } else {
                PTHREAD_MUTEX_NORMAL
            },
        )
    };
    if unsafe { pthread_mutex_init(mtx.cast::<pthread_mutex_t>(), &raw const attr) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/mtx_lock.html>.
///
/// Blocks until it locks the mutex pointed to by `mtx`.
///
/// # Safety
/// It is undefined behaviour if `mtx` is not initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_lock(mtx: *mut mtx_t) -> c_int {
    if unsafe { pthread_mutex_lock(mtx.cast::<pthread_mutex_t>()) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/mtx_timedlock.html>.
///
/// Blocks until it locks the mutex pointed to by `mtx` or until after the
/// `TIME_UTC`-based calendar time pointed to by `ts`.
///
/// # Safety
/// It is undefined behaviour if `mtx` is not initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_timedlock(mtx: *mut mtx_t, ts: &timespec) -> c_int {
    ERRNO.set(0);
    let ret = unsafe { pthread_mutex_timedlock(mtx.cast::<pthread_mutex_t>(), ts) };
    let new_errno = ERRNO.get();
    match ret {
        0 => thrd_success,
        _ if new_errno == ETIMEDOUT => thrd_timedout,
        _ => thrd_error,
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/mtx_trylock.html>.
///
/// Endeavors to lock the mutex pointed to by `mtx`. If the mutex is already
/// locked (by any thread, including the current thread), the function shall
/// return without blocking. If the mutex is recursive and the mutex is
/// currently owned by the calling thread, the mutex lock count shall be
/// incremented by one and the `mtx_trylock()` function shall immediately
/// return success.
///
/// # Safety
/// It is undefined behaviour if `mtx` is not initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_trylock(mtx: *mut mtx_t) -> c_int {
    ERRNO.set(0);
    let ret = unsafe { pthread_mutex_trylock(mtx.cast::<pthread_mutex_t>()) };
    let new_errno = ERRNO.get();
    match ret {
        0 => thrd_success,
        _ if new_errno == EBUSY => thrd_busy,
        _ => thrd_error,
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/mtx_unlock.html>.
///
/// Unlocks the mutex pointed to by `mtx`.
///
/// # Safety
/// It is undefined behaviour if `mtx` is not initialised.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_unlock(mtx: *mut mtx_t) -> c_int {
    if unsafe { pthread_mutex_unlock(mtx.cast::<pthread_mutex_t>()) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_create.html>.
///
/// Creates a new thread executing `func(arg)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_create(
    thr: *mut thrd_t,
    func: thrd_start_t,
    arg: *mut c_void,
) -> c_int {
    ERRNO.set(0);
    let ret = unsafe {
        pthread_create(
            thr,
            core::ptr::null(),
            #[expect(clippy::missing_transmute_annotations, reason = "too verbose")]
            core::mem::transmute::<_, extern "C" fn(*mut c_void) -> *mut c_void>(func),
            arg,
        )
    };
    let new_errno = ERRNO.get();
    match ret {
        0 => thrd_success,
        _ if new_errno == ENOMEM => thrd_nomem,
        _ => thrd_error,
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_current.html>.
///
/// Returns the thread ID of the thread that called it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_current() -> thrd_t {
    unsafe { pthread_self() }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_detach.html>.
///
/// Changes the thread `thr` from joinable to detached, indicating to the
/// implementation that any resources allocated to the thread can be reclaimed
/// when that thread terminates.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_detach(thr: thrd_t) -> c_int {
    if unsafe { pthread_detach(thr) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_equal.html>.
///
/// Determines whether the thread identified by `thr0` refers to the thread
/// identified by `thr1`.
///
/// # Safety
/// It is undefined behaviour if either `thr0` or `thr1` is not a valid thread
/// ID.
#[unsafe(no_mangle)]
pub extern "C" fn thrd_equal(thr0: thrd_t, thr1: thrd_t) -> c_int {
    pthread_equal(thr0, thr1)
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_exit.html>.
///
/// For every thread-specific storage key which was created with a non-null
/// destructor and for which the value is non-null, `thrd_exit()` shall set
/// the value associated with the key to a null pointer value and then invoke
/// the destructor with its previous value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_exit(res: c_int) -> ! {
    unsafe { pthread_exit(res as *mut c_void) }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_join.html>.
///
/// Joins the thread identified by `thr` with the current thread by blocking
/// until the other thread has terminated.
///
/// # Safety
/// It is undefined behaviour if:
/// - `thr` refers to the calling thread
/// - `thr` refers to a thread that was created using `pthread_create()` or via
///   a `SIGEV_THREAD` notification and the thread terminates, or has already
///   terminated, by returning from its start routine
/// - `thr` refers to a thread that terminates, or has already terminated, by
///   calling `pthread_exit()` or by being cancelled
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_join(thr: thrd_t, res: *mut c_int) -> c_int {
    if unsafe { pthread_join(thr, res.cast::<*mut c_void>()) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_sleep.html>.
///
/// Suspends execution of the calling thread until either the interval
/// specified by `duration` has elapsed or a signal is delivered to the
/// calling thread whose action is to invoke a signal-catching function or to
/// terminate the process.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_sleep(duration: &timespec, remaining: *mut timespec) -> c_int {
    ERRNO.set(0);
    let ret = clock_nanosleep(CLOCK_REALTIME, 0, duration, remaining);
    let new_errno = ERRNO.get();
    match ret {
        0 => 0,
        -1 if new_errno == EINTR => -1,
        _ => -2,
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/thrd_yield.html>.
///
/// Forces the running thread to relinquish the processor until it again
/// becomes the head of its thread list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_yield() {
    sched_yield();
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/tss_create.html>.
///
/// Creates a thread-specific storage pointer with destructor `dtor`, which
/// can be null.
///
/// # Safety
/// It is undefined behaviour to call this function from within a destructor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tss_create(tss: *mut tss_t, dtor: tss_dtor_t) -> c_int {
    if unsafe { pthread_key_create(tss.cast::<pthread_key_t>(), dtor) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/tss_delete.html>.
///
/// Releases any resources used by the thread-specific storage identified by
/// `key`.
///
/// # Safety
/// It is undefined behaviour to use `key` after calling this function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tss_delete(key: tss_t) {
    // note: tss_t is a transparent type alias to pthread_key_t
    unsafe {
        pthread_key_delete(key);
    }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/tss_get.html>.
///
/// Returns the value for the current thread held in the thread-specific
/// storage identified by `key`.
///
/// # Safety
/// It is undefined behaviour to call this function if `key` has already been
/// used in a call to `tss_delete()`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tss_get(key: tss_t) -> *mut c_void {
    // note: tss_t is a transparent type alias to pthread_key_t
    unsafe { pthread_getspecific(key) }
}

/// See <https://pubs.opengroup.org/onlinepubs/9799919799/functions/tss_set.html>.
///
/// Sets the value for the current thread held in the thread-specific storage
/// identified by `key` to `val`.
///
/// # Safety
/// It is undefined behaviour to call this function if `key` has already been
/// used in a call to `tss_delete()`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tss_set(key: tss_t, val: *mut c_void) -> c_int {
    // note: tss_t is a transparent type alias to pthread_key_t
    if unsafe { pthread_setspecific(key, val) } == 0 {
        thrd_success
    } else {
        thrd_error
    }
}

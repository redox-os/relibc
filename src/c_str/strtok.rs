use crate::c_str::{Kind, NulStr};

pub unsafe fn strto_token<T: Kind>(
    s: *mut T::C,
    delim: NulStr<'_, T>,
    state: &mut *mut T::C,
) -> *mut T::C {
    // musl returns null if both s and state are null, it sets s to state otherwise
    let mut cur = if s.is_null() {
        if (*state).is_null() {
            return core::ptr::null_mut();
        }
        *state
    } else {
        s
    };

    // Skip leading delimiters
    let skip = unsafe { NulStr::<T>::from_ptr(cur) }.span(delim, false);
    cur = unsafe { cur.add(skip) };

    let token = unsafe { NulStr::<T>::from_ptr(cur) };
    if token.is_empty() {
        *state = core::ptr::null_mut();
        return core::ptr::null_mut();
    }

    // Find next delimiter
    match token.find_any(delim) {
        Some(end) => {
            let end_ptr = end.as_ptr().cast_mut();
            unsafe {
                *end_ptr = T::r2c(T::NUL);
                *state = end_ptr.add(1);
            }
        }
        None => *state = core::ptr::null_mut(),
    }

    cur
}

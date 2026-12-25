use core::ffi::c_char;

use crate::c_str::Kind;

/// Trait to implement locales across the crate
pub trait Locale {
    // LC_NUMERIC
    fn decimal_point(&self) -> &[u8] {
        b"."
    }
    fn thousands_sep(&self) -> &[u8] {
        b""
    }
    fn grouping(&self) -> &[c_char] {
        &[]
    }

    // LC_MONETARY
    fn int_curr_symbol(&self) -> &[u8] {
        b""
    }
    fn currency_symbol(&self) -> &[u8] {
        b""
    }
    fn mon_decimal_point(&self) -> &[u8] {
        b""
    }
    fn mon_thousands_sep(&self) -> &[u8] {
        b""
    }
    fn mon_grouping(&self) -> &[c_char] {
        &[]
    }
    fn positive_sign(&self) -> &[u8] {
        b""
    }
    fn negative_sign(&self) -> &[u8] {
        b""
    }

    fn int_frac_digits(&self) -> c_char {
        c_char::MAX
    }
    fn frac_digits(&self) -> c_char {
        c_char::MAX
    }
    fn p_cs_precedes(&self) -> c_char {
        c_char::MAX
    }
    fn p_sep_by_space(&self) -> c_char {
        c_char::MAX
    }
    fn n_cs_precedes(&self) -> c_char {
        c_char::MAX
    }
    fn n_sep_by_space(&self) -> c_char {
        c_char::MAX
    }
    fn p_sign_posn(&self) -> c_char {
        c_char::MAX
    }
    fn n_sign_posn(&self) -> c_char {
        c_char::MAX
    }
    fn int_p_cs_precedes(&self) -> c_char {
        c_char::MAX
    }
    fn int_p_sep_by_space(&self) -> c_char {
        c_char::MAX
    }
    fn int_n_cs_precedes(&self) -> c_char {
        c_char::MAX
    }
    fn int_n_sep_by_space(&self) -> c_char {
        c_char::MAX
    }
    fn int_p_sign_posn(&self) -> c_char {
        c_char::MAX
    }
    fn int_n_sign_posn(&self) -> c_char {
        c_char::MAX
    }

    /// See [`crate::header::ctype::tolower`].
    fn to_lower(&self, c: u8) -> u8 {
        c.to_ascii_lowercase()
    }
    /// See [`crate::header::string::strcoll`].
    fn strcoll(&self, s1: &[u8], s2: &[u8]) -> core::cmp::Ordering {
        s1.cmp(s2)
    }
    /// See [`crate::header::string::strxfrm`].
    fn strxfrm(&self, dst: &mut [u8], src: &[u8]) -> usize {
        if src.len() < dst.len() {
            dst[..src.len()].copy_from_slice(src);
            dst[src.len()] = 0;
        }
        src.len()
    }
    /// See [`crate::header::wctype::towlower`].
    fn to_wlower(&self, c: u32) -> u32 {
        crate::header::wctype::towlower(c)
    }
    /// See [`crate::header::wchar::wcscoll`].
    fn wcscoll(&self, s1: &[u32], s2: &[u32]) -> core::cmp::Ordering {
        s1.cmp(s2)
    }
    /// See [`crate::header::wchar::wcsxfrm`].
    fn wcsxfrm(&self, dst: &mut [u32], src: &[u32]) -> usize {
        if src.len() < dst.len() {
            dst[..src.len()].copy_from_slice(src);
            dst[src.len()] = 0;
        }
        src.len()
    }
    fn ignore_case_eq<K>(&self, c: K::Char, e: u8) -> bool
    where
        K: Kind,
    {
        if K::IS_THIN_NOT_WIDE {
            let Ok(c) = u8::try_from(c.into()) else {
                return false;
            };
            self.to_lower(c) == self.to_lower(e)
        } else {
            self.to_wlower(c.into()) == self.to_wlower(u32::from(e))
        }
    }
}

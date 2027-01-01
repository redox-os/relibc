use crate::c_str::Kind;
use core::ffi::c_char;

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
    /// See [`crate::header::wctype::towlower`].
    fn to_wlower(&self, c: u32) -> u32 {
        crate::header::wctype::towlower(c)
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

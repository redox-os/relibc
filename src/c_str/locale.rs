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
}

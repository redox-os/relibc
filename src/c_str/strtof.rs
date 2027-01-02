use core::ops::{AddAssign, Div, Mul, MulAssign};

use crate::{
    c_str::{Kind, Locale, NulStr},
    out::Out,
};

/// Internal trait around floats, which are implemented for [`f32`] and [`f64`]
pub trait Float: Copy + AddAssign + Mul<Output = Self> + MulAssign + Div<Output = Self> {
    const ZERO: Self;
    const ONE: Self;
    const NEG_ONE: Self;
    const INFINITY: Self;
    const NAN: Self;

    fn from_u32(v: u32) -> Self;
    fn from_u128(v: u128) -> Self;
}

impl Float for f32 {
    const ZERO: Self = 0.0;
    const ONE: Self = 1.0;
    const NEG_ONE: Self = -1.0;
    const INFINITY: Self = Self::INFINITY;
    const NAN: Self = Self::NAN;

    #[expect(clippy::cast_precision_loss)]
    fn from_u32(v: u32) -> Self {
        v as Self
    }
    #[expect(clippy::cast_precision_loss)]
    fn from_u128(v: u128) -> Self {
        v as Self
    }
}

impl Float for f64 {
    const ZERO: Self = 0.0;
    const ONE: Self = 1.0;
    const NEG_ONE: Self = -1.0;
    const INFINITY: Self = Self::INFINITY;
    const NAN: Self = Self::NAN;

    fn from_u32(v: u32) -> Self {
        Self::from(v)
    }
    #[expect(clippy::cast_precision_loss)]
    fn from_u128(v: u128) -> Self {
        v as Self
    }
}

pub fn strto_float<T: Float, K: Kind, L: Locale + ?Sized>(
    mut s: NulStr<'_, K>,
    endptr: Option<Out<*mut K::C>>,
    locale: &L,
) -> T {
    s = s.trim_start_whitespace();

    let mut result = T::ZERO;
    let mut exponent: Option<T> = None;
    let mut radix = 10;

    let result_sign = if let Some(rest) = s.strip_ascii_prefix(b"-") {
        s = rest;
        T::NEG_ONE
    } else if let Some(rest) = s.strip_ascii_prefix(b"+") {
        s = rest;
        T::ONE
    } else {
        T::ONE
    };

    // detect NaN, Inf
    if let Some(rest) = s.strip_ascii_prefix_with(b"inf", |c, e| locale.ignore_case_eq::<K>(c, e)) {
        result = T::INFINITY;
        s = rest;
    } else if let Some(rest) =
        s.strip_ascii_prefix_with(b"nan", |c, e| locale.ignore_case_eq::<K>(c, e))
    {
        // we cannot signal negative NaN in LLVM backed languages
        // https://github.com/rust-lang/rust/issues/73328 , https://github.com/rust-lang/rust/issues/81261
        result = T::NAN;
        s = rest;
    } else {
        if let Some(rest) = s.strip_ascii_prefix(b"0x") {
            s = rest;
            radix = 16;
        }

        let radix_f = T::from_u32(radix);

        while let Some((first_char, rest)) = s.split_first_char()
            && let Some(digit) = first_char.to_digit(radix)
        {
            result *= radix_f;
            result += T::from_u32(digit);
            s = rest;
        }

        if let Some(rest) = s.strip_ascii_prefix(locale.decimal_point()) {
            s = rest;

            let mut i = T::ONE;
            while let Some((first_char, after)) = s.split_first_char()
                && let Some(digit) = first_char.to_digit(radix)
            {
                i *= radix_f;
                result += T::from_u32(digit) / i;
                s = after;
            }
        }

        let s_before_exponent = s;

        exponent = if let Some((first, remainder)) = s.split_first_char() {
            match (first, radix) {
                ('e' | 'E', 10) | ('p' | 'P', 16) => {
                    s = remainder;

                    let is_exponent_positive = if let Some(rest) = s.strip_ascii_prefix(b"-") {
                        s = rest;
                        false
                    } else if let Some(rest) = s.strip_ascii_prefix(b"+") {
                        s = rest;
                        true
                    } else {
                        true
                    };

                    // Exponent digits are always in base 10.
                    if let Some(first_char) = s.first_char()
                        && first_char.is_ascii_digit()
                    {
                        let mut exponent_value = 0;

                        while let Some((first_char, after)) = s.split_first_char()
                            && let Some(digit) = first_char.to_digit(10)
                        {
                            exponent_value *= 10;
                            exponent_value += digit;
                            s = after;
                        }

                        let exponent_base = match radix {
                            10 => 10u128,
                            16 => 2u128,
                            _ => unreachable!(),
                        };

                        let pow = T::from_u128(exponent_base.pow(exponent_value));
                        if is_exponent_positive {
                            Some(pow)
                        } else {
                            Some(T::ONE / pow)
                        }
                    } else {
                        s = s_before_exponent;
                        None
                    }
                }
                _ => None,
            }
        } else {
            None
        };
    }

    if let Some(mut end) = endptr {
        // This is stupid, but apparently strto* functions want
        // const input but mut output, yet the man page says
        // "stores the address of the first invalid character in *endptr"
        // so obviously it doesn't want us to clone it.
        end.write(s.as_ptr().cast_mut());
    }

    if let Some(exponent) = exponent {
        result_sign * result * exponent
    } else {
        result_sign * result
    }
}

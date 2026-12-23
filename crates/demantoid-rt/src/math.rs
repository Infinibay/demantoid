//! Float64 math, float parse/format, bitwise intrinsics, and parallel reduction combiners.

use core::ffi::c_char;

use crate::string::{
    dm_str_trim, dm_string_from_bytes, dm_string_from_static, DmStr, DmString,
};

// ==================== Float64 Math ====================

#[no_mangle]
pub extern "C" fn dm_f64_sqrt(x: f64) -> f64 {
    x.sqrt()
}

#[no_mangle]
pub extern "C" fn dm_f64_cbrt(x: f64) -> f64 {
    x.cbrt()
}

#[no_mangle]
pub extern "C" fn dm_f64_sin(x: f64) -> f64 {
    x.sin()
}

#[no_mangle]
pub extern "C" fn dm_f64_cos(x: f64) -> f64 {
    x.cos()
}

#[no_mangle]
pub extern "C" fn dm_f64_tan(x: f64) -> f64 {
    x.tan()
}

#[no_mangle]
pub extern "C" fn dm_f64_atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}

#[no_mangle]
pub extern "C" fn dm_f64_exp(x: f64) -> f64 {
    x.exp()
}

#[no_mangle]
pub extern "C" fn dm_f64_ln(x: f64) -> f64 {
    x.ln()
}

#[no_mangle]
pub extern "C" fn dm_f64_log2(x: f64) -> f64 {
    x.log2()
}

#[no_mangle]
pub extern "C" fn dm_f64_log10(x: f64) -> f64 {
    x.log10()
}

#[no_mangle]
pub extern "C" fn dm_f64_pow(a: f64, b: f64) -> f64 {
    a.powf(b)
}

#[no_mangle]
pub extern "C" fn dm_f64_floor(x: f64) -> f64 {
    x.floor()
}

#[no_mangle]
pub extern "C" fn dm_f64_ceil(x: f64) -> f64 {
    x.ceil()
}

#[no_mangle]
pub extern "C" fn dm_f64_round(x: f64) -> f64 {
    x.round()
}

#[no_mangle]
pub extern "C" fn dm_f64_abs(x: f64) -> f64 {
    x.abs()
}

#[no_mangle]
pub extern "C" fn dm_f64_fmod(a: f64, b: f64) -> f64 {
    a % b
}

#[no_mangle]
pub extern "C" fn dm_f64_is_nan(x: f64) -> bool {
    x.is_nan()
}

#[no_mangle]
pub extern "C" fn dm_f64_is_finite(x: f64) -> bool {
    x.is_finite()
}

// ==================== Float64 Parse & Format ====================

/// Format `f64` matching C `printf("%.6g", v)` semantics (locale-independent).
pub(crate) fn format_f64_g6(v: f64) -> String {
    if v.is_nan() {
        return "nan".to_string();
    }
    if v.is_infinite() {
        return if v.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    if v == 0.0 {
        return if v.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }

    // Format with 5 decimal places in scientific notation (= 6 significant digits).
    let sci = format!("{:.5e}", v);
    let (mantissa, exp_str) = match sci.split_once('e') {
        Some(parts) => parts,
        None => return sci,
    };
    let exp: i32 = exp_str.parse().unwrap_or(0);

    let (neg, unsigned_mant) = if let Some(rest) = mantissa.strip_prefix('-') {
        (true, rest)
    } else {
        (false, mantissa)
    };

    // Strip decimal point to get the 6 significant digits.
    let digits: String = unsigned_mant.chars().filter(|&c| c != '.').collect();

    let mut out = String::with_capacity(24);
    if neg {
        out.push('-');
    }

    // C %.6g uses fixed format when -4 <= exp < 6, otherwise scientific.
    if (-4..6).contains(&exp) {
        if exp >= 0 {
            let int_digits = (exp + 1) as usize;
            let bytes = digits.as_bytes();
            if int_digits >= bytes.len() {
                out.push_str(&digits);
                for _ in 0..(int_digits - bytes.len()) {
                    out.push('0');
                }
            } else {
                out.push_str(&digits[..int_digits]);
                let frac = digits[int_digits..].trim_end_matches('0');
                if !frac.is_empty() {
                    out.push('.');
                    out.push_str(frac);
                }
            }
        } else {
            out.push_str("0.");
            for _ in 0..((-exp - 1) as usize) {
                out.push('0');
            }
            let trimmed = digits.trim_end_matches('0');
            out.push_str(trimmed);
        }
    } else {
        let first = &digits[..1];
        let rest = digits[1..].trim_end_matches('0');
        out.push_str(first);
        if !rest.is_empty() {
            out.push('.');
            out.push_str(rest);
        }
        out.push('e');
        if exp >= 0 {
            out.push('+');
            if exp < 10 {
                out.push('0');
            }
            out.push_str(&exp.to_string());
        } else {
            out.push('-');
            let abs_e = -exp;
            if abs_e < 10 {
                out.push('0');
            }
            out.push_str(&abs_e.to_string());
        }
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_parse_f64(s: *const DmStr) -> f64 {
    if s.is_null() {
        return 0.0;
    }
    let t = dm_str_trim(*s);
    let bytes = t.as_slice();
    if bytes.is_empty() {
        return 0.0;
    }
    // Extract the leading ASCII float prefix (ignoring numeric `_` separators) into a
    // stack buffer (spilling to Vec only if > 128 bytes) so multi-byte UTF-8 never slices
    // mid-char and long decimal/scientific literals are never truncated.
    let mut stack_buf = [0u8; 128];
    let mut heap_buf: Option<Vec<u8>> = None;
    let mut n = 0usize;
    let mut has_alpha = false;
    for &b in bytes {
        if b == b'_' {
            continue;
        }
        if b.is_ascii_digit()
            || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E')
            || b.is_ascii_alphabetic()
        {
            if b.is_ascii_alphabetic() && !matches!(b, b'e' | b'E') {
                has_alpha = true;
            }
            if let Some(ref mut v) = heap_buf {
                v.push(b);
            } else if n < stack_buf.len() {
                stack_buf[n] = b;
                n += 1;
            } else {
                let mut v = Vec::with_capacity(bytes.len());
                v.extend_from_slice(&stack_buf[..n]);
                v.push(b);
                heap_buf = Some(v);
            }
        } else {
            break;
        }
    }
    let slice: &[u8] = match &heap_buf {
        Some(v) => v.as_slice(),
        None => &stack_buf[..n],
    };
    if slice.is_empty() {
        return 0.0;
    }
    let Ok(text) = core::str::from_utf8(slice) else {
        return 0.0;
    };
    if let Ok(v) = text.parse::<f64>() {
        return v;
    }
    // Match C strtod prefix-parsing behavior for trailing ASCII letters (e.g. "3.5px").
    if has_alpha || slice.len() > 1 {
        for end in (1..slice.len()).rev() {
            if let Ok(v) = text[..end].parse::<f64>() {
                return v;
            }
        }
    }
    0.0
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_f64_format(out: *mut DmString, v: f64, prec: i32) {
    if out.is_null() {
        return;
    }
    let prec = prec.clamp(0, 18);
    let formatted = if v.is_nan() {
        "nan".to_string()
    } else if v.is_infinite() {
        if v.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        }
    } else {
        format!("{:.*}", prec as usize, v)
    };
    if formatted.is_empty() {
        *out = dm_string_from_static(c"".as_ptr(), 0);
    } else {
        *out = dm_string_from_bytes(formatted.as_ptr() as *const c_char, formatted.len());
    }
}

// ==================== Bitwise Hardware Ops ====================

#[no_mangle]
pub extern "C" fn dm_u64_popcount(x: u64) -> u64 {
    x.count_ones() as u64
}

#[no_mangle]
pub extern "C" fn dm_u64_clz(x: u64) -> u64 {
    x.leading_zeros() as u64
}

#[no_mangle]
pub extern "C" fn dm_u64_ctz(x: u64) -> u64 {
    x.trailing_zeros() as u64
}

#[no_mangle]
pub extern "C" fn dm_u64_bswap(x: u64) -> u64 {
    x.swap_bytes()
}

#[no_mangle]
pub extern "C" fn dm_u32_bswap(x: u32) -> u32 {
    x.swap_bytes()
}

// ==================== Parallel Reduction Combiners ====================

#[no_mangle]
pub extern "C" fn dm_combine_add_i64(a: i64, b: i64) -> i64 {
    a.wrapping_add(b)
}

#[no_mangle]
pub extern "C" fn dm_combine_mul_i64(a: i64, b: i64) -> i64 {
    a.wrapping_mul(b)
}

#[no_mangle]
pub extern "C" fn dm_combine_min_i64(a: i64, b: i64) -> i64 {
    if a < b {
        a
    } else {
        b
    }
}

#[no_mangle]
pub extern "C" fn dm_combine_max_i64(a: i64, b: i64) -> i64 {
    if a > b {
        a
    } else {
        b
    }
}

#[no_mangle]
pub extern "C" fn dm_combine_add_f64(a: f64, b: f64) -> f64 {
    a + b
}

#[no_mangle]
pub extern "C" fn dm_combine_mul_f64(a: f64, b: f64) -> f64 {
    a * b
}

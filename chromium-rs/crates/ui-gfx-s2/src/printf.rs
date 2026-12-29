// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `printf` conversions that the `ToString` functions use. The C++ code
//! formats with `base::StringPrintf`, which follows the C library.

/// Removes the zeros after the decimal point, and the point if nothing is
/// left after it. Strings without a point are returned unchanged.
fn strip_trailing_zeros(text: String) -> String {
    if !text.contains('.') {
        return text;
    }
    let trimmed = text.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_string()
}

/// `%g` with the given precision, as the C library prints it.
pub fn format_g_precision(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan".to_string()
        } else {
            "nan".to_string()
        };
    }
    if value.is_infinite() {
        return if value < 0.0 {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    let significant = precision.max(1);
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }
    // The exponent after rounding to `significant` digits decides the style.
    let scientific = format!("{:.*e}", significant - 1, value);
    let (mantissa, exponent) = match scientific.split_once('e') {
        Some(parts) => parts,
        None => return scientific,
    };
    let exponent: i64 = exponent.parse().unwrap_or(0);
    if exponent >= -4 && exponent < significant as i64 {
        let decimals = (significant as i64 - 1 - exponent).max(0) as usize;
        strip_trailing_zeros(format!("{:.*}", decimals, value))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!(
            "{}e{}{:02}",
            strip_trailing_zeros(mantissa.to_string()),
            sign,
            exponent.abs()
        )
    }
}

/// `%g`, which is six significant digits.
pub fn format_g(value: f64) -> String {
    format_g_precision(value, 6)
}

// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/logging.{h,cc}`.

use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;

/// Formats `value` the way C++ `std::ostream` does for a `float` with the
/// default settings: `%g` with 6 significant digits.
pub(crate) fn format_float_like_ostream(value: f32) -> String {
    format_general(f64::from(value), 6)
}

/// `%g` formatting with `precision` significant digits (`precision` >= 1).
fn format_general(value: f64, precision: usize) -> String {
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
    let precision = precision.max(1);
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }
    // The exponent after rounding to `precision` significant digits.
    let sci = format!("{:.*e}", precision - 1, value);
    let (mantissa, exp_text) = match sci.split_once('e') {
        Some(parts) => parts,
        None => return sci,
    };
    let exponent: i64 = exp_text.parse().unwrap_or(0);
    if exponent < -4 || exponent >= precision as i64 {
        let mantissa = strip_trailing_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{}e{}{:02}", mantissa, sign, exponent.unsigned_abs());
    }
    let decimals = (precision as i64 - 1 - exponent).max(0) as usize;
    let fixed = format!("{:.*}", decimals, value);
    strip_trailing_zeros(&fixed)
}

/// Removes the zeros after the decimal point, and the point if nothing is left.
fn strip_trailing_zeros(text: &str) -> String {
    if !text.contains('.') {
        return text.to_string();
    }
    let trimmed = text.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_string()
}

/// `PredictionResultToDebugString`: the timestamp and each result value.
pub fn prediction_result_to_debug_string(prediction_result: &PredictionResult) -> String {
    let mut debug_string = format!(
        "PredictionResult: timestamp: {}",
        prediction_result.timestamp_us()
    );
    for (i, value) in prediction_result.result.iter().enumerate() {
        debug_string.push_str(&format!(
            " result {}: {}",
            i,
            format_float_like_ostream(*value)
        ));
    }
    debug_string
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_formatting_matches_ostream_default() {
        assert_eq!(format_float_like_ostream(0.0), "0");
        assert_eq!(format_float_like_ostream(1.0), "1");
        assert_eq!(format_float_like_ostream(0.5), "0.5");
        assert_eq!(format_float_like_ostream(0.1234567), "0.123457");
        assert_eq!(format_float_like_ostream(123456789.0), "1.23457e+08");
        assert_eq!(format_float_like_ostream(0.0001), "0.0001");
        assert_eq!(format_float_like_ostream(0.00001), "1e-05");
        assert_eq!(format_float_like_ostream(-2.5), "-2.5");
    }

    #[test]
    fn debug_string_lists_timestamp_and_results() {
        let result = PredictionResult {
            timestamp_us: Some(42),
            result: vec![0.5, 1.0],
            ..Default::default()
        };
        assert_eq!(
            prediction_result_to_debug_string(&result),
            "PredictionResult: timestamp: 42 result 0: 0.5 result 1: 1"
        );
    }

    #[test]
    fn debug_string_without_results() {
        let result = PredictionResult::default();
        assert_eq!(
            prediction_result_to_debug_string(&result),
            "PredictionResult: timestamp: 0"
        );
    }
}

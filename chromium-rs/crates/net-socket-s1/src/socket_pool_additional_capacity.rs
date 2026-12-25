// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_pool_additional_capacity.h`.
//!
//! The header declares the constructors and the expandability methods. Their
//! bodies are in `socket_pool_additional_capacity.cc`, which is not in any
//! slice yet, so they are not here. This file has the type, the fields, the
//! getter and the text form.

use std::fmt;

/// Whether a pool may open sockets beyond its soft cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketPoolExpandability {
    Uncapped,
    Capped,
}

/// The extra sockets a pool may open beyond its soft cap.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SocketPoolAdditionalCapacity {
    base: f64,
    capacity: usize,
    minimum: f64,
    noise: f64,
}

impl SocketPoolAdditionalCapacity {
    /// The number of additional sockets.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

/// Formats `value` the way C's `%e` does, with six digits after the point and
/// an exponent of at least two digits.
fn format_c_exponent(value: f64) -> String {
    // The C library spells these in lower case, and keeps the sign of zero.
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value == 0.0 {
        return format!("{sign}0.000000e+00");
    }
    let magnitude = value.abs();
    let mut exponent = magnitude.log10().floor() as i32;
    let mut mantissa = magnitude / 10f64.powi(exponent);
    // Rounding to six digits can make the mantissa 10, which needs one more step.
    if format!("{mantissa:.6}").starts_with("10") {
        exponent += 1;
        mantissa = magnitude / 10f64.powi(exponent);
    }
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{mantissa:.6}e{exponent_sign}{:02}", exponent.abs())
}

impl fmt::Display for SocketPoolAdditionalCapacity {
    /// The text form, as the C++ `explicit operator std::string` gives it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SocketPoolAdditionalCapacity(base:{},capacity:{},minimum:{},noise:{})",
            format_c_exponent(self.base),
            self.capacity,
            format_c_exponent(self.minimum),
            format_c_exponent(self.noise),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_form_matches_printf_e() {
        let capacity = SocketPoolAdditionalCapacity {
            base: 1.5,
            capacity: 3,
            minimum: 0.0,
            noise: -0.00025,
        };
        assert_eq!(
            capacity.to_string(),
            "SocketPoolAdditionalCapacity(base:1.500000e+00,capacity:3,minimum:0.000000e+00,noise:-2.500000e-04)"
        );
    }

    #[test]
    fn rounding_carries_into_exponent() {
        assert_eq!(format_c_exponent(9.9999999), "1.000000e+01");
    }

    #[test]
    fn special_values_match_printf_e() {
        assert_eq!(format_c_exponent(f64::NAN), "nan");
        assert_eq!(format_c_exponent(f64::INFINITY), "inf");
        assert_eq!(format_c_exponent(f64::NEG_INFINITY), "-inf");
        assert_eq!(format_c_exponent(-0.0), "-0.000000e+00");
        assert_eq!(format_c_exponent(-1.0), "-1.000000e+00");
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/ml_number.h` and `.cc`.
//!
//! The C++ class stores a `std::variant<double, int64_t, uint64_t>`. Every
//! accessor converts that value with `base::saturated_cast`, which clamps to
//! the range of the target type, maps NaN to 0 for integer targets, and rounds
//! `float` targets to the nearest value (overflow gives `FLT_MAX`).
//!
//! The half-precision conversions replace `third_party/fp16`. That header is
//! not in the source tree, so the two conversions are written here from the
//! IEEE 754 binary16 rules that the library implements.

use services_webnn_s2::operand_descriptor::OperandDataType;

/// The variant of `MLNumber::number_`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stored {
    Float(f64),
    Signed(i64),
    Unsigned(u64),
}

/// `MLNumber::BaseType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseType {
    FloatingPoint,
    SignedInteger,
    UnsignedInteger,
}

/// `webnn::MLNumber`. Holds a double, a signed 64-bit integer or an unsigned
/// 64-bit integer, and converts it to the other types on request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MLNumber {
    number: Stored,
}

impl Default for MLNumber {
    /// `MLNumber(mojo::DefaultConstruct::Tag)`: the value 0.0 for Mojo
    /// deserialization.
    fn default() -> Self {
        Self {
            number: Stored::Float(0.0),
        }
    }
}

impl MLNumber {
    /// `MLNumber::FromFloat64`.
    pub fn from_float64(number: f64) -> Self {
        Self {
            number: Stored::Float(number),
        }
    }

    /// `MLNumber::FromInt64`.
    pub fn from_int64(number: i64) -> Self {
        Self {
            number: Stored::Signed(number),
        }
    }

    /// `MLNumber::FromUint64`.
    pub fn from_uint64(number: u64) -> Self {
        Self {
            number: Stored::Unsigned(number),
        }
    }

    /// `MLNumber::Infinity`.
    pub fn infinity() -> Self {
        Self::from_float64(f64::INFINITY)
    }

    /// `MLNumber::NegativeInfinity`.
    pub fn negative_infinity() -> Self {
        Self::from_float64(f64::NEG_INFINITY)
    }

    /// `MLNumber::IsGreaterThan`: whether `self` is greater than `other` when
    /// both are read as `casted_data_type`.
    ///
    /// # Panics
    ///
    /// Panics for `Int4` and `Uint4`. The C++ code reaches `NOTREACHED()`
    /// there, which ends the process.
    pub fn is_greater_than(&self, other: &MLNumber, casted_data_type: OperandDataType) -> bool {
        match casted_data_type {
            OperandDataType::Float16 => {
                fp16_ieee_to_fp32_value(self.as_float16())
                    > fp16_ieee_to_fp32_value(other.as_float16())
            }
            OperandDataType::Float32 => self.as_float32() > other.as_float32(),
            OperandDataType::Int8 => self.as_int8() > other.as_int8(),
            OperandDataType::Uint8 => self.as_uint8() > other.as_uint8(),
            OperandDataType::Int32 => self.as_int32() > other.as_int32(),
            OperandDataType::Uint32 => self.as_uint32() > other.as_uint32(),
            OperandDataType::Int64 => self.as_int64() > other.as_int64(),
            OperandDataType::Uint64 => self.as_uint64() > other.as_uint64(),
            OperandDataType::Int4 | OperandDataType::Uint4 => {
                panic!("MLNumber::IsGreaterThan: int4 and uint4 are not handled")
            }
        }
    }

    /// `MLNumber::AsFloat16`: the IEEE binary16 bits of the value.
    pub fn as_float16(&self) -> u16 {
        match self.number {
            // The C++ passes a double to a float parameter, which is not a
            // saturating conversion.
            Stored::Float(d) => fp16_ieee_from_fp32_value(d as f32),
            Stored::Signed(i) => fp16_ieee_from_fp32_value(i as f32),
            Stored::Unsigned(u) => fp16_ieee_from_fp32_value(u as f32),
        }
    }

    /// `MLNumber::AsFloat32`.
    pub fn as_float32(&self) -> f32 {
        match self.number {
            Stored::Float(d) => saturated_f64_to_f32(d),
            Stored::Signed(i) => i as f32,
            Stored::Unsigned(u) => u as f32,
        }
    }

    /// `MLNumber::AsFloat64`.
    pub fn as_float64(&self) -> f64 {
        match self.number {
            Stored::Float(d) => d,
            Stored::Signed(i) => i as f64,
            Stored::Unsigned(u) => u as f64,
        }
    }

    /// `MLNumber::AsInt8`.
    pub fn as_int8(&self) -> i8 {
        self.cast_int()
    }

    /// `MLNumber::AsUint8`.
    pub fn as_uint8(&self) -> u8 {
        self.cast_int()
    }

    /// `MLNumber::AsInt32`.
    pub fn as_int32(&self) -> i32 {
        self.cast_int()
    }

    /// `MLNumber::AsUint32`.
    pub fn as_uint32(&self) -> u32 {
        self.cast_int()
    }

    /// `MLNumber::AsInt64`.
    pub fn as_int64(&self) -> i64 {
        self.cast_int()
    }

    /// `MLNumber::AsUint64`.
    pub fn as_uint64(&self) -> u64 {
        self.cast_int()
    }

    /// `MLNumber::GetBaseType`.
    pub fn base_type(&self) -> BaseType {
        match self.number {
            Stored::Float(_) => BaseType::FloatingPoint,
            Stored::Signed(_) => BaseType::SignedInteger,
            Stored::Unsigned(_) => BaseType::UnsignedInteger,
        }
    }

    /// `MLNumber::IsNaN`.
    pub fn is_nan(&self) -> bool {
        self.as_float64().is_nan()
    }

    /// The `CastTo<T>` of the C++ file for integer targets: saturated_cast.
    fn cast_int<T: SaturatedInt>(&self) -> T {
        match self.number {
            Stored::Float(d) => T::from_f64(d),
            Stored::Signed(i) => T::from_i64(i),
            Stored::Unsigned(u) => T::from_u64(u),
        }
    }
}

/// `base::saturated_cast` from a double to a float: values beyond the range of
/// `float` become `FLT_MAX` or `-FLT_MAX`, and NaN stays NaN.
fn saturated_f64_to_f32(d: f64) -> f32 {
    if d.is_nan() {
        return f32::NAN;
    }
    if d > f32::MAX as f64 {
        return f32::MAX;
    }
    if d < f32::MIN as f64 {
        return f32::MIN;
    }
    d as f32
}

/// `base::saturated_cast` to an integer type.
trait SaturatedInt: Sized {
    fn from_f64(d: f64) -> Self;
    fn from_i64(i: i64) -> Self;
    fn from_u64(u: u64) -> Self;
}

macro_rules! impl_saturated_int {
    ($($t:ty),*) => {$(
        impl SaturatedInt for $t {
            // `as` truncates toward zero, clamps to the range and maps NaN to 0.
            fn from_f64(d: f64) -> Self {
                d as $t
            }
            fn from_i64(i: i64) -> Self {
                <$t>::try_from(i).unwrap_or(if i < 0 { <$t>::MIN } else { <$t>::MAX })
            }
            fn from_u64(u: u64) -> Self {
                <$t>::try_from(u).unwrap_or(<$t>::MAX)
            }
        }
    )*};
}

impl_saturated_int!(i8, u8, i32, u32, i64, u64);

/// `fp16_ieee_from_fp32_value`: the binary16 value nearest to `f`, with ties to
/// even. Overflow gives infinity, and every NaN becomes the quiet NaN 0x7E00
/// with its sign.
pub fn fp16_ieee_from_fp32_value(f: f32) -> u16 {
    let scale_to_inf = f32::from_bits(0x7780_0000); // 2^112
    let scale_to_zero = f32::from_bits(0x0880_0000); // 2^-110
    let base = (f.abs() * scale_to_inf) * scale_to_zero;

    let w = f.to_bits();
    let shl1_w = w.wrapping_add(w);
    let sign = w & 0x8000_0000;
    let mut bias = shl1_w & 0xFF00_0000;
    if bias < 0x7100_0000 {
        bias = 0x7100_0000;
    }
    let base = f32::from_bits((bias >> 1) + 0x0780_0000) + base;
    let bits = base.to_bits();
    let exp_bits = (bits >> 13) & 0x0000_7C00;
    let mantissa_bits = bits & 0x0000_0FFF;
    let nonsign = exp_bits + mantissa_bits;
    let sign16 = (sign >> 16) as u16;
    let body = if shl1_w > 0xFF00_0000 {
        0x7E00
    } else {
        nonsign as u16
    };
    sign16 | body
}

/// `fp16_ieee_to_fp32_value`: the exact single-precision value of a binary16.
pub fn fp16_ieee_to_fp32_value(h: u16) -> f32 {
    let w = (h as u32) << 16;
    let sign = w & 0x8000_0000;
    let two_w = w.wrapping_add(w);

    let exp_offset = 0xE0u32 << 23;
    let exp_scale = f32::from_bits(0x0780_0000); // 2^-112
    let normalized_value = f32::from_bits((two_w >> 4).wrapping_add(exp_offset)) * exp_scale;

    let magic_mask = 126u32 << 23;
    let magic_bias = 0.5f32;
    let denormalized_value = f32::from_bits((two_w >> 17) | magic_mask) - magic_bias;

    let denormalized_cutoff = 1u32 << 27;
    let result = sign
        | if two_w < denormalized_cutoff {
            denormalized_value.to_bits()
        } else {
            normalized_value.to_bits()
        };
    f32::from_bits(result)
}

#[cfg(test)]
#[allow(clippy::approx_constant, clippy::excessive_precision)]
mod tests {
    use super::*;

    #[test]
    fn as_float16_from_float64() {
        let number = MLNumber::from_float64(123.0);
        // 123 = 1.921875 * 2^6: exponent 6 + 15 = 21, mantissa 0x3B0.
        assert_eq!(number.as_float16(), 0x57B0);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_float32_from_float64() {
        let number = MLNumber::from_float64(3.14f32 as f64);
        assert_eq!(number.as_float32(), 3.14f32);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_float64_from_float64() {
        let number = MLNumber::from_float64(2.71828);
        assert_eq!(number.as_float64(), 2.71828);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_uint8_from_float64() {
        let number1 = MLNumber::from_float64(255.0);
        assert_eq!(number1.as_uint8(), 255);
        assert_eq!(number1.base_type(), BaseType::FloatingPoint);

        let number2 = MLNumber::from_float64(254.8);
        assert_eq!(number2.as_uint8(), 254);
        assert_eq!(number2.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_int8_from_float64() {
        let number1 = MLNumber::from_float64(-128.0);
        assert_eq!(number1.as_int8(), -128);
        assert_eq!(number1.base_type(), BaseType::FloatingPoint);

        let number2 = MLNumber::from_float64(-127.8);
        assert_eq!(number2.as_int8(), -127);
        assert_eq!(number2.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_uint32_from_float64() {
        let number = MLNumber::from_float64(4294967295.0);
        assert_eq!(number.as_uint32(), 4294967295);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_int32_from_float64() {
        let number = MLNumber::from_float64(-2147483648.0);
        assert_eq!(number.as_int32(), -2147483648);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_uint64_from_float64() {
        let number = MLNumber::from_float64(4503599627370496.0);
        assert_eq!(number.as_uint64(), 4503599627370496);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn as_int64_from_float64() {
        let number = MLNumber::from_float64(-4503599627370496.0);
        assert_eq!(number.as_int64(), -4503599627370496);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn asfloat64_from_int64() {
        let number = MLNumber::from_int64(-4503599627370496);
        assert_eq!(number.as_float64(), -4503599627370496.0);
        assert_eq!(number.base_type(), BaseType::SignedInteger);

        let number2 = MLNumber::from_int64(-9223372036854775807);
        assert_eq!(number2.as_float64(), -9.2233720368547758e+18);
        assert_eq!(number2.base_type(), BaseType::SignedInteger);
    }

    #[test]
    fn as_uint64_from_int64() {
        let number = MLNumber::from_int64(-1);
        assert_eq!(number.as_uint64(), 0);
        assert_eq!(number.base_type(), BaseType::SignedInteger);
    }

    #[test]
    fn as_int64_from_int64() {
        let number = MLNumber::from_int64(-9223372036854775807);
        assert_eq!(number.as_int64(), -9223372036854775807);
        assert_eq!(number.base_type(), BaseType::SignedInteger);
    }

    #[test]
    fn asfloat64_from_uint64() {
        let number1 = MLNumber::from_uint64(4503599627370496);
        assert_eq!(number1.as_float64(), 4503599627370496.0);
        assert_eq!(number1.base_type(), BaseType::UnsignedInteger);

        let number2 = MLNumber::from_uint64(18446744073709551615);
        assert_eq!(number2.as_float64(), 1.8446744073709552e+19);
        assert_eq!(number2.base_type(), BaseType::UnsignedInteger);
    }

    #[test]
    fn as_int64_from_uint64() {
        let number = MLNumber::from_uint64(18446744073709551615);
        assert_eq!(number.as_int64(), 9223372036854775807);
        assert_eq!(number.base_type(), BaseType::UnsignedInteger);
    }

    #[test]
    fn create_from_uint64() {
        let number = MLNumber::from_uint64(18446744073709551615);
        assert_eq!(number.as_uint64(), 18446744073709551615);
        assert_eq!(number.base_type(), BaseType::UnsignedInteger);
    }

    #[test]
    fn infinity() {
        let number = MLNumber::infinity();
        assert_eq!(number.as_float64(), f64::INFINITY);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn negative_infinity() {
        let number = MLNumber::negative_infinity();
        assert_eq!(number.as_float64(), f64::NEG_INFINITY);
        assert_eq!(number.base_type(), BaseType::FloatingPoint);
    }

    #[test]
    fn is_greater_than_for_int8() {
        let a = MLNumber::from_float64(123.0);
        let b = MLNumber::from_float64(-123.0);
        assert!(a.is_greater_than(&b, OperandDataType::Int8));
        assert!(!b.is_greater_than(&a, OperandDataType::Int8));

        // Both values should saturate to the max int8.
        let c = MLNumber::from_float64(1000.0);
        let d = MLNumber::infinity();
        assert!(!c.is_greater_than(&d, OperandDataType::Int8));
        assert!(!d.is_greater_than(&c, OperandDataType::Int8));
    }

    #[test]
    fn is_greater_than_for_uint8() {
        let a = MLNumber::from_float64(243.0);
        let b = MLNumber::from_float64(123.0);
        assert!(a.is_greater_than(&b, OperandDataType::Uint8));
        assert!(!b.is_greater_than(&a, OperandDataType::Uint8));
    }

    #[test]
    fn is_greater_than_for_int32() {
        let a = MLNumber::from_float64(1234.0);
        let b = MLNumber::from_float64(-1234.0);
        assert!(a.is_greater_than(&b, OperandDataType::Int32));
        assert!(!b.is_greater_than(&a, OperandDataType::Int32));
    }

    #[test]
    fn is_greater_than_for_uint32() {
        let a = MLNumber::from_float64(1234.0);
        let b = MLNumber::from_float64(123.0);
        assert!(a.is_greater_than(&b, OperandDataType::Uint32));
        assert!(!b.is_greater_than(&a, OperandDataType::Uint32));
    }

    #[test]
    fn is_greater_than_for_int64() {
        let a = MLNumber::from_float64(124324342.0);
        let b = MLNumber::from_float64(-2344343.0);
        assert!(a.is_greater_than(&b, OperandDataType::Int64));
        assert!(!b.is_greater_than(&a, OperandDataType::Int64));
    }

    #[test]
    fn is_greater_than_for_uint64() {
        let a = MLNumber::from_float64(124324342.0);
        let b = MLNumber::from_float64(13435.0);
        assert!(a.is_greater_than(&b, OperandDataType::Int64));
        assert!(!b.is_greater_than(&a, OperandDataType::Int64));
    }

    #[test]
    fn is_greater_than_for_float32() {
        let a = MLNumber::from_float64(124.23432);
        let b = MLNumber::from_float64(-324.2434);
        assert!(a.is_greater_than(&b, OperandDataType::Float32));
        assert!(!b.is_greater_than(&a, OperandDataType::Float32));
    }

    #[test]
    fn is_greater_than_for_float16() {
        let a = MLNumber::from_float64(12324.0);
        let b = MLNumber::from_float64(-3421.0);
        assert!(a.is_greater_than(&b, OperandDataType::Float16));
        assert!(!b.is_greater_than(&a, OperandDataType::Float16));
    }

    #[test]
    fn compare_float_point_with_integer() {
        let a = MLNumber::from_float64(325.23);
        let b = MLNumber::from_float64(324.0);
        assert!(a.is_greater_than(&b, OperandDataType::Int32));
        assert!(!b.is_greater_than(&a, OperandDataType::Int32));
        assert!(a.is_greater_than(&b, OperandDataType::Float32));
        assert!(!b.is_greater_than(&a, OperandDataType::Float32));
    }

    #[test]
    fn compared_infinity_with_max_uint64_value() {
        let a = MLNumber::infinity();
        let b = MLNumber::from_uint64(u64::MAX);
        // a == b
        assert!(!a.is_greater_than(&b, OperandDataType::Uint64));
        assert!(!b.is_greater_than(&a, OperandDataType::Uint64));
    }

    #[test]
    fn compared_infinity_with_uint64_value() {
        let a = MLNumber::infinity();
        let b = MLNumber::from_uint64(18446744073709551614);
        assert!(a.is_greater_than(&b, OperandDataType::Uint64));
        assert!(!b.is_greater_than(&a, OperandDataType::Uint64));
    }

    #[test]
    fn compared_negative_infinity_with_min_int64_value() {
        let a = MLNumber::negative_infinity();
        let b = MLNumber::from_int64(i64::MIN);
        // a == b
        assert!(!a.is_greater_than(&b, OperandDataType::Int64));
        assert!(!b.is_greater_than(&a, OperandDataType::Int64));
    }

    #[test]
    fn compared_negative_infinity_with_int64_value() {
        let a = MLNumber::negative_infinity();
        let b = MLNumber::from_int64(-9223372036854775805);
        assert!(b.is_greater_than(&a, OperandDataType::Int64));
        assert!(!a.is_greater_than(&b, OperandDataType::Int64));
    }

    #[test]
    fn initialized_from_nan() {
        let a = MLNumber::from_float64(f64::NAN);
        assert!(a.is_nan());
        assert!(a.as_float64().is_nan());
        assert_eq!(a.as_uint64(), 0);
        assert_eq!(a.as_int64(), 0);
    }

    #[test]
    fn fp16_round_trip_and_special_values() {
        assert_eq!(fp16_ieee_from_fp32_value(0.0), 0x0000);
        assert_eq!(fp16_ieee_from_fp32_value(-0.0), 0x8000);
        assert_eq!(fp16_ieee_from_fp32_value(1.0), 0x3C00);
        assert_eq!(fp16_ieee_from_fp32_value(65504.0), 0x7BFF);
        assert_eq!(fp16_ieee_from_fp32_value(65520.0), 0x7C00);
        assert_eq!(fp16_ieee_from_fp32_value(f32::INFINITY), 0x7C00);
        assert_eq!(fp16_ieee_from_fp32_value(f32::NAN), 0x7E00);
        assert_eq!(fp16_ieee_to_fp32_value(0x3C00), 1.0);
        assert_eq!(fp16_ieee_to_fp32_value(0x0001), 2.0f32.powi(-24));
        assert_eq!(fp16_ieee_to_fp32_value(0xFC00), f32::NEG_INFINITY);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;

/// The raw value of a sample, as the C++ test computes with it. The values of
/// the test are computed as `f64`: integer division truncates, as in C++.
trait Raw: SampleTypeTraits {
    /// True for the integer sample types.
    const IS_INTEGER: bool;
    /// The sample with the value `value`. `value` is in range.
    fn raw(value: f64) -> Self::ValueType;
    /// The value of the sample.
    fn raw_value(value: Self::ValueType) -> f64;
}

impl<T: FixedSample> Raw for FixedSampleTypeTraits<T> {
    const IS_INTEGER: bool = true;
    fn raw(value: f64) -> T {
        T::from_i64(value as i64)
    }
    fn raw_value(value: T) -> f64 {
        value.to_i64() as f64
    }
}

impl<T: FloatSample> Raw for FloatSampleTypeTraits<T> {
    const IS_INTEGER: bool = false;
    fn raw(value: f64) -> T {
        T::from_f64(value)
    }
    fn raw_value(value: T) -> f64 {
        value.to_f64()
    }
}

/// `value / 2` of the C++ test: an integer division for an integer type.
fn half<S: Raw>(value: f64) -> f64 {
    if S::IS_INTEGER {
        (value / 2.0).trunc()
    } else {
        value / 2.0
    }
}

/// The body of `SampleTypeTraitsTest::ConvertExampleValues`.
fn convert_example_values<S: Raw, T: Raw>(convert: impl Fn(S::ValueType) -> T::ValueType) {
    let source_max = S::raw_value(S::MAX_VALUE);
    let source_min = S::raw_value(S::MIN_VALUE);
    let source_zero_point = S::raw_value(S::ZERO_POINT_VALUE);
    let target_max = T::raw_value(T::MAX_VALUE);
    let target_min = T::raw_value(T::MIN_VALUE);
    let target_zero_point = T::raw_value(T::ZERO_POINT_VALUE);

    // Convert zero-point value.
    assert_eq!(
        T::raw_value(convert(S::ZERO_POINT_VALUE)),
        target_zero_point,
        "zero point"
    );

    // Convert max value.
    assert_eq!(T::raw_value(convert(S::MAX_VALUE)), target_max, "max value");

    // Convert min value.
    assert_eq!(T::raw_value(convert(S::MIN_VALUE)), target_min, "min value");

    // Convert value half way between min and zero point. This way of
    // calculating the values avoids intermediate results outside the range.
    {
        let source_value = source_min + (half::<S>(source_zero_point) - half::<S>(source_min));
        let expected_target_value =
            target_min + (half::<T>(target_zero_point) - half::<T>(target_min));
        assert_eq!(
            expected_target_value,
            T::raw_value(convert(S::raw(source_value))),
            "half way between min and zero point"
        );
    }

    // Convert value half way between zero point and max.
    {
        let source_value = source_zero_point + half::<S>(source_max - source_zero_point);
        let expected_target_value = target_zero_point + half::<T>(target_max - target_zero_point);
        let actual = T::raw_value(convert(S::raw(source_value)));
        if S::IS_INTEGER && !T::IS_INTEGER {
            // The source value half-way between zero point and max falls in the
            // middle between two integers, so it is off by 0.5.
            let tolerance = (0.5_f32 * (source_max - source_zero_point) as f32) as f64;
            assert!(
                (expected_target_value - actual).abs() <= tolerance,
                "half way between zero point and max: {actual} vs {expected_target_value}"
            );
        } else if !S::IS_INTEGER && T::IS_INTEGER {
            // The quantization error of the scaling factor can be off by 1.
            assert!(
                (expected_target_value - actual).abs() <= 1.0,
                "half way between zero point and max: {actual} vs {expected_target_value}"
            );
        } else {
            assert_eq!(
                expected_target_value, actual,
                "half way between zero point and max"
            );
        }
    }
}

type UInt8 = UnsignedInt8SampleTypeTraits;
type Int16 = SignedInt16SampleTypeTraits;
type Int32 = SignedInt32SampleTypeTraits;
type F32 = Float32SampleTypeTraits;
type F64 = Float64SampleTypeTraits;

#[test]
fn unsigned_int8_to_float32() {
    convert_example_values::<UInt8, F32>(UInt8::to_float);
}

#[test]
fn signed_int16_to_float32() {
    convert_example_values::<Int16, F32>(Int16::to_float);
}

#[test]
fn signed_int32_to_float32() {
    convert_example_values::<Int32, F32>(Int32::to_float);
}

#[test]
fn float32_to_unsigned_int8() {
    convert_example_values::<F32, UInt8>(UInt8::from_float);
}

#[test]
fn float32_to_signed_int16() {
    convert_example_values::<F32, Int16>(Int16::from_float);
}

#[test]
fn float32_to_signed_int32() {
    convert_example_values::<F32, Int32>(Int32::from_float);
}

#[test]
fn unsigned_int8_to_float64() {
    convert_example_values::<UInt8, F64>(UInt8::to_double);
}

#[test]
fn signed_int16_to_float64() {
    convert_example_values::<Int16, F64>(Int16::to_double);
}

#[test]
fn signed_int32_to_float64() {
    convert_example_values::<Int32, F64>(Int32::to_double);
}

#[test]
fn float64_to_unsigned_int8() {
    convert_example_values::<F64, UInt8>(UInt8::from_double);
}

#[test]
fn float64_to_signed_int16() {
    convert_example_values::<F64, Int16>(Int16::from_double);
}

#[test]
fn float64_to_signed_int32() {
    convert_example_values::<F64, Int32>(Int32::from_double);
}

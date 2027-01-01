// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_sample_types.h`: conversions between the sample
//! types of audio (float, and unsigned 8-bit, signed 16-bit and signed 32-bit
//! integers).
//!
//! Each conversion is a `SampleTypeTraits` implementation. The C++ templates
//! have a `FloatType` parameter (`float` or `double`) on their conversion
//! functions, so the Rust functions take `f32` or `f64` under the same names
//! (`from_float`, `to_float`, `from_double`, `to_double`).

use std::marker::PhantomData;
use std::ops::{Add, Div, Mul, Sub};

/// The floating point types that `FloatType` can be.
pub trait FloatLike:
    Copy
    + PartialOrd
    + std::fmt::Debug
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    /// `static_cast<FloatType>(int)`.
    fn from_i64(value: i64) -> Self;
    /// `static_cast<FloatType>(float)`.
    fn from_f32(value: f32) -> Self;
    /// `static_cast<FloatType>(double)`.
    fn from_f64(value: f64) -> Self;
    /// `static_cast<float>(FloatType)`.
    fn to_f32(self) -> f32;
    /// `static_cast<double>(FloatType)`.
    fn to_f64(self) -> f64;
    /// `std::isnan`.
    fn is_nan(self) -> bool;
}

impl FloatLike for f32 {
    fn from_i64(value: i64) -> Self {
        value as f32
    }
    fn from_f32(value: f32) -> Self {
        value
    }
    fn from_f64(value: f64) -> Self {
        value as f32
    }
    fn to_f32(self) -> f32 {
        self
    }
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
    fn is_nan(self) -> bool {
        f32::is_nan(self)
    }
}

impl FloatLike for f64 {
    fn from_i64(value: i64) -> Self {
        value as f64
    }
    fn from_f32(value: f32) -> Self {
        f64::from(value)
    }
    fn from_f64(value: f64) -> Self {
        value
    }
    fn to_f32(self) -> f32 {
        self as f32
    }
    fn to_f64(self) -> f64 {
        self
    }
    fn is_nan(self) -> bool {
        f64::is_nan(self)
    }
}

/// A floating point sample type: `float` or `double`.
pub trait FloatSample: FloatLike {
    /// `kMinValue`.
    const MIN_VALUE: Self;
    /// `kMaxValue`.
    const MAX_VALUE: Self;
    /// `kZeroPointValue`.
    const ZERO_POINT_VALUE: Self;
}

impl FloatSample for f32 {
    const MIN_VALUE: Self = -1.0;
    const MAX_VALUE: Self = 1.0;
    const ZERO_POINT_VALUE: Self = 0.0;
}

impl FloatSample for f64 {
    const MIN_VALUE: Self = -1.0;
    const MAX_VALUE: Self = 1.0;
    const ZERO_POINT_VALUE: Self = 0.0;
}

/// An integer sample type: `uint8_t`, `int16_t` or `int32_t`.
pub trait FixedSample: Copy + PartialEq + std::fmt::Debug {
    /// `std::numeric_limits<SampleType>::min()`, as an integer.
    const MIN: i64;
    /// `std::numeric_limits<SampleType>::max()`, as an integer.
    const MAX: i64;
    /// `kMinValue`.
    const MIN_VALUE: Self;
    /// `kMaxValue`.
    const MAX_VALUE: Self;
    /// `kZeroPointValue`: the middle of the range for an unsigned type,
    /// otherwise zero.
    const ZERO_POINT_VALUE: Self;
    /// The value at `value`, which is in range.
    fn from_i64(value: i64) -> Self;
    /// The value of the sample as an integer.
    fn to_i64(self) -> i64;
}

macro_rules! impl_fixed_sample {
    ($t:ty, $min:expr, $max:expr, $zero:expr) => {
        impl FixedSample for $t {
            const MIN: i64 = $min;
            const MAX: i64 = $max;
            const MIN_VALUE: Self = <$t>::MIN;
            const MAX_VALUE: Self = <$t>::MAX;
            const ZERO_POINT_VALUE: Self = $zero as $t;
            fn from_i64(value: i64) -> Self {
                value as $t
            }
            fn to_i64(self) -> i64 {
                i64::from(self)
            }
        }
    };
}

// For `uint8_t` the zero point is `max / 2 + 1`, which is 128.
impl_fixed_sample!(u8, 0, 255, 128);
impl_fixed_sample!(i16, -32768, 32767, 0);
impl_fixed_sample!(i32, -2147483648, 2147483647, 0);

/// The conversion of one sample type, the C++ `*SampleTypeTraits` classes.
pub trait SampleTypeTraits {
    /// The type of the samples.
    type ValueType: Copy + PartialEq + std::fmt::Debug;

    /// `kMinValue`.
    const MIN_VALUE: Self::ValueType;
    /// `kMaxValue`.
    const MAX_VALUE: Self::ValueType;
    /// `kZeroPointValue`.
    const ZERO_POINT_VALUE: Self::ValueType;

    /// Converts a `float` to a sample.
    fn from_float(source_value: f32) -> Self::ValueType;
    /// Converts a sample to a `float`.
    fn to_float(source_value: Self::ValueType) -> f32;
    /// Converts a `double` to a sample.
    fn from_double(source_value: f64) -> Self::ValueType;
    /// Converts a sample to a `double`.
    fn to_double(source_value: Self::ValueType) -> f64;
}

/// `FloatSampleTypeTraits`: floating point samples, clipped to [-1, 1]. NaN
/// becomes the zero point.
pub struct FloatSampleTypeTraits<T>(PhantomData<T>);

/// `FloatSampleTypeTraitsNoClip`: floating point samples, not clipped.
pub struct FloatSampleTypeTraitsNoClip<T>(PhantomData<T>);

/// `FixedSampleTypeTraits`: integer samples, scaled from and to [-1, 1].
pub struct FixedSampleTypeTraits<T>(PhantomData<T>);

/// Clipped conversion of a float to the float sample type `S`.
fn float_from_clipped<S: FloatSample, F: FloatLike>(source_value: F) -> S {
    // Clipping (clamping) is needed because these values are sent to OS level
    // drivers that may not handle them. NaN becomes the zero point.
    if source_value.is_nan() {
        return S::ZERO_POINT_VALUE;
    }
    let value = S::from_f64(source_value.to_f64());
    if value < S::MIN_VALUE {
        S::MIN_VALUE
    } else if value > S::MAX_VALUE {
        S::MAX_VALUE
    } else {
        value
    }
}

/// Conversion of a float to the float sample type `S`, without clipping.
fn float_from_unclipped<S: FloatSample, F: FloatLike>(source_value: F) -> S {
    S::from_f64(source_value.to_f64())
}

impl<T: FloatSample> SampleTypeTraits for FloatSampleTypeTraits<T> {
    type ValueType = T;

    const MIN_VALUE: T = T::MIN_VALUE;
    const MAX_VALUE: T = T::MAX_VALUE;
    const ZERO_POINT_VALUE: T = T::ZERO_POINT_VALUE;

    fn from_float(source_value: f32) -> T {
        float_from_clipped(source_value)
    }

    fn to_float(source_value: T) -> f32 {
        source_value.to_f32()
    }

    fn from_double(source_value: f64) -> T {
        float_from_clipped(source_value)
    }

    fn to_double(source_value: T) -> f64 {
        source_value.to_f64()
    }
}

impl<T: FloatSample> SampleTypeTraits for FloatSampleTypeTraitsNoClip<T> {
    type ValueType = T;

    const MIN_VALUE: T = T::MIN_VALUE;
    const MAX_VALUE: T = T::MAX_VALUE;
    const ZERO_POINT_VALUE: T = T::ZERO_POINT_VALUE;

    fn from_float(source_value: f32) -> T {
        float_from_unclipped(source_value)
    }

    fn to_float(source_value: T) -> f32 {
        source_value.to_f32()
    }

    fn from_double(source_value: f64) -> T {
        float_from_unclipped(source_value)
    }

    fn to_double(source_value: T) -> f64 {
        source_value.to_f64()
    }
}

/// The scaling factors of a fixed sample type for the float type `F`. The
/// C++ class `ScalingFactors` computes them at compile time.
struct ScalingFactors<F> {
    for_positive_input: F,
    for_negative_input: F,
    inverse_for_positive_input: F,
    inverse_for_negative_input: F,
}

impl<F: FloatLike> ScalingFactors<F> {
    fn new<I: FixedSample>() -> Self {
        let zero = zero_point_of::<I>();
        // The factors are computed from the values as floats, as the C++ code
        // does. For the negative side the minimum is converted before it is
        // negated, which the subtraction below does as well.
        let for_positive_input = F::from_i64(I::MAX) - F::from_i64(zero);
        let for_negative_input = F::from_i64(zero) - F::from_i64(I::MIN);
        let one = F::from_i64(1);
        Self {
            for_positive_input,
            for_negative_input,
            inverse_for_positive_input: one / for_positive_input,
            inverse_for_negative_input: one / for_negative_input,
        }
    }
}

impl<T: FixedSample> FixedSampleTypeTraits<T> {
    /// The conversion of a float `source_value` of type `F` to a sample.
    fn from_generic<F: FloatLike>(source_value: F) -> T {
        let factors = ScalingFactors::<F>::new::<T>();
        let zero = zero_point_of::<T>();
        // A NaN input gives 0, because `as` casts NaN to 0.
        let zero_f = F::from_i64(zero);
        if source_value < F::from_i64(0) {
            // Clipping: values at or below -1 give the minimum.
            if source_value <= F::from_f32(<f32 as FloatSample>::MIN_VALUE) {
                return T::from_i64(T::MIN);
            }
            let scaled = source_value * factors.for_negative_input + zero_f;
            T::from_i64(float_to_i64(scaled))
        } else {
            // Clipping: values at or above 1 give the maximum. This includes
            // the value 1, which the imprecise scaling factor would push out
            // of range.
            if source_value >= F::from_f32(<f32 as FloatSample>::MAX_VALUE) {
                return T::from_i64(T::MAX);
            }
            let scaled = source_value * factors.for_positive_input + zero_f;
            T::from_i64(float_to_i64(scaled))
        }
    }

    /// The float value of the sample `source_value`, of type `F`.
    fn to_generic<F: FloatLike>(source_value: T) -> F {
        let factors = ScalingFactors::<F>::new::<T>();
        let offset_value = F::from_i64(source_value.to_i64() - zero_point_of::<T>());
        if offset_value < F::from_i64(0) {
            offset_value * factors.inverse_for_negative_input
        } else {
            offset_value * factors.inverse_for_positive_input
        }
    }
}

/// `kZeroPointValue` of an integer sample type, as an integer.
fn zero_point_of<I: FixedSample>() -> i64 {
    I::ZERO_POINT_VALUE.to_i64()
}

/// `static_cast<int>` of a float, which truncates towards zero.
fn float_to_i64<F: FloatLike>(value: F) -> i64 {
    value.to_f64() as i64
}

impl<T: FixedSample> SampleTypeTraits for FixedSampleTypeTraits<T> {
    type ValueType = T;

    const MIN_VALUE: T = T::MIN_VALUE;
    const MAX_VALUE: T = T::MAX_VALUE;
    const ZERO_POINT_VALUE: T = T::ZERO_POINT_VALUE;

    fn from_float(source_value: f32) -> T {
        Self::from_generic(source_value)
    }

    fn to_float(source_value: T) -> f32 {
        Self::to_generic::<f32>(source_value)
    }

    fn from_double(source_value: f64) -> T {
        Self::from_generic(source_value)
    }

    fn to_double(source_value: T) -> f64 {
        Self::to_generic::<f64>(source_value)
    }
}

/// `Float32SampleTypeTraits`.
pub type Float32SampleTypeTraits = FloatSampleTypeTraits<f32>;
/// `Float32SampleTypeTraitsNoClip`.
pub type Float32SampleTypeTraitsNoClip = FloatSampleTypeTraitsNoClip<f32>;
/// `Float64SampleTypeTraits`.
pub type Float64SampleTypeTraits = FloatSampleTypeTraits<f64>;
/// `UnsignedInt8SampleTypeTraits`.
pub type UnsignedInt8SampleTypeTraits = FixedSampleTypeTraits<u8>;
/// `SignedInt16SampleTypeTraits`.
pub type SignedInt16SampleTypeTraits = FixedSampleTypeTraits<i16>;
/// `SignedInt32SampleTypeTraits`.
pub type SignedInt32SampleTypeTraits = FixedSampleTypeTraits<i32>;

#[cfg(test)]
#[path = "audio_sample_types_tests.rs"]
mod tests;

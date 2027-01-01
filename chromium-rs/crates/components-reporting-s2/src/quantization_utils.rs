// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language_detection/core/quantization_utils.h` and
//! `.cc`.

/// `QuantizationParams`: the values that a quantization computes once for
/// a range. Filled in by [`get_quantization_params`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuantizationParams {
    /// The scale of one quantized step.
    pub nudged_scale: f32,
    /// The floating point value of quantized 0.
    pub nudged_min: f32,
    /// The floating point value of the highest quantized value.
    pub nudged_max: f32,
    /// `(1 << num_bits) - 1`.
    pub quant_max_uint32: u32,
}

/// `Nudge`: computes the scale and the nudged range of `[min, max]` for the
/// quantized range `[quant_min, quant_max]`, with the zero point moved to an
/// integer.
fn nudge(min: f32, max: f32, quant_min: u32, quant_max: u32) -> (f32, f32, f32) {
    let quant_min_float = quant_min as f32;
    let quant_max_float = quant_max as f32;
    let scale = (max - min) / (quant_max_float - quant_min_float);
    let zero_point_from_min = quant_min_float - min / scale;
    let nudged_zero_point: u16 = if zero_point_from_min < quant_min_float {
        quant_min as u16
    } else if zero_point_from_min > quant_max_float {
        quant_max as u16
    } else {
        zero_point_from_min.round() as u16
    };
    let nudged_min = (quant_min_float - f32::from(nudged_zero_point)) * scale;
    let nudged_max = (quant_max_float - f32::from(nudged_zero_point)) * scale;
    (nudged_min, nudged_max, scale)
}

/// `GetQuantizationParams`. `num_bits` must be greater than 1 and less than
/// 32. Checked in debug builds only, as `DCHECK`.
pub fn get_quantization_params(min_val: f32, max_val: f32, num_bits: i32) -> QuantizationParams {
    debug_assert!(num_bits > 1, "num_bits must be greater than 1");
    debug_assert!(num_bits < 32, "num_bits must be less than 32");
    let quant_max_uint32 = 1u32.wrapping_shl(num_bits as u32).wrapping_sub(1);
    let (nudged_min, nudged_max, nudged_scale) = nudge(min_val, max_val, 0, quant_max_uint32);
    QuantizationParams {
        nudged_scale,
        nudged_min,
        nudged_max,
        quant_max_uint32,
    }
}

/// `FloatToQuantized`: the quantized value of `x`, with `num_bits` of
/// precision. Values outside `[min_val, max_val]` are clamped.
pub fn float_to_quantized(x: f32, min_val: f32, max_val: f32, num_bits: i32) -> u32 {
    let params = get_quantization_params(min_val, max_val, num_bits);
    let inv_nudged_scale = 1.0f32 / params.nudged_scale;
    // `std::clamp(x, lo, hi)`: `(x < lo) ? lo : (hi < x) ? hi : x`. Unlike
    // `f32::clamp`, this does not panic when `lo > hi` or `x` is NaN.
    let clamped = if x < params.nudged_min {
        params.nudged_min
    } else if params.nudged_max < x {
        params.nudged_max
    } else {
        x
    };
    let clamped_shifted = clamped - params.nudged_min;
    // `static_cast<uint32_t>` of a float: Rust saturates instead.
    let quantized = (clamped_shifted * inv_nudged_scale + 0.5f32) as u32;
    quantized.min(params.quant_max_uint32)
}

/// `QuantizedToFloat`: the floating point value of the quantized value `x`.
pub fn quantized_to_float(x: u32, min_val: f32, max_val: f32, num_bits: i32) -> f32 {
    let params = get_quantization_params(min_val, max_val, num_bits);
    quantized_to_float_with_quant_params(x, &params)
}

/// `QuantizedToFloatWithQuantParams`: the second part of [`quantized_to_float`].
pub fn quantized_to_float_with_quant_params(x: u32, params: &QuantizationParams) -> f32 {
    x as f32 * params.nudged_scale + params.nudged_min
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_to_quantized_test() {
        let min_val = 0.0f32;
        let max_val = 4.0f32;
        let num_bits = 16;
        // 0.f should map to quantized 0.
        assert_eq!(0, float_to_quantized(0.0, min_val, max_val, num_bits));
        // A value below the floating point minimum should also map to quantized 0.
        assert_eq!(0, float_to_quantized(-1.0, min_val, max_val, num_bits));
        // 2.f which lies in the middle of the range should map to the middle of the
        // quantized range.
        assert_eq!(
            1u32 << (num_bits - 1),
            float_to_quantized(2.0, min_val, max_val, num_bits)
        );
        // 4.f should map to the highest quantized value.
        assert_eq!(
            (1u32 << num_bits) - 1,
            float_to_quantized(4.0, min_val, max_val, num_bits)
        );
        // A value above the floating point maximum should also map to the highest
        // quantized value.
        assert_eq!(
            (1u32 << num_bits) - 1,
            float_to_quantized(5.0, min_val, max_val, num_bits)
        );
    }

    fn dequantize(two_stage: bool, x: u32, min_val: f32, max_val: f32, num_bits: i32) -> f32 {
        if two_stage {
            let params = get_quantization_params(min_val, max_val, num_bits);
            quantized_to_float_with_quant_params(x, &params)
        } else {
            quantized_to_float(x, min_val, max_val, num_bits)
        }
    }

    /// The single parameterized test, run with both single stage and two
    /// stage dequantization.
    fn check_quantized_to_float(two_stage_dequantization: bool) {
        let min_val = 0.0f32;
        let max_val = 4.0f32;
        let max_abs_err = (max_val - min_val) * 1e-5;
        let num_bits = 16;
        let dq = |x| dequantize(two_stage_dequantization, x, min_val, max_val, num_bits);

        // Quantized 0 should map to `min_vals`.
        assert_eq!(min_val, dq(0));
        // Middle of the quantized range should map to the middle of the floating
        // point range.
        assert!(((max_val + min_val) / 2.0 - dq(1 << (num_bits - 1))).abs() <= max_abs_err);
        // The highest quantized value should map to `max_val`.
        assert!((max_val - dq((1 << num_bits) - 1)).abs() <= max_abs_err);
        // A value above the quantized maximum should also map to the highest
        // floating point value.
        assert!((max_val - dq((1 << num_bits) - 1)).abs() <= max_abs_err);
    }

    /// `std::clamp` with a range whose bounds are inverted does not panic.
    #[test]
    fn float_to_quantized_inverted_range_does_not_panic() {
        let quantized = float_to_quantized(2.0, 4.0, 0.0, 16);
        assert!(quantized < (1u32 << 16));
    }

    #[test]
    fn quantized_to_float_single_stage() {
        check_quantized_to_float(false);
    }

    #[test]
    fn quantized_to_float_two_stage() {
        check_quantized_to_float(true);
    }
}

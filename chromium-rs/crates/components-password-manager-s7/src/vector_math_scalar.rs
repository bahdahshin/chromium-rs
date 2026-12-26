// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `third_party/blink/renderer/platform/audio/vector_math_scalar.h`:
//! `blink::vector_math::scalar`.
//!
//! The C++ `Conv` unrolls the loop for filter sizes 32, 64 and 128. Each
//! unrolled step adds the same product to `sum` in the same order as the plain
//! loop, so one loop gives the same floating-point results for every size.
//!
//! The C++ functions take `base::span`s, and in-place calls are allowed. Rust
//! does not allow a mutable and a shared slice to be the same memory, so the
//! in-place case is not ported. `zvmul` still reads every input before it
//! writes, as the C++ does.

/// `ClampTo<float>(value, low, high)`, from `wtf/math_extras.h`. The C++ takes
/// the `ClampToDirectComparison` path for float limits and a float value: it
/// returns `max` when `value >= max`, `min` when `value <= min`, and otherwise
/// `value`. A NaN value is returned as it is.
fn clamp_to(value: f32, min: f32, max: f32) -> f32 {
    if value >= max {
        return max;
    }
    if value <= min {
        return min;
    }
    value
}

/// `std::max(a, b)`: returns `b` only when `a < b`. With a NaN, this returns
/// `a`, as the C++ does.
fn cpp_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `Conv(source, filter, dest, prepared_filter)`. The `prepared_filter` is not
/// used, as in the C++.
///
/// Only contiguous convolution is implemented.
///
/// # Panics
///
/// Panics when `filter` is empty, or when `source` is shorter than
/// `dest.len() + filter.len() - 1`.
pub fn conv(source: &[f32], filter: &[f32], dest: &mut [f32], _prepared_filter: &[f32]) {
    let frames_to_process = dest.len();
    let filter_size = filter.len();
    // CHECK_GT(filter_size, 0u) and CHECK_GE(...).
    assert!(filter_size > 0, "Conv: empty filter");
    assert!(
        source.len() >= frames_to_process + filter_size - 1,
        "Conv: source is too short"
    );
    for (i, out) in dest.iter_mut().enumerate() {
        let mut sum = 0.0_f32;
        for j in 0..filter_size {
            sum += source[i + j] * filter[filter_size - 1 - j];
        }
        *out = sum;
    }
}

/// `Vadd`.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn vadd(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    assert_eq!(source1.len(), dest.len());
    assert_eq!(source2.len(), dest.len());
    for (i, out) in dest.iter_mut().enumerate() {
        *out = source1[i] + source2[i];
    }
}

/// `Vsub`.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn vsub(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    assert_eq!(source1.len(), dest.len());
    assert_eq!(source2.len(), dest.len());
    for (i, out) in dest.iter_mut().enumerate() {
        *out = source1[i] - source2[i];
    }
}

/// `Vclip`.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn vclip(source: &[f32], low_threshold: f32, high_threshold: f32, dest: &mut [f32]) {
    assert_eq!(source.len(), dest.len());
    for (i, out) in dest.iter_mut().enumerate() {
        *out = clamp_to(source[i], low_threshold, high_threshold);
    }
}

/// `Vmaxmgv`: the largest absolute value, starting from 0.
pub fn vmaxmgv(source: &[f32]) -> f32 {
    let mut max = 0.0_f32;
    for sample in source {
        max = cpp_max(max, sample.abs());
    }
    max
}

/// `Vmul`.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn vmul(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    assert_eq!(source1.len(), dest.len());
    assert_eq!(source2.len(), dest.len());
    for (i, out) in dest.iter_mut().enumerate() {
        *out = source1[i] * source2[i];
    }
}

/// `Vsma`: adds `scale * source` to `dest`.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn vsma(source: &[f32], scale: f32, dest: &mut [f32]) {
    assert_eq!(source.len(), dest.len());
    for (i, out) in dest.iter_mut().enumerate() {
        *out += scale * source[i];
    }
}

/// `Vsmul`: `dest = scale * source`.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn vsmul(source: &[f32], scale: f32, dest: &mut [f32]) {
    assert_eq!(source.len(), dest.len());
    for (i, out) in dest.iter_mut().enumerate() {
        *out = scale * source[i];
    }
}

/// `Vsadd`: `dest = source + addend`.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn vsadd(source: &[f32], addend: f32, dest: &mut [f32]) {
    assert_eq!(source.len(), dest.len());
    for (i, out) in dest.iter_mut().enumerate() {
        *out = source[i] + addend;
    }
}

/// `Vsvesq`: the sum of squares, starting from 0.
pub fn vsvesq(source: &[f32]) -> f32 {
    let mut sum = 0.0_f32;
    for sample in source {
        sum += sample * sample;
    }
    sum
}

/// `Zvmul`: complex multiplication of two vectors, stored as separate real and
/// imaginary parts.
///
/// # Panics
///
/// Panics when the lengths differ.
pub fn zvmul(
    real1: &[f32],
    imag1: &[f32],
    real2: &[f32],
    imag2: &[f32],
    real_dest: &mut [f32],
    imag_dest: &mut [f32],
) {
    let n = real_dest.len();
    assert_eq!(real1.len(), n);
    assert_eq!(imag1.len(), n);
    assert_eq!(real2.len(), n);
    assert_eq!(imag2.len(), n);
    assert_eq!(imag_dest.len(), n);
    for i in 0..n {
        let real_result = real1[i] * real2[i] - imag1[i] * imag2[i];
        let imag_result = real1[i] * imag2[i] + imag1[i] * real2[i];
        real_dest[i] = real_result;
        imag_dest[i] = imag_result;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conv_applies_the_filter_reversed() {
        // dest[i] = sum_j source[i + j] * filter[last - j].
        let source = [1.0, 2.0, 3.0, 4.0];
        let filter = [1.0, 10.0];
        let mut dest = [0.0; 3];
        conv(&source, &filter, &mut dest, &[]);
        // i=0: 1*10 + 2*1 = 12; i=1: 2*10 + 3*1 = 23; i=2: 3*10 + 4*1 = 34.
        assert_eq!(dest, [12.0, 23.0, 34.0]);
    }

    #[test]
    fn conv_matches_for_unrolled_filter_size() {
        let source: Vec<f32> = (0..40).map(|v| v as f32).collect();
        let filter = [0.5_f32; 32];
        let mut dest = [0.0_f32; 4];
        conv(&source, &filter, &mut dest, &[]);
        let expected: f32 = (0..32).map(|j| (j as f32) * 0.5).sum();
        assert_eq!(dest[0], expected);
    }

    #[test]
    #[should_panic]
    fn conv_rejects_empty_filter() {
        let mut dest = [0.0_f32; 1];
        conv(&[1.0], &[], &mut dest, &[]);
    }

    #[test]
    fn elementwise_operations() {
        let a = [1.0, 2.0];
        let b = [3.0, 5.0];
        let mut out = [0.0; 2];
        vadd(&a, &b, &mut out);
        assert_eq!(out, [4.0, 7.0]);
        vsub(&a, &b, &mut out);
        assert_eq!(out, [-2.0, -3.0]);
        vmul(&a, &b, &mut out);
        assert_eq!(out, [3.0, 10.0]);
        vsmul(&a, 2.0, &mut out);
        assert_eq!(out, [2.0, 4.0]);
        vsadd(&a, 1.0, &mut out);
        assert_eq!(out, [2.0, 3.0]);
        vsma(&a, 1.0, &mut out);
        assert_eq!(out, [3.0, 5.0]);
    }

    #[test]
    fn clip_and_reductions() {
        let mut out = [0.0; 3];
        vclip(&[-2.0, 0.5, 9.0], -1.0, 1.0, &mut out);
        assert_eq!(out, [-1.0, 0.5, 1.0]);
        assert_eq!(vmaxmgv(&[-4.0, 3.0]), 4.0);
        assert_eq!(vmaxmgv(&[]), 0.0);
        assert_eq!(vsvesq(&[1.0, -2.0]), 5.0);
    }

    #[test]
    fn complex_multiply() {
        let mut real = [0.0];
        let mut imag = [0.0];
        // (1 + 2i) * (3 + 4i) = -5 + 10i.
        zvmul(&[1.0], &[2.0], &[3.0], &[4.0], &mut real, &mut imag);
        assert_eq!(real, [-5.0]);
        assert_eq!(imag, [10.0]);
    }
}

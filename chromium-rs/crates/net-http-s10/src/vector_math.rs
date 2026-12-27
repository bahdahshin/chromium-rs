// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/audio/vector_math.{h,cc}`:
//! the vector operations of the audio code, as a dispatcher to the scalar
//! implementation.
//!
//! The C++ dispatches to the SIMD code of `cpu/x86` on x86, and to
//! `mac/vector_math_mac` on Apple systems. That code is in no slice, so every
//! function here uses `vector_math_scalar`, which is the C++ fallback for other
//! CPUs. On x86 the SIMD code can round differently from the scalar code.
//!
//! In-place calls, where the source and the destination are the same memory,
//! are not possible with Rust slices. The caller must copy the source first.
//!
//! `PrepareFilterForConv` is not ported. On x86 it fills `prepared_filter` for
//! the x86 `Conv`, and that code is in no slice. The scalar `Conv` ignores
//! `prepared_filter`, so `conv` gives the same result without it.

use components_password_manager_s7::audio_array::AudioFloatArray;
use components_password_manager_s7::vector_math_scalar as scalar;

/// `vector_math::Conv`: contiguous convolution. `prepared_filter` is ignored,
/// as the scalar implementation does.
///
/// # Panics
///
/// Panics as `vector_math_scalar::conv` does: when the filter is empty, or
/// when `source` is shorter than `dest.len() + filter.len() - 1`.
pub fn conv(source: &[f32], filter: &[f32], dest: &mut [f32], prepared_filter: &AudioFloatArray) {
    scalar::conv(source, filter, dest, prepared_filter.as_span());
}

/// `vector_math::Vadd`.
pub fn vadd(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    scalar::vadd(source1, source2, dest);
}

/// `vector_math::Vsub`.
pub fn vsub(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    scalar::vsub(source1, source2, dest);
}

/// `vector_math::Vclip`: clamps each sample to `[low_threshold,
/// high_threshold]`. The C++ DCHECKs (no NaN samples, `low <= high`) are not
/// checked here.
pub fn vclip(source: &[f32], low_threshold: f32, high_threshold: f32, dest: &mut [f32]) {
    scalar::vclip(source, low_threshold, high_threshold, dest);
}

/// `vector_math::Vmaxmgv`: the largest absolute value.
pub fn vmaxmgv(source: &[f32]) -> f32 {
    scalar::vmaxmgv(source)
}

/// `vector_math::Vmul`.
pub fn vmul(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    scalar::vmul(source1, source2, dest);
}

/// `vector_math::Vsma`: `dest[i] += source[i] * scale`.
pub fn vsma(source: &[f32], scale: f32, dest: &mut [f32]) {
    scalar::vsma(source, scale, dest);
}

/// `vector_math::Vsmul`: `dest[i] = source[i] * scale`.
pub fn vsmul(source: &[f32], scale: f32, dest: &mut [f32]) {
    scalar::vsmul(source, scale, dest);
}

/// `vector_math::Vsadd`: `dest[i] = source[i] + addend`.
pub fn vsadd(source: &[f32], addend: f32, dest: &mut [f32]) {
    scalar::vsadd(source, addend, dest);
}

/// `vector_math::Vsvesq`: the sum of the squares.
pub fn vsvesq(source: &[f32]) -> f32 {
    scalar::vsvesq(source)
}

/// `vector_math::Zvmul`: the product of two complex vectors, split into real
/// and imaginary parts.
pub fn zvmul(
    real1: &[f32],
    imag1: &[f32],
    real2: &[f32],
    imag2: &[f32],
    real_dest: &mut [f32],
    imag_dest: &mut [f32],
) {
    scalar::zvmul(real1, imag1, real2, imag2, real_dest, imag_dest);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elementwise_operations() {
        let a = [1.0_f32, 2.0, 3.0, 4.0];
        let b = [10.0_f32, 20.0, 30.0, 40.0];
        let mut dest = [0.0_f32; 4];

        vadd(&a, &b, &mut dest);
        assert_eq!(dest, [11.0, 22.0, 33.0, 44.0]);

        vsub(&b, &a, &mut dest);
        assert_eq!(dest, [9.0, 18.0, 27.0, 36.0]);

        vmul(&a, &b, &mut dest);
        assert_eq!(dest, [10.0, 40.0, 90.0, 160.0]);

        vsmul(&a, 0.5, &mut dest);
        assert_eq!(dest, [0.5, 1.0, 1.5, 2.0]);

        vsadd(&a, -1.0, &mut dest);
        assert_eq!(dest, [0.0, 1.0, 2.0, 3.0]);

        let mut acc = [1.0_f32, 1.0, 1.0, 1.0];
        vsma(&a, 2.0, &mut acc);
        assert_eq!(acc, [3.0, 5.0, 7.0, 9.0]);
    }

    #[test]
    fn reductions() {
        assert_eq!(vsvesq(&[1.0, -2.0, 3.0]), 14.0);
        assert_eq!(vmaxmgv(&[1.0, -5.0, 3.0]), 5.0);
        assert_eq!(vmaxmgv(&[]), 0.0);
    }

    #[test]
    fn clip_limits_each_sample() {
        let source = [-2.0_f32, 0.5, 3.0];
        let mut dest = [0.0_f32; 3];
        vclip(&source, -1.0, 1.0, &mut dest);
        assert_eq!(dest, [-1.0, 0.5, 1.0]);
    }

    #[test]
    fn complex_multiply() {
        // (1 + 2i) * (3 + 4i) = -5 + 10i.
        let mut real = [0.0_f32];
        let mut imag = [0.0_f32];
        zvmul(&[1.0], &[2.0], &[3.0], &[4.0], &mut real, &mut imag);
        assert_eq!(real, [-5.0]);
        assert_eq!(imag, [10.0]);
    }

    #[test]
    fn conv_with_unit_filter_copies_source() {
        let source = [1.0_f32, 2.0, 3.0, 4.0];
        let filter = [1.0_f32];
        let mut dest = [0.0_f32; 4];
        let prepared = AudioFloatArray::new(1);
        conv(&source, &filter, &mut dest, &prepared);
        assert_eq!(dest, [1.0, 2.0, 3.0, 4.0]);
    }
}

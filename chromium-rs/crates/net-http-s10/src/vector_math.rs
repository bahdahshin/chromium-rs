// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/audio/vector_math.{h,cc}`:
//! the vector operations of the audio code.
//!
//! The C++ dispatches to the SIMD code of `cpu/x86` on x86, to
//! `cpu/arm/vector_math_neon` on Arm, and to `mac/vector_math_mac` on Apple
//! systems. This port runs the x86 code, in [`x86`], on every machine: that
//! code is safe Rust with one lane array per register, so it is the same on
//! every CPU. The AVX split follows the AVX support of the CPU where the code
//! runs (`is_x86_feature_detected!` on x86, and no AVX elsewhere). The scalar
//! parts of each call use `vector_math_scalar`, as in C++. The NEON and Apple
//! code is not ported.
//!
//! In-place calls, where the source and the destination are the same memory,
//! are not possible with Rust slices. The caller must copy the source first.

use components_password_manager_s7::audio_array::AudioFloatArray;

pub mod x86;

/// `vector_math::PrepareFilterForConv`: fills `prepared_filter` for
/// [`conv`]. The x86 code fills it with the reversed filter, each value
/// repeated across the register.
pub fn prepare_filter_for_conv(filter: &[f32], prepared_filter: &mut AudioFloatArray) {
    x86::prepare_filter_for_conv(cpu_supports_avx(), filter, prepared_filter);
}

/// `vector_math::Conv`: contiguous convolution. `prepared_filter` is used
/// when it is not empty, as the x86 code does. It must come from
/// [`prepare_filter_for_conv`] for the same filter.
///
/// # Panics
///
/// Panics as `vector_math_scalar::conv` does: when the filter is empty, or
/// when `source` is shorter than `dest.len() + filter.len() - 1`.
pub fn conv(source: &[f32], filter: &[f32], dest: &mut [f32], prepared_filter: &AudioFloatArray) {
    x86::conv(
        cpu_supports_avx(),
        source,
        filter,
        dest,
        prepared_filter.as_span(),
    );
}

/// `vector_math::Vadd`.
pub fn vadd(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    x86::vadd(cpu_supports_avx(), source1, source2, dest);
}

/// `vector_math::Vsub`.
pub fn vsub(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    x86::vsub(cpu_supports_avx(), source1, source2, dest);
}

/// `vector_math::Vclip`: clamps each sample to `[low_threshold,
/// high_threshold]`. The C++ DCHECKs (no NaN samples, `low <= high`) are not
/// checked here.
pub fn vclip(source: &[f32], low_threshold: f32, high_threshold: f32, dest: &mut [f32]) {
    x86::vclip(
        cpu_supports_avx(),
        source,
        low_threshold,
        high_threshold,
        dest,
    );
}

/// `vector_math::Vmaxmgv`: the largest absolute value.
pub fn vmaxmgv(source: &[f32]) -> f32 {
    x86::vmaxmgv(cpu_supports_avx(), source)
}

/// `vector_math::Vmul`.
pub fn vmul(source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    x86::vmul(cpu_supports_avx(), source1, source2, dest);
}

/// `vector_math::Vsma`: `dest[i] += source[i] * scale`.
pub fn vsma(source: &[f32], scale: f32, dest: &mut [f32]) {
    x86::vsma(cpu_supports_avx(), source, scale, dest);
}

/// `vector_math::Vsmul`: `dest[i] = source[i] * scale`.
pub fn vsmul(source: &[f32], scale: f32, dest: &mut [f32]) {
    x86::vsmul(cpu_supports_avx(), source, scale, dest);
}

/// `vector_math::Vsadd`: `dest[i] = source[i] + addend`.
pub fn vsadd(source: &[f32], addend: f32, dest: &mut [f32]) {
    x86::vsadd(cpu_supports_avx(), source, addend, dest);
}

/// `vector_math::Vsvesq`: the sum of the squares.
pub fn vsvesq(source: &[f32]) -> f32 {
    x86::vsvesq(cpu_supports_avx(), source)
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
    x86::zvmul(
        cpu_supports_avx(),
        real1,
        imag1,
        real2,
        imag2,
        real_dest,
        imag_dest,
    );
}

/// The AVX support that the x86 code uses for its split.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn cpu_supports_avx() -> bool {
    std::arch::is_x86_feature_detected!("avx")
}

/// No AVX on other CPUs: the x86 code takes its SSE split.
#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn cpu_supports_avx() -> bool {
    false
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

/// The tests of `vector_math_test.cc`. The C++ harness checks each function on
/// every memory layout and vector size, and on a source or destination whose
/// layout differs from the primary one. A layout here is a float offset into a
/// `Vec<f32>`, so it is the offset of the C++ layout divided by 4 only if the
/// vector starts on a 32-byte boundary, which safe Rust does not guarantee. The
/// x86 code splits each call by the real address, so the mix of aligned and
/// unaligned kernels is not fixed by these tests. Each result is still checked
/// against the reference. The random data uses the same `minstd_rand` seed
/// and the same placement of infinities and NaNs. The uniform distribution is
/// a plain scaling of the generator, so the values differ from the C++ ones.
#[cfg(test)]
mod vector_math_test {
    use super::*;

    /// The float counts of the vector sizes (1024 and 56 bytes).
    const VECTOR_SIZES: [usize; 2] = [256, 14];
    /// The float offsets of the memory layouts (8, 16, 24 and 32 bytes).
    const LAYOUT_OFFSETS: [usize; 4] = [2, 4, 6, 8];
    /// `kFloatArraySize`: the largest vector and its largest offset.
    const FLOAT_ARRAY_SIZE: usize = 264;
    const DESTINATION_COUNT: usize = 4;
    const SOURCE_COUNT: usize = 7;
    const FULLY_FINITE_SOURCE: usize = 4;
    const FULLY_FINITE_SOURCE2: usize = 5;
    const FULLY_NON_NAN_SOURCE: usize = 6;

    /// `std::minstd_rand::min()` and `max()`.
    const MINSTD_MIN: u32 = 1;
    const MINSTD_MAX: u32 = 2_147_483_646;

    /// `std::minstd_rand`.
    struct MinStd(u32);

    impl MinStd {
        fn new(seed: u32) -> Self {
            let state = seed % 2_147_483_647;
            MinStd(if state == 0 { 1 } else { state })
        }

        fn next(&mut self) -> u32 {
            self.0 = ((u64::from(self.0) * 48_271) % 2_147_483_647) as u32;
            self.0
        }

        /// `std::uniform_real_distribution<float>(low, high)` with this engine,
        /// as libstdc++ computes it. `generate_canonical<float, 24>` takes one
        /// output `x` and gives `float(x - min) / 2^31` in float arithmetic. A
        /// result of 1 becomes the float below 1. The distribution then gives
        /// `u * (high - low) + low`, in float.
        fn float_in(&mut self, low: f32, high: f32) -> f32 {
            let mut unit = (self.next() - MINSTD_MIN) as f32 / 2_147_483_648.0_f32;
            if unit >= 1.0 {
                unit = 1.0 - f32::EPSILON / 2.0;
            }
            unit * (high - low) + low
        }

        /// `std::uniform_int_distribution<size_t>(0, n - 1)` with this engine,
        /// as libstdc++ computes it: draws at or above `n * scaling` are
        /// rejected, and the rest are divided by `scaling`.
        fn index(&mut self, n: usize) -> usize {
            let urng_range = u64::from(MINSTD_MAX - MINSTD_MIN);
            let uerange = n as u64;
            let scaling = urng_range / uerange;
            let past = uerange * scaling;
            loop {
                let ret = u64::from(self.next() - MINSTD_MIN);
                if ret < past {
                    return (ret / scaling) as usize;
                }
            }
        }
    }

    /// The buffers of `VectorMathTest`: the sources, which have random data
    /// with infinities and NaNs, and the destinations.
    struct Buffers {
        sources: Vec<Vec<f32>>,
        destinations: Vec<Vec<f32>>,
    }

    impl Buffers {
        fn new() -> Self {
            let mut generator = MinStd::new(3_141_592_653);
            let mut sources: Vec<Vec<f32>> = (0..SOURCE_COUNT)
                .map(|_| {
                    (0..FLOAT_ARRAY_SIZE)
                        .map(|_| generator.float_in(-10.0, 10.0))
                        .collect()
                })
                .collect();
            // Add infinities and NaNs to most sources, in the first half.
            for (i, source) in sources.iter_mut().enumerate() {
                if i == FULLY_FINITE_SOURCE || i == FULLY_FINITE_SOURCE2 {
                    continue;
                }
                source[generator.index(FLOAT_ARRAY_SIZE / 2)] = f32::INFINITY;
                source[generator.index(FLOAT_ARRAY_SIZE / 2)] = f32::NEG_INFINITY;
                if i != FULLY_NON_NAN_SOURCE {
                    source[generator.index(FLOAT_ARRAY_SIZE / 2)] = f32::NAN;
                }
            }
            Buffers {
                sources,
                destinations: vec![vec![0.0; FLOAT_ARRAY_SIZE]; DESTINATION_COUNT],
            }
        }
    }

    /// A vector of the harness: the memory layout index and the size.
    type Vector = (usize, usize);

    /// `GetPrimaryVectors`: every layout and size, in the C++ order.
    fn primary_vectors() -> Vec<Vector> {
        (0..VECTOR_SIZES.len() * LAYOUT_OFFSETS.len())
            .map(|i| {
                (
                    i % LAYOUT_OFFSETS.len(),
                    VECTOR_SIZES[i / LAYOUT_OFFSETS.len()],
                )
            })
            .collect()
    }

    /// `GetSecondaryVectors`: a vector with the layout of the primary one, and
    /// one with the other layout. The other layout is index 1 for the primary
    /// layout 0, and index 0 for the rest.
    fn secondary_vectors(primary: Vector, size: usize) -> [Vector; 2] {
        let other = if primary.0 == 0 { 1 } else { 0 };
        [(primary.0, size), (other, size)]
    }

    fn view(buf: &[f32], (layout, size): Vector) -> &[f32] {
        let offset = LAYOUT_OFFSETS[layout];
        &buf[offset..offset + size]
    }

    fn view_mut(buf: &mut [f32], (layout, size): Vector) -> &mut [f32] {
        let offset = LAYOUT_OFFSETS[layout];
        &mut buf[offset..offset + size]
    }

    /// `Equal` of the C++ test: all NaNs are equal.
    fn equal(a: f32, b: f32) -> bool {
        if a.is_nan() {
            return b.is_nan();
        }
        a == b
    }

    /// `EXPECT_EQ` on two vectors, with `Equal` for the elements.
    fn assert_equal_vectors(expected: &[f32], actual: &[f32]) {
        assert_eq!(expected.len(), actual.len());
        for (i, (&e, &a)) in expected.iter().zip(actual).enumerate() {
            assert!(equal(e, a), "index {i}: expected {e}, got {a}");
        }
    }

    /// `EXPECT_FLOAT_EQ`: equal within 4 units in the last place.
    fn float_eq(a: f32, b: f32) -> bool {
        if a == b {
            return true;
        }
        if a.is_nan() || b.is_nan() || a.is_sign_negative() != b.is_sign_negative() {
            return false;
        }
        a.to_bits().abs_diff(b.to_bits()) <= 4
    }

    /// Checks one binary operation: `source1` with the layout of the primary
    /// vector, `source2` on each secondary layout, and the destination on
    /// each secondary layout. `expected` gives the reference result.
    fn check_binary(op: fn(&[f32], &[f32], &mut [f32]), expected: fn(f32, f32) -> f32) {
        let mut b = Buffers::new();
        for source1_v in primary_vectors() {
            for source2_v in secondary_vectors(source1_v, source1_v.1) {
                let source1 = view(&b.sources[0], source1_v).to_vec();
                let source2 = view(&b.sources[1], source2_v).to_vec();
                let expected_dest: Vec<f32> = source1
                    .iter()
                    .zip(&source2)
                    .map(|(&x, &y)| expected(x, y))
                    .collect();
                for dest_v in secondary_vectors(source1_v, source1_v.1) {
                    op(&source1, &source2, view_mut(&mut b.destinations[1], dest_v));
                    assert_equal_vectors(&expected_dest, view(&b.destinations[1], dest_v));
                }
            }
        }
    }

    /// The draws of the fixture, checked against a run of libstdc++ with g++:
    /// `std::uniform_real_distribution<float>(-10, 10)` and
    /// `std::uniform_int_distribution<size_t>(0, 131)` on `std::minstd_rand`
    /// with the seed 3141592653.
    #[test]
    fn minstd_draws_match_libstdcxx() {
        // The indices come after the four floats, from the same engine.
        let mut generator = MinStd::new(3_141_592_653);
        for expected_bits in [0x3ebe_b580_u32, 0xbdac_e900, 0x4091_ab64, 0xc00a_990c] {
            assert_eq!(generator.float_in(-10.0, 10.0).to_bits(), expected_bits);
        }
        for expected in [97, 68, 89, 21, 106, 18] {
            assert_eq!(generator.index(132), expected);
        }
    }

    #[test]
    fn conv() {
        let mut b = Buffers::new();
        for source_v in primary_vectors() {
            let source = view(&b.sources[FULLY_FINITE_SOURCE], source_v).to_vec();
            for filter_size in [3usize, 32, 64, 128] {
                // The frames are the source length less the filter size, so
                // that the optimized paths are tested.
                if filter_size >= source.len() {
                    break;
                }
                let frames = source.len() - filter_size;
                // The filter of a convolution has stride -1. The reversed
                // filter has stride 1.
                let reversed_filter =
                    view(&b.sources[FULLY_FINITE_SOURCE2], (source_v.0, filter_size)).to_vec();
                let mut expected_dest = vec![0.0_f32; frames];
                for (i, e) in expected_dest.iter_mut().enumerate() {
                    for j in 0..filter_size {
                        *e += source[i + j] * reversed_filter[filter_size - 1 - j];
                    }
                }
                // The C++ test prepares the filter once, and then calls `Conv`
                // with the prepared filter, which selects the SIMD code.
                let mut prepared = AudioFloatArray::new(0);
                super::prepare_filter_for_conv(&reversed_filter, &mut prepared);
                for dest_v in secondary_vectors(source_v, frames) {
                    super::conv(
                        &source,
                        &reversed_filter,
                        view_mut(&mut b.destinations[1], dest_v),
                        &prepared,
                    );
                    let dest = view(&b.destinations[1], dest_v);
                    for i in 0..frames {
                        assert!(
                            (expected_dest[i] - dest[i]).abs() <= 1e-3 * expected_dest[i].abs(),
                            "index {i}: expected {}, got {}",
                            expected_dest[i],
                            dest[i]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn vadd() {
        check_binary(super::vadd, |x, y| x + y);
    }

    #[test]
    fn vsub() {
        check_binary(super::vsub, |x, y| x - y);
    }

    #[test]
    fn vmul() {
        check_binary(super::vmul, |x, y| x * y);
    }

    #[test]
    fn vclip() {
        let mut b = Buffers::new();
        for source_v in primary_vectors() {
            let source = view(&b.sources[FULLY_NON_NAN_SOURCE], source_v).to_vec();
            let thresholds = &b.sources[FULLY_FINITE_SOURCE];
            let low = thresholds[0].min(thresholds[1]);
            let high = thresholds[0].max(thresholds[1]);
            let expected_dest: Vec<f32> = source
                .iter()
                .map(|&x| {
                    if x < low {
                        low
                    } else if x > high {
                        high
                    } else {
                        x
                    }
                })
                .collect();
            for dest_v in secondary_vectors(source_v, source_v.1) {
                super::vclip(&source, low, high, view_mut(&mut b.destinations[1], dest_v));
                assert_equal_vectors(&expected_dest, view(&b.destinations[1], dest_v));
            }
        }
    }

    #[test]
    fn vmaxmgv() {
        let b = Buffers::new();
        for source_index in [FULLY_FINITE_SOURCE, FULLY_NON_NAN_SOURCE] {
            for source_v in primary_vectors() {
                let source = view(&b.sources[source_index], source_v);
                let expected_max = source.iter().fold(0.0_f32, |init, &x| init.max(x.abs()));
                let max = super::vmaxmgv(source);
                assert!(
                    equal(expected_max, max),
                    "expected {expected_max}, got {max}"
                );
            }
        }
    }

    #[test]
    fn vsma() {
        let mut b = Buffers::new();
        for source_v in primary_vectors() {
            let scale = b.sources[1][0];
            let source = view(&b.sources[0], source_v).to_vec();
            let dest_source = view(&b.sources[2], source_v).to_vec();
            let expected_dest: Vec<f32> = source
                .iter()
                .zip(&dest_source)
                .map(|(&x, &d)| d + scale * x)
                .collect();
            for dest_v in secondary_vectors(source_v, source_v.1) {
                view_mut(&mut b.destinations[1], dest_v).copy_from_slice(&dest_source);
                super::vsma(&source, scale, view_mut(&mut b.destinations[1], dest_v));
                let dest = view(&b.destinations[1], dest_v);
                for i in 0..source.len() {
                    if expected_dest[i].is_finite() {
                        assert!(float_eq(expected_dest[i], dest[i]), "index {i}");
                    } else {
                        assert!(equal(expected_dest[i], dest[i]), "index {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn vsmul() {
        let mut b = Buffers::new();
        for source_v in primary_vectors() {
            let scale = b.sources[1][0];
            let source = view(&b.sources[0], source_v).to_vec();
            let expected_dest: Vec<f32> = source.iter().map(|&x| scale * x).collect();
            for dest_v in secondary_vectors(source_v, source_v.1) {
                super::vsmul(&source, scale, view_mut(&mut b.destinations[1], dest_v));
                assert_equal_vectors(&expected_dest, view(&b.destinations[1], dest_v));
            }
        }
    }

    #[test]
    fn vsadd() {
        let mut b = Buffers::new();
        for source_v in primary_vectors() {
            let addend = b.sources[1][0];
            let source = view(&b.sources[0], source_v).to_vec();
            let expected_dest: Vec<f32> = source.iter().map(|&x| addend + x).collect();
            for dest_v in secondary_vectors(source_v, source_v.1) {
                super::vsadd(&source, addend, view_mut(&mut b.destinations[1], dest_v));
                assert_equal_vectors(&expected_dest, view(&b.destinations[1], dest_v));
            }
        }
    }

    #[test]
    fn vsvesq() {
        let b = Buffers::new();
        for source_index in [0, FULLY_FINITE_SOURCE] {
            for source_v in primary_vectors() {
                let source = view(&b.sources[source_index], source_v);
                let expected_sum = source.iter().fold(0.0_f32, |init, &x| init + x * x);
                let sum = super::vsvesq(source);
                if expected_sum.is_finite() {
                    assert!(
                        float_eq(expected_sum, sum),
                        "expected {expected_sum}, got {sum}"
                    );
                } else {
                    assert!(
                        equal(expected_sum, sum),
                        "expected {expected_sum}, got {sum}"
                    );
                }
            }
        }
    }

    #[test]
    fn zvmul() {
        let max = f32::MAX;
        let mut b = Buffers::new();
        // The sources 0 to 3 get values that overflow in the products.
        for i in 0..4 {
            for j in 0..16 {
                let bit = (j >> i) & 1;
                b.sources[i][FLOAT_ARRAY_SIZE / 2 + j] = if bit == 1 { -max } else { max };
            }
        }
        for real1_v in primary_vectors() {
            let real1 = view(&b.sources[0], real1_v).to_vec();
            let imag1 = view(&b.sources[1], real1_v).to_vec();
            let real2 = view(&b.sources[2], real1_v).to_vec();
            let imag2 = view(&b.sources[3], real1_v).to_vec();
            let overflow_start = FLOAT_ARRAY_SIZE / 2;
            let overflow_end = overflow_start + 16;
            let source_offset = LAYOUT_OFFSETS[real1_v.0];
            let mut expected_real = vec![0.0_f32; real1.len()];
            let mut expected_imag = vec![0.0_f32; real1.len()];
            for i in 0..real1.len() {
                expected_real[i] = real1[i] * real2[i] - imag1[i] * imag2[i];
                expected_imag[i] = real1[i] * imag2[i] + imag1[i] * real2[i];
                let source_index = source_offset + i;
                if (overflow_start..overflow_end).contains(&source_index) {
                    assert!(expected_real[i].is_infinite() || expected_real[i].is_nan());
                    assert!(expected_imag[i].is_infinite() || expected_imag[i].is_nan());
                }
            }
            for dest_real_v in secondary_vectors(real1_v, real1_v.1) {
                let mut dest_imag = b.destinations[3].clone();
                let mut dest_real = b.destinations[2].clone();
                super::zvmul(
                    &real1,
                    &imag1,
                    &real2,
                    &imag2,
                    view_mut(&mut dest_real, dest_real_v),
                    view_mut(&mut dest_imag, real1_v),
                );
                let got_real = view(&dest_real, dest_real_v);
                let got_imag = view(&dest_imag, real1_v);
                for i in 0..real1.len() {
                    if expected_real[i].is_finite() {
                        assert!(float_eq(expected_real[i], got_real[i]), "real {i}");
                    } else {
                        assert!(equal(expected_real[i], got_real[i]), "real {i}");
                    }
                    if expected_imag[i].is_finite() {
                        assert!(float_eq(expected_imag[i], got_imag[i]), "imag {i}");
                    } else {
                        assert!(equal(expected_imag[i], got_imag[i]), "imag {i}");
                    }
                }
            }
        }
    }
}

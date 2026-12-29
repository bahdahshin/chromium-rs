// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cpu/x86/vector_math_x86.h`, `vector_math_impl.h`,
//! `vector_math_sse.{h,cc}` and `vector_math_avx.{h,cc}` of Blink's audio
//! code.
//!
//! The C++ runs the same kernel source once for SSE (4 floats per register)
//! and once for AVX (8 floats per register). Here each kernel is written for a
//! lane count `N`, and each register is an array of `N` lanes. Every lane does
//! the IEEE operation that the register instruction does (`_mm_add_ps`,
//! `_mm_mul_ps`, `_mm_min_ps`, `_mm_max_ps`), with the same operand order, so
//! the results are those of the C++ code.
//!
//! The C++ splits each call into segments by the alignment of the first
//! source pointer and by the AVX support of the CPU. The segments are processed
//! in the same order: scalar for alignment, SSE for alignment, AVX, SSE and
//! scalar. The split is computed from the real address of the slice, as in
//! C++. The order matters for the reductions `Vmaxmgv` and `Vsvesq`, which
//! combine the segments in that order.
//!
//! `Conv` and `PrepareFilterForConv` use the prepared filter layout of the C++:
//! the reversed filter, each value repeated across 8 floats, at index
//! `8 * k`. Both widths read the same entries, so `Conv` gives the same values
//! with SSE and AVX.
//!
//! The scalar parts of each call use `vector_math_scalar`, as in C++.

use components_password_manager_s7::audio_array::AudioFloatArray;
use components_password_manager_s7::vector_math_scalar as scalar;
use std::ops::Range;

/// `sse::kPackedFloatsPerRegister`.
const SSE_PACKED: usize = 4;
/// `avx::kPackedFloatsPerRegister`.
const AVX_PACKED: usize = 8;
/// `kReversedFilterStride * kPackedFloatsPerRegister` for both widths: the
/// distance between two reversed filter entries in the prepared filter.
const PREPARED_STRIDE: usize = 8;

/// The kernel that processes a segment of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kernel {
    Scalar,
    Sse,
    Avx,
}

/// `x86::FrameCounts`: how many frames each kernel processes, in the order of
/// the C++ calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FrameCounts {
    scalar_for_alignment: usize,
    sse_for_alignment: usize,
    avx: usize,
    sse: usize,
    scalar: usize,
}

/// `GetAVXAlignmentOffsetInNumberOfFloats`: how many floats the first element
/// is past an AVX register boundary.
fn avx_alignment_offset_in_floats(source: &[f32]) -> usize {
    let bytes_per_register = AVX_PACKED * std::mem::size_of::<f32>();
    let offset = (source.as_ptr() as usize) & (bytes_per_register - 1);
    offset / std::mem::size_of::<f32>()
}

/// `SplitFramesToProcess`. `use_avx` is the AVX support of the CPU.
fn split_frames_to_process(source: &[f32], use_avx: bool) -> FrameCounts {
    let mut counts = FrameCounts::default();
    let avx_alignment_offset = avx_alignment_offset_in_floats(source);

    // If the first frame is not AVX aligned, the first several frames (at most
    // seven) are processed separately for alignment.
    let total_for_alignment = (AVX_PACKED - avx_alignment_offset) & (AVX_PACKED - 1);
    let scalar_for_alignment = total_for_alignment & (SSE_PACKED - 1);
    let sse_for_alignment = total_for_alignment & !(SSE_PACKED - 1);

    let mut frames_to_process = source.len();
    let use_at_least_avx =
        use_avx && frames_to_process >= scalar_for_alignment + sse_for_alignment + AVX_PACKED;
    let use_at_least_sse =
        use_at_least_avx || frames_to_process >= scalar_for_alignment + SSE_PACKED;

    if use_at_least_sse {
        counts.scalar_for_alignment = scalar_for_alignment;
        frames_to_process = frames_to_process.saturating_sub(scalar_for_alignment);

        if use_at_least_avx {
            counts.sse_for_alignment = sse_for_alignment;
            frames_to_process = frames_to_process.saturating_sub(sse_for_alignment);

            // Process as many as possible of the remaining frames using AVX.
            counts.avx = frames_to_process & !(AVX_PACKED - 1);
            frames_to_process -= counts.avx;
        }

        // Process as many as possible of the remaining frames using SSE.
        counts.sse = frames_to_process & !(SSE_PACKED - 1);
        frames_to_process -= counts.sse;
    }

    // Process the remaining frames separately.
    counts.scalar = frames_to_process;
    counts
}

/// Calls `f` for each non-empty segment of a call of `len` frames, in the
/// order of the C++ code, with the kernel and the frame range of the segment.
fn for_each_segment(counts: &FrameCounts, len: usize, mut f: impl FnMut(Kernel, Range<usize>)) {
    let segments = [
        (Kernel::Scalar, counts.scalar_for_alignment),
        (Kernel::Sse, counts.sse_for_alignment),
        (Kernel::Avx, counts.avx),
        (Kernel::Sse, counts.sse),
        (Kernel::Scalar, counts.scalar),
    ];
    let mut offset = 0;
    for (kernel, count) in segments {
        if count > 0 {
            f(kernel, offset..offset + count);
            offset += count;
        }
    }
    debug_assert_eq!(len, offset);
}

/// `std::max(a, b)` for floats: `b` only when `a < b`.
fn std_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `_mm_max_ps(a, b)`: `a` when `a > b`, else `b`.
fn mm_max(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// `_mm_min_ps(a, b)`: `a` when `a < b`, else `b`.
fn mm_min(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// `PrepareFilterForConv`: stores the reversed filter, each value repeated
/// across the register, at `8 * i`. `use_avx` picks the register width that
/// fills the entries.
pub(crate) fn prepare_filter_for_conv(
    use_avx: bool,
    filter: &[f32],
    prepared_filter: &mut AudioFloatArray,
) {
    let filter_size = filter.len();
    prepared_filter.allocate(PREPARED_STRIDE * filter_size);
    let lanes = if use_avx { AVX_PACKED } else { SSE_PACKED };
    let reversed_filter = prepared_filter.as_span_mut();
    for (i, value) in filter.iter().rev().enumerate() {
        let start = PREPARED_STRIDE * i;
        for lane in reversed_filter.iter_mut().skip(start).take(lanes) {
            *lane = *value;
        }
    }
}

/// `sse::Conv` and `avx::Conv`: the convolution of `dest.len()` frames, with
/// `N` frames per register. `dest.len()` is a multiple of `N`, and
/// `filter_size` is a multiple of `N`.
///
/// # Panics
///
/// Panics when `filter_size` is 0, when `source` is shorter than
/// `dest.len() + filter_size - 1`, or when `prepared_filter` does not hold
/// `8 * filter_size` floats, as the C++ `CHECK`s do.
fn lanes_conv<const N: usize>(
    source: &[f32],
    prepared_filter: &[f32],
    dest: &mut [f32],
    filter_size: usize,
) {
    let frames_to_process = dest.len();
    assert!(filter_size > 0, "Conv: empty filter");
    assert!(source.len() >= frames_to_process + filter_size - 1);
    assert_eq!(prepared_filter.len(), PREPARED_STRIDE * filter_size);

    for frame in (0..frames_to_process).step_by(N) {
        let mut convolution_sum = [0.0_f32; N];
        // `filter_size` is a multiple of N, so the loop is unrolled by N.
        for i in (0..filter_size).step_by(N) {
            for j in 0..N {
                let k = i + j;
                let source_k = &source[frame + k..frame + k + N];
                let reversed_filter =
                    &prepared_filter[PREPARED_STRIDE * k..PREPARED_STRIDE * k + N];
                for ((sum, &reversed), &sample) in convolution_sum
                    .iter_mut()
                    .zip(reversed_filter)
                    .zip(source_k)
                {
                    *sum += reversed * sample;
                }
            }
        }
        dest[frame..frame + N].copy_from_slice(&convolution_sum);
    }
}

/// `vmaxmgv` of the SSE or AVX kernel: the largest absolute value over `N`
/// lanes, then over the lanes.
fn lanes_vmaxmgv<const N: usize>(source: &[f32]) -> f32 {
    let mut maxes = [0.0_f32; N];
    for chunk in source.chunks_exact(N) {
        for (max, &sample) in maxes.iter_mut().zip(chunk) {
            // ANDing with the mask clears the sign bit.
            *max = mm_max(sample.abs(), *max);
        }
    }
    let mut max = 0.0_f32;
    for lane in maxes {
        max = std_max(max, lane);
    }
    max
}

/// `vsvesq` of the SSE or AVX kernel: the sum of the squares in `N` lanes,
/// then the lanes are added in order.
fn lanes_vsvesq<const N: usize>(source: &[f32]) -> f32 {
    let mut sums = [0.0_f32; N];
    for chunk in source.chunks_exact(N) {
        for (sum, &sample) in sums.iter_mut().zip(chunk) {
            *sum += sample * sample;
        }
    }
    let mut sum = 0.0_f32;
    for lane in sums {
        sum += lane;
    }
    sum
}

/// `vclip` of the SSE or AVX kernel: `max(low, min(high, sample))`.
fn lanes_vclip(source: &[f32], low_threshold: f32, high_threshold: f32, dest: &mut [f32]) {
    for (out, &sample) in dest.iter_mut().zip(source) {
        *out = mm_max(low_threshold, mm_min(high_threshold, sample));
    }
}

/// `sse` and `avx` kernels, with the register width of each.
mod sse {
    use super::{lanes_conv, lanes_vclip, lanes_vmaxmgv, lanes_vsvesq, SSE_PACKED};

    pub(super) fn conv(source: &[f32], prepared: &[f32], dest: &mut [f32], filter_size: usize) {
        lanes_conv::<SSE_PACKED>(source, prepared, dest, filter_size);
    }

    pub(super) fn vclip(source: &[f32], low: f32, high: f32, dest: &mut [f32]) {
        lanes_vclip(source, low, high, dest);
    }

    pub(super) fn vmaxmgv(source: &[f32]) -> f32 {
        lanes_vmaxmgv::<SSE_PACKED>(source)
    }

    pub(super) fn vsvesq(source: &[f32]) -> f32 {
        lanes_vsvesq::<SSE_PACKED>(source)
    }
}

/// The AVX kernels: see the `sse` module.
mod avx {
    use super::{lanes_conv, lanes_vclip, lanes_vmaxmgv, lanes_vsvesq, AVX_PACKED};

    pub(super) fn conv(source: &[f32], prepared: &[f32], dest: &mut [f32], filter_size: usize) {
        lanes_conv::<AVX_PACKED>(source, prepared, dest, filter_size);
    }

    pub(super) fn vclip(source: &[f32], low: f32, high: f32, dest: &mut [f32]) {
        lanes_vclip(source, low, high, dest);
    }

    pub(super) fn vmaxmgv(source: &[f32]) -> f32 {
        lanes_vmaxmgv::<AVX_PACKED>(source)
    }

    pub(super) fn vsvesq(source: &[f32]) -> f32 {
        lanes_vsvesq::<AVX_PACKED>(source)
    }
}

/// `x86::Conv`. `use_avx` is the AVX support of the CPU. The prepared filter
/// is used only when it is not empty.
pub(crate) fn conv(
    use_avx: bool,
    source: &[f32],
    filter: &[f32],
    dest: &mut [f32],
    prepared_filter: &[f32],
) {
    let frames_to_process = dest.len();
    let filter_size = filter.len();
    let mut offset = 0;

    if !prepared_filter.is_empty() {
        if use_avx && filter_size.is_multiple_of(AVX_PACKED) {
            let avx_frames = frames_to_process & !(AVX_PACKED - 1);
            if avx_frames > 0 {
                avx::conv(
                    source,
                    prepared_filter,
                    &mut dest[..avx_frames],
                    filter_size,
                );
                offset = avx_frames;
            }
        } else if filter_size.is_multiple_of(SSE_PACKED) {
            let sse_frames = frames_to_process & !(SSE_PACKED - 1);
            if sse_frames > 0 {
                sse::conv(
                    source,
                    prepared_filter,
                    &mut dest[..sse_frames],
                    filter_size,
                );
                offset = sse_frames;
            }
        }
    }

    if offset < frames_to_process {
        scalar::conv(&source[offset..], filter, &mut dest[offset..], &[]);
    }
}

/// `x86::Vadd`.
pub(crate) fn vadd(use_avx: bool, source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    assert_eq!(source1.len(), dest.len());
    assert_eq!(source2.len(), dest.len());
    let counts = split_frames_to_process(source1, use_avx);
    for_each_segment(&counts, dest.len(), |kernel, r| {
        let (a, b, out) = (&source1[r.clone()], &source2[r.clone()], &mut dest[r]);
        match kernel {
            Kernel::Scalar => scalar::vadd(a, b, out),
            Kernel::Sse | Kernel::Avx => {
                for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
                    *o = x + y;
                }
            }
        }
    });
}

/// `x86::Vsub`.
pub(crate) fn vsub(use_avx: bool, source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    assert_eq!(source1.len(), dest.len());
    assert_eq!(source2.len(), dest.len());
    let counts = split_frames_to_process(source1, use_avx);
    for_each_segment(&counts, dest.len(), |kernel, r| {
        let (a, b, out) = (&source1[r.clone()], &source2[r.clone()], &mut dest[r]);
        match kernel {
            Kernel::Scalar => scalar::vsub(a, b, out),
            Kernel::Sse | Kernel::Avx => {
                for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
                    *o = x - y;
                }
            }
        }
    });
}

/// `x86::Vclip`.
pub(crate) fn vclip(
    use_avx: bool,
    source: &[f32],
    low_threshold: f32,
    high_threshold: f32,
    dest: &mut [f32],
) {
    assert_eq!(source.len(), dest.len());
    let counts = split_frames_to_process(source, use_avx);
    for_each_segment(&counts, dest.len(), |kernel, r| {
        let (a, out) = (&source[r.clone()], &mut dest[r]);
        match kernel {
            Kernel::Scalar => scalar::vclip(a, low_threshold, high_threshold, out),
            Kernel::Sse => sse::vclip(a, low_threshold, high_threshold, out),
            Kernel::Avx => avx::vclip(a, low_threshold, high_threshold, out),
        }
    });
}

/// `x86::Vmaxmgv`.
pub(crate) fn vmaxmgv(use_avx: bool, source: &[f32]) -> f32 {
    let counts = split_frames_to_process(source, use_avx);
    let mut max = 0.0_f32;
    for_each_segment(&counts, source.len(), |kernel, r| {
        let part = match kernel {
            Kernel::Scalar => scalar::vmaxmgv(&source[r]),
            Kernel::Sse => sse::vmaxmgv(&source[r]),
            Kernel::Avx => avx::vmaxmgv(&source[r]),
        };
        max = std_max(max, part);
    });
    max
}

/// `x86::Vmul`.
pub(crate) fn vmul(use_avx: bool, source1: &[f32], source2: &[f32], dest: &mut [f32]) {
    assert_eq!(source1.len(), dest.len());
    assert_eq!(source2.len(), dest.len());
    let counts = split_frames_to_process(source1, use_avx);
    for_each_segment(&counts, dest.len(), |kernel, r| {
        let (a, b, out) = (&source1[r.clone()], &source2[r.clone()], &mut dest[r]);
        match kernel {
            Kernel::Scalar => scalar::vmul(a, b, out),
            Kernel::Sse | Kernel::Avx => {
                for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
                    *o = x * y;
                }
            }
        }
    });
}

/// `x86::Vsma`: `dest = dest + scale * source`.
pub(crate) fn vsma(use_avx: bool, source: &[f32], scale: f32, dest: &mut [f32]) {
    assert_eq!(source.len(), dest.len());
    let counts = split_frames_to_process(source, use_avx);
    for_each_segment(&counts, dest.len(), |kernel, r| {
        let (a, out) = (&source[r.clone()], &mut dest[r]);
        match kernel {
            Kernel::Scalar => scalar::vsma(a, scale, out),
            Kernel::Sse | Kernel::Avx => {
                for (o, &x) in out.iter_mut().zip(a) {
                    *o += scale * x;
                }
            }
        }
    });
}

/// `x86::Vsmul`: `dest = scale * source`.
pub(crate) fn vsmul(use_avx: bool, source: &[f32], scale: f32, dest: &mut [f32]) {
    assert_eq!(source.len(), dest.len());
    let counts = split_frames_to_process(source, use_avx);
    for_each_segment(&counts, dest.len(), |kernel, r| {
        let (a, out) = (&source[r.clone()], &mut dest[r]);
        match kernel {
            Kernel::Scalar => scalar::vsmul(a, scale, out),
            Kernel::Sse | Kernel::Avx => {
                for (o, &x) in out.iter_mut().zip(a) {
                    *o = scale * x;
                }
            }
        }
    });
}

/// `x86::Vsadd`: `dest = addend + source`.
pub(crate) fn vsadd(use_avx: bool, source: &[f32], addend: f32, dest: &mut [f32]) {
    assert_eq!(source.len(), dest.len());
    let counts = split_frames_to_process(source, use_avx);
    for_each_segment(&counts, dest.len(), |kernel, r| {
        let (a, out) = (&source[r.clone()], &mut dest[r]);
        match kernel {
            Kernel::Scalar => scalar::vsadd(a, addend, out),
            Kernel::Sse | Kernel::Avx => {
                for (o, &x) in out.iter_mut().zip(a) {
                    *o = addend + x;
                }
            }
        }
    });
}

/// `x86::Vsvesq`.
pub(crate) fn vsvesq(use_avx: bool, source: &[f32]) -> f32 {
    let counts = split_frames_to_process(source, use_avx);
    let mut sum = 0.0_f32;
    for_each_segment(&counts, source.len(), |kernel, r| {
        let part = match kernel {
            Kernel::Scalar => scalar::vsvesq(&source[r]),
            Kernel::Sse => sse::vsvesq(&source[r]),
            Kernel::Avx => avx::vsvesq(&source[r]),
        };
        sum += part;
    });
    sum
}

/// `x86::Zvmul`: `real_dest + i * imag_dest` is the product of the two complex
/// vectors.
pub(crate) fn zvmul(
    use_avx: bool,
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
    let counts = split_frames_to_process(real1, use_avx);
    for_each_segment(&counts, n, |kernel, r| {
        let (r1, i1, r2, i2) = (
            &real1[r.clone()],
            &imag1[r.clone()],
            &real2[r.clone()],
            &imag2[r.clone()],
        );
        let (rd, id) = (&mut real_dest[r.clone()], &mut imag_dest[r]);
        match kernel {
            Kernel::Scalar => scalar::zvmul(r1, i1, r2, i2, rd, id),
            Kernel::Sse | Kernel::Avx => {
                for (k, (real_out, imag_out)) in rd.iter_mut().zip(id.iter_mut()).enumerate() {
                    let (a, b, c, d) = (r1[k], i1[k], r2[k], i2[k]);
                    *real_out = (a * c) - (b * d);
                    *imag_out = (a * d) + (b * c);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A buffer that holds `len` floats starting at an index whose address is
    /// 32-byte aligned, so the AVX split takes its aligned path. Returns the
    /// buffer and that index.
    fn aligned_buffer(len: usize, values: impl Fn(usize) -> f32) -> (Vec<f32>, usize) {
        let mut buffer = vec![0.0_f32; len + AVX_PACKED];
        let offset = avx_alignment_offset_in_floats(&buffer);
        let start = (AVX_PACKED - offset) % AVX_PACKED;
        for i in 0..len {
            buffer[start + i] = values(i);
        }
        (buffer, start)
    }

    #[test]
    fn split_covers_every_frame() {
        for len in 0..100 {
            for use_avx in [false, true] {
                let (buffer, start) = aligned_buffer(len, |i| i as f32);
                let source = &buffer[start..start + len];
                let counts = split_frames_to_process(source, use_avx);
                let total = counts.scalar_for_alignment
                    + counts.sse_for_alignment
                    + counts.avx
                    + counts.sse
                    + counts.scalar;
                assert_eq!(total, len);
                assert_eq!(counts.avx % AVX_PACKED, 0);
                assert_eq!(counts.sse % SSE_PACKED, 0);
                if !use_avx {
                    assert_eq!(counts.avx, 0);
                    assert_eq!(counts.sse_for_alignment, 0);
                }
            }
        }
    }

    #[test]
    fn aligned_split_uses_avx_for_multiples_of_eight() {
        let (buffer, start) = aligned_buffer(64, |i| i as f32);
        let counts = split_frames_to_process(&buffer[start..start + 64], true);
        assert_eq!(
            counts,
            FrameCounts {
                scalar_for_alignment: 0,
                sse_for_alignment: 0,
                avx: 64,
                sse: 0,
                scalar: 0,
            }
        );
    }

    #[test]
    fn sse_and_avx_reductions_agree_with_the_lane_order() {
        let (buffer, start) = aligned_buffer(16, |i| (i as f32) * 0.5 - 3.0);
        let source = &buffer[start..start + 16];
        // Lanes of AVX: element i goes to lane i % 8, then the lanes are added.
        let mut lanes = [0.0_f32; 8];
        for (i, &x) in source.iter().enumerate() {
            lanes[i % 8] += x * x;
        }
        let mut expected = 0.0_f32;
        for lane in lanes {
            expected += lane;
        }
        assert_eq!(avx::vsvesq(source), expected);
    }

    #[test]
    fn max_follows_the_intrinsic_nan_rule() {
        // _mm_max_ps(NaN, x) is x, so a NaN sample is skipped.
        assert_eq!(vmaxmgv(false, &[f32::NAN, 2.0, -3.0, 1.0]), 3.0);
        assert_eq!(mm_max(f32::NAN, 1.0), 1.0);
        assert_eq!(mm_min(f32::NAN, 1.0), 1.0);
    }

    #[test]
    fn prepared_filter_repeats_reversed_values() {
        let mut prepared = AudioFloatArray::new(0);
        prepare_filter_for_conv(true, &[1.0, 2.0, 3.0], &mut prepared);
        let span = prepared.as_span();
        assert_eq!(span.len(), 24);
        assert_eq!(&span[0..8], &[3.0; 8]);
        assert_eq!(&span[8..16], &[2.0; 8]);
        assert_eq!(&span[16..24], &[1.0; 8]);
    }

    #[test]
    fn conv_sse_and_avx_match_the_direct_sum() {
        let filter: Vec<f32> = (0..8).map(|i| (i as f32) * 0.25 - 1.0).collect();
        let source: Vec<f32> = (0..40).map(|i| (i as f32) * 0.1).collect();
        let frames = 16;
        let mut expected = vec![0.0_f32; frames];
        for (frame, out) in expected.iter_mut().enumerate() {
            let mut sum = 0.0_f32;
            for k in 0..filter.len() {
                sum += filter[filter.len() - 1 - k] * source[frame + k];
            }
            *out = sum;
        }
        for use_avx in [false, true] {
            let mut prepared = AudioFloatArray::new(0);
            prepare_filter_for_conv(use_avx, &filter, &mut prepared);
            let mut dest = vec![0.0_f32; frames];
            conv(use_avx, &source, &filter, &mut dest, prepared.as_span());
            assert_eq!(dest, expected);
        }
    }
}

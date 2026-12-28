// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/wsola_internals.{h,cc}`: utility functions to perform
//! WSOLA (waveform similarity overlap-add) time stretching.
//!
//! The C++ chooses a dot-product routine at run time: AVX2 with FMA, SSE, NEON or
//! plain C. The sums are added in a different order in each one, so the results
//! differ in the last bits. The Rust port uses the same lane layout and the same
//! reduction order as the routine that the C++ picks on the same CPU, so the
//! results are the same. On other architectures the plain C order is used.

use media_base_s1::audio_bus::AudioBus;
use media_base_s1::limits::MAX_CHANNELS;

/// `media::internal::Interval`: an inclusive range of block indices.
pub type Interval = (usize, usize);

/// `InInterval`: whether `n` lies in the closed interval `q`.
fn in_interval(n: usize, q: Interval) -> bool {
    n >= q.0 && n <= q.1
}

/// How the sum of products of one channel is accumulated: `lanes` partial sums,
/// reduced in the order of the C++ routine. With one lane this is the plain
/// sequential sum of `MultiChannelDotProduct_C`. The product is fused into the
/// add when `fused` is set (AVX2 with FMA).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Accumulation {
    lanes: usize,
    fused: bool,
}

/// The variant that `MultiChannelDotProduct` uses on this target.
fn selected_accumulation() -> Accumulation {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
        {
            Accumulation {
                lanes: 8,
                fused: true,
            }
        } else {
            Accumulation {
                lanes: 4,
                fused: false,
            }
        }
    }
    #[cfg(any(target_arch = "aarch64", target_arch = "arm"))]
    {
        Accumulation {
            lanes: 4,
            fused: false,
        }
    }
    #[cfg(not(any(
        target_arch = "x86",
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "arm"
    )))]
    {
        Accumulation {
            lanes: 1,
            fused: false,
        }
    }
}

/// The dot product of two slices of the same length, accumulated as `how` says.
fn channel_dot_product(a: &[f32], b: &[f32], how: Accumulation) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let lanes = how.lanes;
    let n = a.len();
    let rem = n % lanes;
    let last_index = n - rem;
    // First sum all whole groups of `lanes` frames.
    let mut m = [0.0f32; 8];
    for s in (0..last_index).step_by(lanes) {
        for i in 0..lanes {
            let (x, y) = (a[s + i], b[s + i]);
            m[i] = if how.fused {
                x.mul_add(y, m[i])
            } else {
                m[i] + x * y
            };
        }
    }
    // Reduce to one value, in the order of the C++ intrinsics.
    let reduced = match lanes {
        8 => {
            // Fold the upper 128 bits into the lower 128 bits, then
            // (x0 + x2) + (x1 + x3).
            let x = [m[0] + m[4], m[1] + m[5], m[2] + m[6], m[3] + m[7]];
            (x[0] + x[2]) + (x[1] + x[3])
        }
        4 => (m[0] + m[2]) + (m[1] + m[3]),
        _ => m[0],
    };
    if rem == 0 {
        return reduced;
    }
    // The remainder is summed separately, as `std::inner_product` does, and
    // added to the vector result.
    let tail =
        std::iter::zip(&a[last_index..], &b[last_index..]).fold(0.0f32, |s, (x, y)| s + x * y);
    reduced + tail
}

/// `MultiChannelSimilarityMeasure`: sums the normalized dot products.
///
/// # Panics
///
/// Panics when the three slices do not have the same length (`CHECK_EQ`).
fn multi_channel_similarity_measure(
    dot_prod_a_b: &[f32],
    energy_a: &[f32],
    energy_b: &[f32],
) -> f32 {
    assert_eq!(dot_prod_a_b.len(), energy_a.len());
    assert_eq!(energy_a.len(), energy_b.len());
    const EPSILON: f32 = 1e-12;
    let mut similarity_measure = 0.0f32;
    for (n, dot) in dot_prod_a_b.iter().enumerate() {
        similarity_measure += dot / (energy_a[n] * energy_b[n] + EPSILON).sqrt();
    }
    similarity_measure
}

/// `MultiChannelDotProduct`: for each channel `k`, the dot product of
/// `a`'s channel `k` from `frame_offset_a` and `b`'s channel `k` from
/// `frame_offset_b`, over `num_frames` frames. `dot_product[k]` receives it.
///
/// # Panics
///
/// Panics when `dot_product` does not have one element per channel, or when a
/// range of frames runs past the end of a bus (`CHECK` in the C++ `subspan`).
pub fn multi_channel_dot_product(
    a: &AudioBus<'_>,
    frame_offset_a: usize,
    b: &AudioBus<'_>,
    frame_offset_b: usize,
    num_frames: usize,
    dot_product: &mut [f32],
) {
    debug_assert_eq!(a.channels(), b.channels());
    debug_assert!(frame_offset_a.saturating_add(num_frames) <= a.frames() as usize);
    debug_assert!(frame_offset_b.saturating_add(num_frames) <= b.frames() as usize);
    assert_eq!(dot_product.len(), a.channels() as usize);

    let how = selected_accumulation();
    for (ch, out) in dot_product.iter_mut().enumerate() {
        let ch = ch as i32;
        let a_src = &a.channel(ch)[frame_offset_a..][..num_frames];
        let b_src = &b.channel(ch)[frame_offset_b..][..num_frames];
        *out = channel_dot_product(a_src, b_src, how);
    }
}

/// `MultiChannelMovingBlockEnergies`: the energy of each sliding window of
/// `frames_per_block` frames, for every channel. The energies are interleaved:
/// window `n` of channel `k` is at `energy[k + n * channels]`.
///
/// # Panics
///
/// Panics when `frames_per_block` is 0 or larger than the bus (`CheckSub`), or
/// when `energy` does not have `windows * channels` elements (`CHECK_EQ`).
pub fn multi_channel_moving_block_energies(
    input: &AudioBus<'_>,
    frames_per_block: usize,
    energy: &mut [f32],
) {
    // `frames_per_block - 1` wraps for 0, and the subtraction then fails below,
    // as in the C++.
    let frames = input.frames() as usize;
    let num_blocks = frames
        .checked_sub(frames_per_block.wrapping_sub(1))
        .expect("MultiChannelMovingBlockEnergies: window longer than the bus");
    let channels = input.channels() as usize;
    assert_eq!(energy.len(), num_blocks * channels);

    for k in 0..channels {
        let input_channel = input.channel(k as i32);

        let first_block = &input_channel[..frames_per_block];
        energy[k] = first_block.iter().fold(0.0f32, |s, x| s + x * x);

        // The window slides by one frame: `slide_out` leaves at `n - 1` and
        // `slide_in` enters at `frames_per_block + n - 1`.
        for n in 1..num_blocks {
            let out = input_channel[n - 1];
            let inn = input_channel[frames_per_block + n - 1];
            energy[k + n * channels] = energy[k + (n - 1) * channels] - out * out + inn * inn;
        }
    }
}

/// `QuadraticInterpolation`: fits `f(x) = a x^2 + b x + c` through
/// `f(-1) = y[0]`, `f(0) = y[1]` and `f(1) = y[2]`, and returns the extremum
/// `(extremum, extremum_value)`.
pub fn quadratic_interpolation(y_values: [f32; 3]) -> (f32, f32) {
    let a = 0.5 * (y_values[2] + y_values[0]) - y_values[1];
    let b = 0.5 * (y_values[2] - y_values[0]);
    let c = y_values[1];

    if a == 0.0 {
        // The coordinates are colinear (within floating-point error).
        (0.0, y_values[1])
    } else {
        let ext = -b / (2.0 * a);
        (ext, a * ext * ext + b * ext + c)
    }
}

/// `DecimatedSearch`: searches every `decimation` frames of `search_segment` for
/// the block most similar to `target_block`, and refines a local maximum with a
/// quadratic interpolation. Returns the index of the best block.
///
/// # Panics
///
/// Panics when the target is longer than the search segment, when the channel
/// count is above `MAX_CHANNELS`, or when an energy slice is too short.
pub fn decimated_search(
    decimation: usize,
    exclude_interval: Interval,
    target_block: &AudioBus<'_>,
    search_segment: &AudioBus<'_>,
    energy_target_block: &[f32],
    energy_candidate_blocks: &[f32],
) -> usize {
    let channels = search_segment.channels() as usize;
    let block_size = target_block.frames() as usize;
    let num_candidate_blocks = (search_segment.frames() as usize)
        .checked_sub(block_size - 1)
        .expect("DecimatedSearch: target longer than the search segment");
    assert!(channels <= MAX_CHANNELS as usize);
    let mut dot_prod_storage = [0.0f32; MAX_CHANNELS as usize];
    let dot_prod = &mut dot_prod_storage[..channels];
    let mut similarity = [0.0f32; 3]; // Three elements for cubic interpolation.

    let candidate = |n: usize| -> &[f32] { &energy_candidate_blocks[n * channels..][..channels] };

    let mut n = 0usize;
    multi_channel_dot_product(target_block, 0, search_segment, n, block_size, dot_prod);
    similarity[0] = multi_channel_similarity_measure(dot_prod, energy_target_block, candidate(n));

    // Set the starting point as optimal point.
    let mut best_similarity = similarity[0];
    let mut optimal_index = 0usize;

    n += decimation;
    if n >= num_candidate_blocks {
        return 0;
    }

    multi_channel_dot_product(target_block, 0, search_segment, n, block_size, dot_prod);
    similarity[1] = multi_channel_similarity_measure(dot_prod, energy_target_block, candidate(n));

    n += decimation;
    if n >= num_candidate_blocks {
        // We cannot do any more sampling. Compare these two values and return the
        // optimal index.
        return if similarity[1] > similarity[0] {
            decimation
        } else {
            0
        };
    }

    while n < num_candidate_blocks {
        multi_channel_dot_product(target_block, 0, search_segment, n, block_size, dot_prod);
        similarity[2] =
            multi_channel_similarity_measure(dot_prod, energy_target_block, candidate(n));

        if (similarity[1] > similarity[0] && similarity[1] >= similarity[2])
            || (similarity[1] >= similarity[0] && similarity[1] > similarity[2])
        {
            // A local maximum is found. Do a quadratic interpolation for a better
            // estimate of candidate maximum.
            let (normalized_candidate_index, candidate_similarity) =
                quadratic_interpolation(similarity);

            // The C++ computes this in `int`, which may be negative. The sum is
            // taken in signed arithmetic and converted like the C++ conversion.
            let offset = (normalized_candidate_index * decimation as f32 + 0.5f32) as i64;
            let candidate_index = (n as i64) - (decimation as i64) + offset;
            let candidate_index = candidate_index as usize;
            if candidate_similarity > best_similarity
                && !in_interval(candidate_index, exclude_interval)
            {
                optimal_index = candidate_index;
                best_similarity = candidate_similarity;
            }
        } else if n + decimation >= num_candidate_blocks
            && similarity[2] > best_similarity
            && !in_interval(n, exclude_interval)
        {
            // If this is the end-point and has a better similarity-measure than
            // optimal, then we accept it as optimal point.
            optimal_index = n;
            best_similarity = similarity[2];
        }

        similarity[0] = similarity[1];
        similarity[1] = similarity[2];
        n += decimation;
    }
    optimal_index
}

/// `FullSearch`: compares every block index in `[low_limit, high_limit]` that is
/// not in `exclude_interval`, and returns the most similar one. Returns 0 when no
/// block has a similarity above the smallest positive normal float.
///
/// # Panics
///
/// Panics when the channel count is above `MAX_CHANNELS`, or when a block runs
/// past the end of `search_block`.
pub fn full_search(
    low_limit: usize,
    high_limit: usize,
    exclude_interval: Interval,
    target_block: &AudioBus<'_>,
    search_block: &AudioBus<'_>,
    energy_target_block: &[f32],
    energy_candidate_blocks: &[f32],
) -> usize {
    let channels = search_block.channels() as usize;
    let block_size = target_block.frames() as usize;
    assert!(channels <= MAX_CHANNELS as usize);
    let mut dot_prod_storage = [0.0f32; MAX_CHANNELS as usize];
    let dot_prod = &mut dot_prod_storage[..channels];

    let mut best_similarity = f32::MIN_POSITIVE;
    let mut optimal_index = 0usize;

    for n in low_limit..=high_limit {
        if in_interval(n, exclude_interval) {
            continue;
        }
        multi_channel_dot_product(target_block, 0, search_block, n, block_size, dot_prod);

        let similarity = multi_channel_similarity_measure(
            dot_prod,
            energy_target_block,
            &energy_candidate_blocks[n * channels..][..channels],
        );

        if similarity > best_similarity {
            best_similarity = similarity;
            optimal_index = n;
        }
    }

    optimal_index
}

/// `OptimalIndex`: the index, within `search_block`, of the block most similar to
/// `target_block`, skipping `exclude_interval`. `energy_scratch` holds the window
/// energies, and must have at least `channels * (frames - target frames + 1)`
/// elements, so that repeated calls do not allocate.
///
/// # Panics
///
/// Panics when the target is longer than the search block, when `energy_scratch`
/// is too short (`CHECK_GE`), or when the channel count is above `MAX_CHANNELS`.
pub fn optimal_index(
    search_block: &AudioBus<'_>,
    target_block: &AudioBus<'_>,
    exclude_interval: Interval,
    energy_scratch: &mut [f32],
) -> usize {
    debug_assert_eq!(search_block.channels(), target_block.channels());
    let channels = search_block.channels() as usize;
    let target_size = target_block.frames() as usize;
    let num_candidate_blocks = (search_block.frames() as usize)
        .checked_sub(target_size - 1)
        .expect("OptimalIndex: target longer than the search block");
    let required_energy_size = channels
        .checked_mul(num_candidate_blocks)
        .expect("OptimalIndex: energy size overflows");
    assert!(energy_scratch.len() >= required_energy_size);

    // This is a compromise between complexity reduction and search accuracy. I
    // don't have a proof that down sample of order 5 is optimal. One can compute
    // a decimation factor that minimizes complexity given the size of
    // |search_block| and |target_block|. However, my experiments show the rate of
    // missing the optimal index is significant. This value is chosen
    // heuristically based on experiments.
    const SEARCH_DECIMATION: usize = 5;

    assert!(channels <= MAX_CHANNELS as usize);
    let mut energy_target_storage = [0.0f32; MAX_CHANNELS as usize];
    let energy_target_block = &mut energy_target_storage[..channels];
    let energy_candidate_blocks = &mut energy_scratch[..required_energy_size];

    // Energy of all candid frames.
    multi_channel_moving_block_energies(search_block, target_size, energy_candidate_blocks);

    // Energy of target frame.
    multi_channel_dot_product(
        target_block,
        0,
        target_block,
        0,
        target_size,
        energy_target_block,
    );

    let best = decimated_search(
        SEARCH_DECIMATION,
        exclude_interval,
        target_block,
        search_block,
        energy_target_block,
        energy_candidate_blocks,
    );

    let lim_low = best.saturating_sub(SEARCH_DECIMATION);
    // `num_candidate_blocks - 1` wraps when there are no candidates, as in the
    // C++; the search below then fails on the bus length.
    let lim_high = num_candidate_blocks
        .wrapping_sub(1)
        .min(best + SEARCH_DECIMATION);
    full_search(
        lim_low,
        lim_high,
        exclude_interval,
        target_block,
        search_block,
        energy_target_block,
        energy_candidate_blocks,
    )
}

/// `GetPeriodicHanningWindow`: fills `window` with the first `L` samples of an
/// `L + 1` point Hann window. It gives perfect reconstruction for
/// overlap-and-add.
pub fn get_periodic_hanning_window(window: &mut [f32]) {
    let scale = 2.0f32 * std::f32::consts::PI / (window.len() as f32);
    for (n, w) in window.iter_mut().enumerate() {
        *w = 0.5f32 * (1.0f32 - ((n as f32) * scale).cos());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono_bus(samples: &[f32]) -> AudioBus<'static> {
        let mut bus = AudioBus::create(1, samples.len() as i32);
        bus.channel_mut(0).copy_from_slice(samples);
        bus
    }

    #[test]
    fn periodic_hanning_window_of_four_points() {
        let mut window = [0.0f32; 4];
        get_periodic_hanning_window(&mut window);
        // scale = pi / 2: 0.5 * (1 - cos(n * pi / 2)).
        assert_eq!(window[0], 0.0);
        assert!((window[1] - 0.5).abs() < 1e-6);
        assert!((window[2] - 1.0).abs() < 1e-6);
        assert!((window[3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn quadratic_interpolation_finds_the_peak() {
        // f(x) = -x^2 + 1 has its maximum at 0 with value 1.
        assert_eq!(quadratic_interpolation([0.0, 1.0, 0.0]), (0.0, 1.0));
        // Colinear points: the middle value is returned.
        assert_eq!(quadratic_interpolation([1.0, 1.0, 1.0]), (0.0, 1.0));
        // f(x) = -0.25 x^2 + 0.25 x + 1 peaks at 0.5 with value 1.0625.
        let (ext, value) = quadratic_interpolation([0.5, 1.0, 1.0]);
        assert!((ext - 0.5).abs() < 1e-6);
        assert!((value - 1.0625).abs() < 1e-6);
    }

    #[test]
    fn dot_product_of_integers_is_exact() {
        let a = mono_bus(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let b = mono_bus(&[1.0, 1.0, 1.0, 1.0, 1.0]);
        let mut dot = [0.0f32; 1];
        multi_channel_dot_product(&a, 0, &b, 0, 5, &mut dot);
        assert_eq!(dot[0], 15.0);
        // With an offset: frames 2..5 of `a` against frames 0..3 of `b`.
        multi_channel_dot_product(&a, 2, &b, 0, 3, &mut dot);
        assert_eq!(dot[0], 12.0);
    }

    #[test]
    fn moving_block_energies_slide_one_frame() {
        let input = mono_bus(&[1.0, 2.0, 3.0, 4.0]);
        let mut energy = [0.0f32; 3];
        multi_channel_moving_block_energies(&input, 2, &mut energy);
        assert_eq!(energy, [5.0, 13.0, 25.0]);
    }

    #[test]
    fn optimal_index_finds_the_matching_block() {
        let search = mono_bus(&[0.0, 0.0, 1.0, 2.0, 0.0, 0.0]);
        let target = mono_bus(&[1.0, 2.0]);
        let mut scratch = [0.0f32; 5];
        // No block is excluded.
        assert_eq!(optimal_index(&search, &target, (100, 200), &mut scratch), 2);
        // Excluding the best block leaves index 1, [0, 1], with similarity
        // 2 / sqrt(5), which beats index 3 with 2 / sqrt(20).
        assert_eq!(optimal_index(&search, &target, (2, 2), &mut scratch), 1);
    }
}

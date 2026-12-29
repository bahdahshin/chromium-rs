// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/noisy_metrics_recorder.{h,cc}`.
//!
//! The C++ class has two protected virtual methods that tests override. They
//! are the provided methods of [`NoisyMetricsRecorder`], and a type overrides
//! them by implementing the trait. [`DefaultNoisyMetricsRecorder`] is the
//! C++ `NoisyMetricsRecorder` itself.

use chromium_base::token::{Random, SystemRandom};

/// `NoisyMetricsRecorder`: adds noise to metrics before they are recorded.
pub trait NoisyMetricsRecorder {
    /// Returns a random float between 0 and 1 (both inclusive).
    fn get_rand_between_0_and_1(&self) -> f32 {
        SystemRandom.double() as f32
    }

    /// Returns a random number that is either 0 or 1.
    fn get_rand_either_0_or_1(&self) -> i32 {
        SystemRandom.int_in(0, 1)
    }

    /// `GetNoisyMetric`.
    ///
    /// `flip_probability` is the probability that an individual bit is
    /// flipped. `original_metric` must fit in the least significant
    /// `count_bits` bits; the C++ DCHECKs this, and the Rust port does too.
    /// The result is the flipped value.
    fn get_noisy_metric(&self, flip_probability: f32, original_metric: u32, count_bits: u8) -> u32 {
        debug_assert!(flip_probability <= 1.0);
        debug_assert!(flip_probability >= 0.0);
        debug_assert!(u64::from(original_metric) <= max_for_bits(count_bits));

        let mut original = original_metric;
        let mut flipped_value: u32 = 0;
        for idx in 0..u32::from(count_bits) {
            let bit = original & 0x1;
            original >>= 1;
            let first_coin_flip = self.get_rand_between_0_and_1();
            let flipped_bit: u32 = if first_coin_flip < flip_probability {
                self.get_rand_either_0_or_1() as u32
            } else {
                bit
            };
            // A shift past the width of `u32` drops the bit.
            flipped_value |= flipped_bit.checked_shl(idx).unwrap_or(0);
        }

        // The loop has shifted out the least significant `count_bits` bits, so
        // the rest of `original` is 0.
        debug_assert_eq!(original, 0);
        debug_assert!(u64::from(flipped_value) <= max_for_bits(count_bits));
        flipped_value
    }
}

/// `(1 << count_bits) - 1`, as the C++ DCHECK computes it in double precision.
/// Widths past 63 bits give `u64::MAX`.
fn max_for_bits(count_bits: u8) -> u64 {
    1u64.checked_shl(u32::from(count_bits))
        .map_or(u64::MAX, |v| v - 1)
}

/// The C++ `NoisyMetricsRecorder`, with the random sources of the default
/// methods.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultNoisyMetricsRecorder;

impl NoisyMetricsRecorder for DefaultNoisyMetricsRecorder {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const TEST_CASES: [(u32, u8); 6] = [(0, 1), (1, 1), (10, 4), (10, 31), (100, 7), (4242, 31)];

    #[test]
    fn basics_no_noise() {
        for (original, bits) in TEST_CASES {
            let recorder = DefaultNoisyMetricsRecorder;
            let flipped = recorder.get_noisy_metric(0.0, original, bits);
            assert_eq!(flipped, original);
        }
    }

    #[test]
    fn random_noise() {
        for (original, bits) in TEST_CASES {
            let recorder = DefaultNoisyMetricsRecorder;
            let flipped = recorder.get_noisy_metric(0.5, original, bits);
            assert!(u64::from(flipped) <= max_for_bits(bits));
        }
    }

    /// Returns deterministic random numbers based on its mode.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        Alternate0And1,
        All0,
        All1,
    }

    struct TestNoisyMetricsRecorder {
        mode: Mode,
        last_bit_returned: Cell<i32>,
    }

    impl TestNoisyMetricsRecorder {
        fn new(mode: Mode) -> Self {
            Self {
                mode,
                last_bit_returned: Cell::new(0),
            }
        }

        fn generate_number_with_alternate_0_and_1_bits(&self, count_bits: u8) -> u32 {
            let mut flipped_value: u32 = 0;
            let mut next_bit: u32 = 1;
            for i in 0..u32::from(count_bits) {
                flipped_value |= next_bit.wrapping_shl(i);
                next_bit = if next_bit == 0 { 1 } else { 0 };
            }
            flipped_value
        }
    }

    impl NoisyMetricsRecorder for TestNoisyMetricsRecorder {
        fn get_rand_either_0_or_1(&self) -> i32 {
            if self.mode == Mode::All0 {
                return 0;
            }
            if self.mode == Mode::All1 {
                return 1;
            }
            let next = if self.last_bit_returned.get() == 0 {
                1
            } else {
                0
            };
            self.last_bit_returned.set(next);
            next
        }
    }

    #[test]
    fn all_0s() {
        for (original, bits) in TEST_CASES {
            let recorder = TestNoisyMetricsRecorder::new(Mode::All0);
            assert_eq!(recorder.get_noisy_metric(1.0, original, bits), 0);
        }
    }

    #[test]
    fn all_1s() {
        for (original, bits) in TEST_CASES {
            let recorder = TestNoisyMetricsRecorder::new(Mode::All1);
            let expected = max_for_bits(bits) as u32;
            assert_eq!(recorder.get_noisy_metric(1.0, original, bits), expected);
        }
    }

    #[test]
    fn alternate_bits() {
        for (original, bits) in TEST_CASES {
            let recorder = TestNoisyMetricsRecorder::new(Mode::Alternate0And1);
            assert_eq!(
                recorder.get_noisy_metric(1.0, original, bits),
                recorder.generate_number_with_alternate_0_and_1_bits(bits)
            );
        }
    }
}

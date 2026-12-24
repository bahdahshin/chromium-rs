// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Unrolling of 33-bit MPEG-2 TS timestamps.
//!
//! Ported from `media/formats/mp2t/timestamp_unroller.{h,cc}`.

/// Number of bits in an MPEG-2 TS timestamp.
const NBITS: u32 = 33;
/// 2^33, the period of a 33-bit timestamp.
const PERIOD: i64 = 1 << NBITS;
/// Mask for the bits above the 33 timestamp bits.
const HIGH_MASK: i64 = !(PERIOD - 1);

/// Turns 33-bit timestamps into continuous 64-bit timestamps.
#[derive(Debug, Clone, Default)]
pub struct TimestampUnroller {
    /// The last value returned, or `None` before the first call and after
    /// `reset`.
    previous_unrolled_timestamp: Option<i64>,
}

impl TimestampUnroller {
    /// Creates an unroller with no history.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the unrolled form of `timestamp`, a 33-bit value.
    ///
    /// The result is `timestamp + k * 2^33` for the k that puts it closest to
    /// the previous result. The first call returns `timestamp` unchanged.
    ///
    /// The C++ only DCHECKs that `timestamp` fits in 33 bits. This port does
    /// not check it. Higher bits are carried through, and all arithmetic wraps,
    /// so no input can cause a panic.
    pub fn get_unrolled_timestamp(&mut self, timestamp: i64) -> i64 {
        let Some(previous) = self.previous_unrolled_timestamp else {
            self.previous_unrolled_timestamp = Some(timestamp);
            return timestamp;
        };

        // Keep the high bits of the previous result and take the 33 low bits
        // from `timestamp`. The three candidates are that value and the values
        // one period below and above it. Pick the one closest to `previous`.
        let time1 = (previous & HIGH_MASK) | timestamp;
        let time0 = time1.wrapping_sub(PERIOD);
        let time2 = time1.wrapping_add(PERIOD);

        let distance = |candidate: i64| candidate.wrapping_sub(previous).unsigned_abs();
        let diff0 = distance(time0);
        let diff1 = distance(time1);
        let diff2 = distance(time2);

        // Ties keep the earlier candidate, as in the C++: time1 is chosen
        // only if strictly closer than time0, and time2 only if strictly
        // closer than the best so far.
        let (mut unrolled_time, min_diff) = if diff1 < diff0 {
            (time1, diff1)
        } else {
            (time0, diff0)
        };
        if diff2 < min_diff {
            unrolled_time = time2;
        }

        self.previous_unrolled_timestamp = Some(unrolled_time);
        unrolled_time
    }

    /// Returns the unroller to its initial state.
    pub fn reset(&mut self) {
        self.previous_unrolled_timestamp = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn truncate_timestamps(timestamps: &[i64]) -> Vec<i64> {
        let truncate_mask = (1i64 << NBITS) - 1;
        timestamps.iter().map(|t| t & truncate_mask).collect()
    }

    fn run_unroll_test(timestamps: &[i64]) {
        let truncated = truncate_timestamps(timestamps);
        let mut unroller = TimestampUnroller::new();
        for (expected, input) in timestamps.iter().zip(truncated) {
            assert_eq!(unroller.get_unrolled_timestamp(input), *expected);
        }
    }

    #[test]
    fn single_stream() {
        // Expected unrolled values. Each is fed in truncated to 33 bits.
        let timestamps: [i64; 8] = [
            0x0000_0000_0000_0000,
            -190, // - 190
            0x0000_0000_aaaa_a9ed,
            0x0000_0001_5555_5498, // + 0xaaaaaaab
            0x0000_0001_ffff_ff43, // + 0xaaaaaaab
            0x0000_0002_aaaa_a9ee, // + 0xaaaaaaab
            0x0000_0003_5555_5499, // + 0xaaaaaaab
            0x0000_0003_ffff_ff44, // + 0xaaaaaaab
        ];
        run_unroll_test(&timestamps);
    }

    #[test]
    fn first_value_is_returned_unchanged_and_reset_restarts() {
        let mut unroller = TimestampUnroller::new();
        let big = (1i64 << 33) - 1;
        assert_eq!(unroller.get_unrolled_timestamp(big), big);
        unroller.reset();
        assert_eq!(unroller.get_unrolled_timestamp(5), 5);
    }

    #[test]
    fn wrap_forward_and_back() {
        let mut unroller = TimestampUnroller::new();
        let near_end = (1i64 << 33) - 10;
        assert_eq!(unroller.get_unrolled_timestamp(near_end), near_end);
        // Wrapping past 2^33 moves forward by one period.
        assert_eq!(unroller.get_unrolled_timestamp(5), (1i64 << 33) + 5);
        // Going back to just below the wrap point moves back by one period.
        assert_eq!(unroller.get_unrolled_timestamp(near_end), near_end);
    }

    #[test]
    fn extreme_inputs_do_not_panic() {
        let mut unroller = TimestampUnroller::new();
        for input in [i64::MIN, i64::MAX, -1, 0, i64::MIN, i64::MAX] {
            let _ = unroller.get_unrolled_timestamp(input);
        }
    }
}

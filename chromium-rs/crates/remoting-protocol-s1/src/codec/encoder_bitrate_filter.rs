// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/codec/encoder_bitrate_filter.{h,cc}`.

use gpu_command_buffer_s6::weighted_samples::WeightedSamples;

const ENCODER_BITRATE_CHANGE_PERCENTAGE: i64 = 33;
const BANDWIDTH_WEIGHT_FACTOR: f64 = 0.95;

/// Chooses the target bitrate of the encoder from the bandwidth estimates and
/// the frame size.
#[derive(Debug)]
pub struct EncoderBitrateFilter {
    minimum_bitrate_kbps_per_megapixel: i32,
    /// The minimum number to avoid returning unreasonable values from
    /// [`Self::target_bitrate_kbps`].
    minimum_bitrate_kbps: i32,
    bandwidth_kbps: WeightedSamples,
    bitrate_kbps: i32,
}

impl EncoderBitrateFilter {
    /// The default minimum bitrate. It roughly equals to the minimum bitrate of a
    /// 780 x 512 screen for VP8, or a 1024 x 558 screen for H264.
    pub const DEFAULT_MINIMUM_BITRATE_KBPS: i32 = 1000;
    /// Minimum target bitrate per megapixel. Chosen experimentally such that when
    /// the screen is not changing the codec converges to the target quantizer in
    /// less than 10 frames.
    pub const DEFAULT_MINIMUM_BITRATE_KBPS_PER_MEGAPIXEL: i32 = 2500;

    /// Creates a filter with the minimum bitrate per megapixel.
    pub fn new(minimum_bitrate_kbps_per_megapixel: i32) -> Self {
        Self {
            minimum_bitrate_kbps_per_megapixel,
            minimum_bitrate_kbps: Self::DEFAULT_MINIMUM_BITRATE_KBPS,
            bandwidth_kbps: WeightedSamples::new(BANDWIDTH_WEIGHT_FACTOR),
            bitrate_kbps: Self::DEFAULT_MINIMUM_BITRATE_KBPS,
        }
    }

    /// Records a bandwidth estimate. The target bitrate changes only when the
    /// weighted average moves by more than a third of the current bitrate.
    pub fn set_bandwidth_estimate_kbps(&mut self, bandwidth_kbps: i32) {
        self.bandwidth_kbps
            .record(f64::from(self.minimum_bitrate_kbps.max(bandwidth_kbps)));
        // The C++ casts the average to int, which truncates toward zero.
        let average = self.bandwidth_kbps.weighted_average() as i64;
        let current_kbps = i64::from(self.minimum_bitrate_kbps).max(average);
        let bitrate = i64::from(self.bitrate_kbps);
        if (current_kbps - bitrate).abs() > bitrate * ENCODER_BITRATE_CHANGE_PERCENTAGE / 100 {
            self.bitrate_kbps = current_kbps as i32;
        }
    }

    /// Sets the frame size, in pixels, and the minimum bitrate for it.
    pub fn set_frame_size(&mut self, width: i32, height: i32) {
        // The product is computed in 64 bits. The C++ stores the result in an int,
        // which truncates it, and this port does the same.
        let megapixel_minimum = i64::from(self.minimum_bitrate_kbps_per_megapixel)
            .wrapping_mul(i64::from(width))
            .wrapping_mul(i64::from(height))
            / 1_000_000;
        let minimum = megapixel_minimum.max(i64::from(Self::DEFAULT_MINIMUM_BITRATE_KBPS));
        self.minimum_bitrate_kbps = minimum as i32;
        self.bitrate_kbps = self.bitrate_kbps.max(self.minimum_bitrate_kbps);
    }

    /// The target bitrate, in kilobits per second.
    pub fn target_bitrate_kbps(&self) -> i32 {
        self.bitrate_kbps
    }
}

#[cfg(test)]
mod tests {
    use super::EncoderBitrateFilter;

    const BANDWIDTH_KBPS: i32 = 1_000_000;

    #[test]
    fn target_bitrate_same_values() {
        let mut filter = EncoderBitrateFilter::new(1000);
        for _ in 0..1000 {
            filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS);
            assert_eq!(BANDWIDTH_KBPS, filter.target_bitrate_kbps());
        }
    }

    #[test]
    fn wont_change_bitrate_for_a_sharp_increment() {
        let mut filter = EncoderBitrateFilter::new(1000);
        for i in 0..1000 {
            if i == 500 {
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS * 5);
            } else {
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS);
            }
            assert_eq!(BANDWIDTH_KBPS, filter.target_bitrate_kbps());
        }
    }

    #[test]
    fn wont_change_bitrate_for_a_sharp_decrement() {
        let mut filter = EncoderBitrateFilter::new(1000);
        for i in 0..1000 {
            if i == 500 {
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS / 5);
            } else {
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS);
            }
            assert_eq!(BANDWIDTH_KBPS, filter.target_bitrate_kbps());
        }
    }

    #[test]
    fn wont_change_bitrate_if_bandwidth_change_is_below_threshold() {
        let mut filter = EncoderBitrateFilter::new(1000);
        for i in 0..1000 {
            if i < 500 {
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS);
            } else {
                // kBandwidthKbps * 1.2, computed exactly.
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS * 6 / 5);
            }
            assert_eq!(BANDWIDTH_KBPS, filter.target_bitrate_kbps());
        }
    }

    #[test]
    fn change_bitrate_if_bandwidth_change_is_met() {
        let mut filter = EncoderBitrateFilter::new(1000);
        for i in 0..1000 {
            if i < 500 {
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS);
                assert_eq!(BANDWIDTH_KBPS, filter.target_bitrate_kbps());
            } else {
                filter.set_bandwidth_estimate_kbps(BANDWIDTH_KBPS * 2);
                // If the bandwidth is doubled, the filter should be able to take
                // effect within 30 frames (1 second).
                if i > 530 {
                    assert!(filter.target_bitrate_kbps() > BANDWIDTH_KBPS);
                }
            }
        }
        // After 500 frames (~16 seconds), the weight of old bandwidth estimates
        // should be small enough to have very little impact to the result.
        assert!(f64::from(filter.target_bitrate_kbps()) > f64::from(BANDWIDTH_KBPS) * 1.7);
    }

    #[test]
    fn initial_bitrate_is_greater_than_zero() {
        let filter = EncoderBitrateFilter::new(1000);
        assert!(filter.target_bitrate_kbps() > 0);
    }

    #[test]
    fn enforces_minimum_bitrate_for_frame_size() {
        // 2500 kbps per megapixel at 1280x720 (0.9216 MP) = 2304 kbps minimum.
        let mut filter = EncoderBitrateFilter::new(2500);
        filter.set_frame_size(1280, 720);
        assert_eq!(2304, filter.target_bitrate_kbps());
        for _ in 0..100 {
            filter.set_bandwidth_estimate_kbps(500);
            assert_eq!(2304, filter.target_bitrate_kbps());
        }
        // Increasing the frame size to 1920x1080 (2.0736 MP) raises the minimum
        // bitrate floor to 5184 kbps.
        filter.set_frame_size(1920, 1080);
        assert_eq!(5184, filter.target_bitrate_kbps());
        for _ in 0..100 {
            filter.set_bandwidth_estimate_kbps(500);
            assert_eq!(5184, filter.target_bitrate_kbps());
        }
        // Shrinking the frame size back to 1280x720 lowers the minimum floor to
        // 2304 kbps. The target then steps down, but never below that floor.
        filter.set_frame_size(1280, 720);
        for _ in 0..100 {
            filter.set_bandwidth_estimate_kbps(500);
        }
        assert!(filter.target_bitrate_kbps() < 5184);
        assert!(filter.target_bitrate_kbps() >= 2304);
    }
}

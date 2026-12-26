// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/frame_size_estimator.h`: estimates the encoded size of a frame
//! from the sizes of the frames before it.

use chromium_base::time::TimeDelta;

use crate::cpp::max_cpp;
use crate::exponential_moving_average::ExponentialMovingAverage;
use crate::h264_rate_control_util::q_step_size2_qp;
use crate::h264_rate_control_util::qp2_q_step_size;

/// The Q step size of `qp` and `qp_prev`, and the factor between the two.
fn calculate_q_steps(qp: u32, qp_prev: u32) -> (f32, f32, f32) {
    let q_step = qp2_q_step_size(qp);
    let q_step_prev = qp2_q_step_size(qp_prev);
    let delta_q_step_factor = q_step_prev / q_step;
    (q_step, q_step_prev, delta_q_step_factor)
}

/// `FrameSizeEstimator`.
#[derive(Clone, Debug)]
pub struct FrameSizeEstimator {
    qp_size_stats: ExponentialMovingAverage,
    size_correction_stats: ExponentialMovingAverage,
}

impl FrameSizeEstimator {
    pub fn new(
        max_window_size: TimeDelta,
        initial_qp_size: f32,
        initial_size_correction: f32,
    ) -> Self {
        let mut qp_size_stats = ExponentialMovingAverage::new(max_window_size);
        let mut size_correction_stats = ExponentialMovingAverage::new(max_window_size);
        // The elapsed time is initially 1 ms, to match the minimum window size.
        qp_size_stats.add_value(initial_qp_size, TimeDelta::from_millis(1));
        size_correction_stats.add_value(initial_size_correction, TimeDelta::from_millis(1));
        Self {
            qp_size_stats,
            size_correction_stats,
        }
    }

    pub fn qp_size_mean(&self) -> f32 {
        self.qp_size_stats.mean()
    }

    pub fn size_correction_mean(&self) -> f32 {
        self.size_correction_stats.mean()
    }

    /// Estimates the encoded frame size for `qp` and `qp_prev`, from the
    /// statistics of the previous frames. The current QP is usually unknown at
    /// this point, so an estimate of it is passed.
    pub fn estimate(&self, qp: u32, qp_prev: u32) -> usize {
        let (q_step, _q_step_prev, delta_q_step_factor) = calculate_q_steps(qp, qp_prev);
        let pred_frame_byte = self.qp_size_stats.mean() * delta_q_step_factor / q_step
            + self.size_correction_stats.mean();
        max_cpp(pred_frame_byte, 0.0) as usize
    }

    /// The inverse of [`FrameSizeEstimator::estimate`]: the QP that gives
    /// `target_frame_bytes`.
    pub fn inverse_estimate(&self, target_frame_bytes: usize, qp_prev: u32) -> u32 {
        // The minimum target frame size is 20% of the target frame size.
        const K_MIN_TARGET_BYTES_MULTIPLIER: f32 = 0.2;
        let mut frame_bytes = target_frame_bytes as f32;
        frame_bytes -= self.size_correction_stats.mean();
        frame_bytes = max_cpp(
            frame_bytes,
            target_frame_bytes as f32 * K_MIN_TARGET_BYTES_MULTIPLIER,
        );
        let qp_size = self.qp_size_stats.mean();
        let q_step_prev = qp2_q_step_size(qp_prev);
        let q_step_base_square = q_step_prev * qp_size / frame_bytes;
        q_step_size2_qp(q_step_base_square.sqrt())
    }

    /// Updates the state with the real encoded size and the parameters used
    /// to encode the frame.
    pub fn update(&mut self, frame_bytes: usize, qp: u32, qp_prev: u32, elapsed_time: TimeDelta) {
        let (q_step, _q_step_prev, delta_q_step_factor) = calculate_q_steps(qp, qp_prev);
        let qp_size = q_step * frame_bytes as f32 / delta_q_step_factor;
        self.qp_size_stats.add_value(qp_size, elapsed_time);
        let corr = frame_bytes as f32 - self.qp_size_stats.mean() * delta_q_step_factor / q_step;
        self.size_correction_stats.add_value(corr, elapsed_time);
    }

    pub fn update_max_window_size(&mut self, max_window_size: TimeDelta) {
        self.qp_size_stats.update_max_window_size(max_window_size);
        self.size_correction_stats
            .update_max_window_size(max_window_size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::h264_rate_control_util::qp2_q_step_size;

    const K_COMMON_FPS: u32 = 30;
    const K_COMMON_AVG_BITRATE: u32 = 1000000; // bits per second

    fn make_estimator() -> FrameSizeEstimator {
        let bytes_per_frame_avg = (K_COMMON_AVG_BITRATE / 8 / K_COMMON_FPS) as f32;
        let qp_size_init = qp2_q_step_size(24) * bytes_per_frame_avg;
        let size_correction_init = 0.3_f32 * bytes_per_frame_avg;
        let estimator = FrameSizeEstimator::new(
            TimeDelta::from_millis(300),
            qp_size_init,
            size_correction_init,
        );
        assert_eq!(41660.0_f32, estimator.qp_size_mean());
        assert_eq!(1249.8_f32, estimator.size_correction_mean());
        estimator
    }

    /// The encoded size of a frame at `qp`, for the common bitrate.
    fn encoded_size(qp: u32) -> usize {
        let common_frame_size = (K_COMMON_AVG_BITRATE / 8 / K_COMMON_FPS) as usize;
        (0.625 * 16.0 * common_frame_size as f64 / f64::from(qp2_q_step_size(qp))) as usize
    }

    /// Runs a loop of P frames. QP is taken circularly from the set
    /// { 22, 24, 26, 28, 26, 24 }. Returns the index of the last frame.
    fn run_test_sequence(
        estimator: &mut FrameSizeEstimator,
        avg_bitrate: u32,
        fps: u32,
        frame_count: u32,
        start_frame_index: u32,
    ) -> u32 {
        const QP_VALUES: [u32; 6] = [22, 24, 26, 28, 26, 24];
        let common_frame_size = (avg_bitrate / 8 / fps) as f64;
        let mut timestamp =
            TimeDelta::from_micros(i64::from(start_frame_index) * 1_000_000 / i64::from(fps));
        for i in 0..frame_count {
            let qp = QP_VALUES[((i + 1) % 6) as usize];
            let qp_prev = QP_VALUES[(i % 6) as usize];
            let size = (0.625 * 16.0 * common_frame_size / f64::from(qp2_q_step_size(qp))) as usize;
            estimator.update(size, qp, qp_prev, timestamp);
            timestamp += TimeDelta::from_micros(1_000_000 / i64::from(fps));
        }
        start_frame_index + frame_count
    }

    #[test]
    fn run_basic_frame_size_estimator_test() {
        let mut estimator = make_estimator();
        let last_frame_index =
            run_test_sequence(&mut estimator, K_COMMON_AVG_BITRATE, K_COMMON_FPS, 30, 0);
        assert!(33060.32 < estimator.qp_size_mean());
        assert!(33060.34 > estimator.qp_size_mean());
        assert!(-0.01 < estimator.size_correction_mean());
        assert!(0.01 > estimator.size_correction_mean());

        estimator.update_max_window_size(TimeDelta::from_millis(3000));
        run_test_sequence(
            &mut estimator,
            K_COMMON_AVG_BITRATE,
            K_COMMON_FPS,
            50,
            last_frame_index,
        );
        assert!(52165.11 < estimator.qp_size_mean());
        assert!(52165.13 > estimator.qp_size_mean());
        assert!(38.68 < estimator.size_correction_mean());
        assert!(38.70 > estimator.size_correction_mean());
    }

    #[test]
    fn check_estimator_states() {
        const ESTIMATED_FRAME_SIZE_VALUES: [usize; 10] =
            [4556, 3874, 2663, 5259, 4916, 5540, 2352, 3095, 2655, 5250];
        const QP_VALUES: [u32; 6] = [22, 24, 26, 28, 26, 24];
        let mut estimator = make_estimator();
        let mut timestamp = TimeDelta::from_micros(0);
        for i in 0..10_usize {
            let qp = QP_VALUES[(i + 1) % 6];
            let qp_prev = QP_VALUES[i % 6];
            let size = encoded_size(qp);
            let estimated_size = estimator.estimate(qp, qp_prev);
            estimator.update(size, qp, qp_prev, timestamp);
            assert_eq!(ESTIMATED_FRAME_SIZE_VALUES[i], estimated_size);
            timestamp += TimeDelta::from_micros(1_000_000 / i64::from(K_COMMON_FPS));
        }
    }
}

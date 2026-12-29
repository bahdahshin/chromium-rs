// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/h264_rate_control_util.h`: the quantizer and timestamp helpers
//! that the H.264 rate controllers share.

use chromium_base::time::TimeDelta;

use crate::cpp::clamp_cpp;
use crate::cpp::max_cpp;
use crate::cpp::min_cpp;

/// `h264_rate_control_util::kMaxNumTemporalLayers`.
pub const K_MAX_NUM_TEMPORAL_LAYERS: usize = 3;
/// `h264_rate_control_util::kQPMax`.
pub const K_QP_MAX: u32 = 51;
/// `h264_rate_control_util::kQPMin`.
pub const K_QP_MIN: u32 = 1;

/// The Q step size for a quantizer. 0.625 is the Q step for QP 0 in H.26x.
///
/// C++ computes `std::pow(2, qp / 6.0f)` in double, multiplies by 0.625 in
/// double and returns a float, so the same is done here.
pub fn qp2_q_step_size(qp: u32) -> f32 {
    (0.625_f64 * 2.0_f64.powf(f64::from(qp as f32 / 6.0_f32))) as f32
}

/// The quantizer closest to a Q step size, with the step clamped to the valid
/// range first.
pub fn q_step_size2_qp(q_step: f32) -> u32 {
    let q_step_min = qp2_q_step_size(K_QP_MIN);
    let q_step_max = qp2_q_step_size(K_QP_MAX);
    let q_step = clamp_cpp(q_step, q_step_min, q_step_max);
    // 0.625 is the Q step for QP 0 in H.26x.
    (6.0_f32 * (q_step / 0.625_f32).log2()).round() as u32
}

/// The time between two timestamps, limited to the range [0, 5 minutes]. The
/// C++ warning for an out-of-range difference is not ported.
pub fn clamped_timestamp_diff(ts_new: TimeDelta, ts_old: TimeDelta) -> TimeDelta {
    let elapsed_time = ts_new - ts_old;
    clamp_cpp(
        elapsed_time,
        TimeDelta::from_secs(0),
        TimeDelta::from_minutes(5),
    )
}

/// `y0 + (x - x0) * (y1 - y0) / (x1 - x0)`, limited to the range between `y0`
/// and `y1`.
pub fn clamped_linear_interpolation(x: f32, x0: f32, x1: f32, y0: f32, y1: f32) -> f32 {
    clamp_cpp(
        y0 + (x - x0) * (y1 - y0) / (x1 - x0),
        min_cpp(y0, y1),
        max_cpp(y0, y1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_basic_h264_rate_controller_util_test() {
        const Q_P_VALUE: u32 = 24;
        const Q_STEP_VALUE: f32 = 0.625 * 16.0;
        assert_eq!(Q_P_VALUE, q_step_size2_qp(Q_STEP_VALUE));
        assert_eq!(Q_STEP_VALUE, qp2_q_step_size(Q_P_VALUE));
        assert_eq!(
            TimeDelta::from_secs(1),
            clamped_timestamp_diff(TimeDelta::from_secs(1), TimeDelta::from_secs(0))
        );
        assert_eq!(
            TimeDelta::from_secs(0),
            clamped_timestamp_diff(TimeDelta::from_secs(0), TimeDelta::from_secs(1))
        );
        assert_eq!(
            TimeDelta::from_minutes(5),
            clamped_timestamp_diff(TimeDelta::from_secs(400), TimeDelta::from_secs(0))
        );
    }
}

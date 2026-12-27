// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/orientation_util.{h,cc}`.

use std::f64::consts::{FRAC_PI_2, PI};

use services_on_device_model_s1::generic_sensor_consts::EPSILON;

/// `device::ComputeOrientationEulerAnglesFromRotationMatrix`: converts a 3x3
/// rotation matrix, given in row-major order, to Euler angles. Returns
/// `(alpha, beta, gamma)` in degrees.
pub fn compute_orientation_euler_angles_from_rotation_matrix(r: &[f64; 9]) -> (f64, f64, f64) {
    let (alpha, beta, gamma) = euler_angles_in_radians(r);
    (rad_to_deg(alpha), rad_to_deg(beta), rad_to_deg(gamma))
}

/// `base::RadToDeg`: `rad * (180 / pi)`.
fn rad_to_deg(rad: f64) -> f64 {
    rad * (180.0 / PI)
}

/// `ComputeOrientationEulerAnglesInRadiansFromRotationMatrix`. The branches
/// are those of the C++, in the same order.
fn euler_angles_in_radians(r: &[f64; 9]) -> (f64, f64, f64) {
    let mut alpha: f64;
    let mut beta: f64;
    let gamma: f64;
    if r[8].abs() < EPSILON {
        // r[8] == 0
        if r[6].abs() < EPSILON {
            // r[6] == 0, cos(beta) == 0
            alpha = r[3].atan2(r[0]);
            beta = if r[7] > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 }; // beta = +-pi/2
            gamma = 0.0; // gamma = 0
        } else if r[6] > 0.0 {
            // cos(gamma) == 0, cos(beta) > 0
            alpha = (-r[1]).atan2(r[4]);
            beta = r[7].asin(); // beta [-pi/2, pi/2]
            gamma = -FRAC_PI_2; // gamma = -pi/2
        } else {
            // cos(gamma) == 0, cos(beta) < 0
            alpha = r[1].atan2(-r[4]);
            beta = -r[7].asin();
            // beta [-pi,-pi/2) U (pi/2,pi)
            beta += if beta >= 0.0 { -PI } else { PI };
            gamma = -FRAC_PI_2; // gamma = -pi/2
        }
    } else if r[8] > 0.0 {
        // cos(beta) > 0
        alpha = (-r[1]).atan2(r[4]);
        beta = r[7].asin(); // beta (-pi/2, pi/2)
        gamma = (-r[6]).atan2(r[8]); // gamma (-pi/2, pi/2)
    } else {
        // cos(beta) < 0
        alpha = r[1].atan2(-r[4]);
        beta = -r[7].asin();
        // beta [-pi,-pi/2) U (pi/2,pi)
        beta += if beta >= 0.0 { -PI } else { PI };
        gamma = r[6].atan2(-r[8]); // gamma (-pi/2, pi/2)
    }
    if alpha < 0.0 {
        alpha += 2.0 * PI; // alpha [0, 2*pi)
    }
    (alpha, beta, gamma)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
    }

    #[test]
    fn identity_matrix_has_zero_angles() {
        let (alpha, beta, gamma) = compute_orientation_euler_angles_from_rotation_matrix(&[
            1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
        ]);
        close(alpha, 0.0);
        close(beta, 0.0);
        close(gamma, 0.0);
    }

    #[test]
    fn alpha_is_made_positive() {
        // alpha = atan2(-r1, r4) = atan2(-1, 0) is -pi/2, which is turned into
        // 3*pi/2.
        let (alpha, beta, gamma) = compute_orientation_euler_angles_from_rotation_matrix(&[
            0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]);
        close(alpha, 270.0);
        close(beta, 0.0);
        close(gamma, 0.0);
    }

    #[test]
    fn gimbal_lock_with_cos_beta_positive_uses_pi_over_2() {
        // r[8] == 0, r[6] == 0, r[7] > 0: beta = pi/2, gamma = 0.
        let (_alpha, beta, gamma) = compute_orientation_euler_angles_from_rotation_matrix(&[
            1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ]);
        close(beta, 90.0);
        close(gamma, 0.0);
    }
}

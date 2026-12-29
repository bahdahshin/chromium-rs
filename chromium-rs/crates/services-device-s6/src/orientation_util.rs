// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/orientation_util.h` and `.cc`.

use std::f64::consts::PI;

use services_on_device_model_s1::generic_sensor_consts::EPSILON;

/// `ComputeOrientationEulerAnglesInRadiansFromRotationMatrix` of the anonymous
/// namespace. `r` is the row-major 3x3 rotation matrix. Returns
/// `(alpha, beta, gamma)` in radians, with alpha in [0, 2*pi).
fn euler_angles_in_radians_from_rotation_matrix(r: &[f64; 9]) -> (f64, f64, f64) {
    let (alpha, beta, gamma);
    // `r[8]` and `r[6]` are compared with `EPSILON` before their sign is
    // checked, since a number close to 0 can be either sign.
    if r[8].abs() < EPSILON {
        if r[6].abs() < EPSILON {
            // gimbal lock discontinuity
            alpha = r[3].atan2(r[0]);
            beta = if r[7] > 0.0 { PI / 2.0 } else { -PI / 2.0 };
            gamma = 0.0;
        } else if r[6] > 0.0 {
            // cos(gamma) == 0, cos(beta) > 0
            alpha = (-r[1]).atan2(r[4]);
            beta = r[7].asin();
            gamma = -PI / 2.0;
        } else {
            // cos(gamma) == 0, cos(beta) < 0
            alpha = r[1].atan2(-r[4]);
            let mut b = -r[7].asin();
            b += if b >= 0.0 { -PI } else { PI };
            beta = b;
            gamma = -PI / 2.0;
        }
    } else if r[8] > 0.0 {
        // cos(beta) > 0
        alpha = (-r[1]).atan2(r[4]);
        beta = r[7].asin();
        gamma = (-r[6]).atan2(r[8]);
    } else {
        // cos(beta) < 0
        alpha = r[1].atan2(-r[4]);
        let mut b = -r[7].asin();
        b += if b >= 0.0 { -PI } else { PI };
        beta = b;
        gamma = r[6].atan2(-r[8]);
    }

    // alpha is in [-pi, pi], make sure it is in [0, 2*pi).
    let alpha = if alpha < 0.0 { alpha + 2.0 * PI } else { alpha };
    (alpha, beta, gamma)
}

/// `device::ComputeOrientationEulerAnglesFromRotationMatrix`. `r` is the
/// row-major 3x3 rotation matrix (C++ takes a vector of 9 values). Returns
/// `(alpha, beta, gamma)` in degrees.
pub fn compute_orientation_euler_angles_from_rotation_matrix(r: &[f64; 9]) -> (f64, f64, f64) {
    let (alpha, beta, gamma) = euler_angles_in_radians_from_rotation_matrix(r);
    // `base::RadToDeg`: `rad * (180 / pi)`.
    let to_deg = |rad: f64| rad * (180.0 / PI);
    (to_deg(alpha), to_deg(beta), to_deg(gamma))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_matrix_gives_zero_angles() {
        let r = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let (alpha, beta, gamma) = compute_orientation_euler_angles_from_rotation_matrix(&r);
        assert!(alpha.abs() < 1e-9);
        assert!(beta.abs() < 1e-9);
        assert!(gamma.abs() < 1e-9);
    }

    #[test]
    fn negative_alpha_is_wrapped_into_zero_to_two_pi() {
        // Rotation of -90 degrees about z: r[1] = 1, r[4] = 0 gives alpha = atan2(-1, 0).
        let r = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let (alpha, _, _) = compute_orientation_euler_angles_from_rotation_matrix(&r);
        assert!((alpha - 270.0).abs() < 1e-9);
    }

    #[test]
    fn gimbal_lock_sets_gamma_to_zero() {
        // r[8] and r[6] are zero, r[7] > 0 gives beta = +90 degrees.
        let r = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0];
        let (_, beta, gamma) = compute_orientation_euler_angles_from_rotation_matrix(&r);
        assert!((beta - 90.0).abs() < 1e-9);
        assert_eq!(gamma, 0.0);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/generic_sensor/orientation_util.h` and
//! `.cc`.

use services_on_device_model_s1::sensor_reading::SensorReading;

/// `base::DegToRad`: the same expression as the C++ template, so the rounding
/// is the same.
fn deg_to_rad(deg: f64) -> f64 {
    deg * (std::f64::consts::PI / 180.0)
}

/// `ComputeQuaternionFromEulerAngles`. Writes the orientation quaternion of the
/// Device Orientation angles into `out_reading` and returns true. Returns false,
/// and leaves `out_reading` unchanged, if an angle is outside its range.
// The range test is written as the C++ writes it: `!(a..b).contains(&x)` would
// reject NaN, and the C++ accepts it.
#[allow(clippy::manual_range_contains)]
pub fn compute_quaternion_from_euler_angles(
    alpha: f64,
    beta: f64,
    gamma: f64,
    out_reading: &mut SensorReading,
) -> bool {
    // Ensure that the angles are within the boundaries specified by the Device
    // Orientation API.
    // Written as the C++ writes it, so that NaN passes the check the same way.
    if alpha < 0.0
        || alpha >= 360.0
        || beta < -180.0
        || beta >= 180.0
        || gamma < -90.0
        || gamma >= 90.0
    {
        return false;
    }

    let half_x_angle = deg_to_rad(beta) * 0.5;
    let half_y_angle = deg_to_rad(gamma) * 0.5;
    let half_z_angle = deg_to_rad(alpha) * 0.5;

    let cos_z = half_z_angle.cos();
    let sin_z = half_z_angle.sin();
    let cos_y = half_y_angle.cos();
    let sin_y = half_y_angle.sin();
    let cos_x = half_x_angle.cos();
    let sin_x = half_x_angle.sin();

    let mut quat = out_reading.quat();
    quat.x.assign(sin_x * cos_y * cos_z - cos_x * sin_y * sin_z);
    quat.y.assign(cos_x * sin_y * cos_z + sin_x * cos_y * sin_z);
    quat.z.assign(cos_x * cos_y * sin_z + sin_x * sin_y * cos_z);
    quat.w.assign(cos_x * cos_y * cos_z - sin_x * sin_y * sin_z);
    out_reading.set_quat(quat);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quat_of(reading: &SensorReading) -> (f64, f64, f64, f64) {
        let quat = reading.quat();
        (
            *quat.x.value(),
            *quat.y.value(),
            *quat.z.value(),
            *quat.w.value(),
        )
    }

    #[test]
    fn rejects_out_of_range_angles() {
        let mut reading = SensorReading::new();
        assert!(!compute_quaternion_from_euler_angles(
            -0.1,
            0.0,
            0.0,
            &mut reading
        ));
        assert!(!compute_quaternion_from_euler_angles(
            360.0,
            0.0,
            0.0,
            &mut reading
        ));
        assert!(!compute_quaternion_from_euler_angles(
            0.0,
            -180.0 - 1e-9,
            0.0,
            &mut reading
        ));
        assert!(!compute_quaternion_from_euler_angles(
            0.0,
            180.0,
            0.0,
            &mut reading
        ));
        assert!(!compute_quaternion_from_euler_angles(
            0.0,
            0.0,
            -90.0 - 1e-9,
            &mut reading
        ));
        assert!(!compute_quaternion_from_euler_angles(
            0.0,
            0.0,
            90.0,
            &mut reading
        ));
        // A rejected call leaves the reading unchanged.
        assert_eq!(quat_of(&reading), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn accepts_range_boundaries() {
        let mut reading = SensorReading::new();
        assert!(compute_quaternion_from_euler_angles(
            0.0,
            -180.0,
            -90.0,
            &mut reading
        ));
        assert!(compute_quaternion_from_euler_angles(
            359.999,
            179.999,
            89.999,
            &mut reading
        ));
    }

    #[test]
    fn identity_for_zero_angles() {
        let mut reading = SensorReading::new();
        assert!(compute_quaternion_from_euler_angles(
            0.0,
            0.0,
            0.0,
            &mut reading
        ));
        assert_eq!(quat_of(&reading), (0.0, 0.0, 0.0, 1.0));
    }

    #[test]
    fn quarter_turn_about_z() {
        let mut reading = SensorReading::new();
        assert!(compute_quaternion_from_euler_angles(
            90.0,
            0.0,
            0.0,
            &mut reading
        ));
        let (x, y, z, w) = quat_of(&reading);
        let half = 45.0_f64.to_radians();
        assert!(x.abs() < 1e-12);
        assert!(y.abs() < 1e-12);
        assert!((z - half.sin()).abs() < 1e-12);
        assert!((w - half.cos()).abs() < 1e-12);
    }
}

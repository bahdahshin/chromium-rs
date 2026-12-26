// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/platform_sensor_util.h` and
//! `platform_sensor_util.cc`: rounding of sensor readings, so that platforms
//! report the same values for small changes.

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_on_device_model_s1::sensor_reading::{
    SensorReading, SensorReadingField, SensorReadingQuat, SensorReadingSingle, SensorReadingXYZ,
};

/// `kAccelerometerRoundingMultiple`.
pub const ACCELEROMETER_ROUNDING_MULTIPLE: f64 = 0.1;
/// `kAlsRoundingMultiple`.
pub const ALS_ROUNDING_MULTIPLE: i32 = 50;
/// `kGyroscopeRoundingMultiple`.
pub const GYROSCOPE_ROUNDING_MULTIPLE: f64 = 0.001_745_329_251_994_329_6;
/// `kOrientationEulerRoundingMultiple`.
pub const ORIENTATION_EULER_ROUNDING_MULTIPLE: f64 = 0.1;
/// `kOrientationQuaternionRoundingMultiple`.
pub const ORIENTATION_QUATERNION_ROUNDING_MULTIPLE: f64 = 0.001_745_329_251_994_329_6;
/// `kMagnetometerRoundingMultiple`.
pub const MAGNETOMETER_ROUNDING_MULTIPLE: f64 = 0.01;
/// `kAlsSignificanceThreshold`: half of the illuminance rounding multiple.
pub const ALS_SIGNIFICANCE_THRESHOLD: i32 = ALS_ROUNDING_MULTIPLE / 2;

/// `square()` in the anonymous namespace.
fn square(x: f64) -> f64 {
    x * x
}

/// `RoundToMultiple()`. Rounds half away from zero to a multiple of
/// `multiple`. Values that are too large for the scaling become infinite, as
/// in the C++.
pub fn round_to_multiple(value: f64, multiple: f64) -> f64 {
    let scaled_value = value / multiple;
    if value < 0.0 {
        -multiple * (-scaled_value + 0.5).floor()
    } else {
        multiple * (scaled_value + 0.5).floor()
    }
}

/// Rounds one field of a reading in place.
fn round_field(field: &mut SensorReadingField<f64>, multiple: f64) {
    let value = *field.value();
    field.assign(round_to_multiple(value, multiple));
}

/// `RoundAccelerometerReading()`.
pub fn round_accelerometer_reading(reading: &mut SensorReadingXYZ) {
    round_field(&mut reading.x, ACCELEROMETER_ROUNDING_MULTIPLE);
    round_field(&mut reading.y, ACCELEROMETER_ROUNDING_MULTIPLE);
    round_field(&mut reading.z, ACCELEROMETER_ROUNDING_MULTIPLE);
}

/// `RoundGyroscopeReading()`.
pub fn round_gyroscope_reading(reading: &mut SensorReadingXYZ) {
    round_field(&mut reading.x, GYROSCOPE_ROUNDING_MULTIPLE);
    round_field(&mut reading.y, GYROSCOPE_ROUNDING_MULTIPLE);
    round_field(&mut reading.z, GYROSCOPE_ROUNDING_MULTIPLE);
}

/// `RoundIlluminanceReading()`.
pub fn round_illuminance_reading(reading: &mut SensorReadingSingle) {
    round_field(&mut reading.value, f64::from(ALS_ROUNDING_MULTIPLE));
}

/// `RoundOrientationQuaternionReading()`. Converts the rotation to an axis
/// and an angle, rounds the azimuth, elevation and angle, and converts back.
pub fn round_orientation_quaternion_reading(reading: &mut SensorReadingQuat) {
    let mut w = *reading.w.value();
    let mut x = *reading.x.value();
    let mut y = *reading.y.value();
    let mut z = *reading.z.value();

    let original_angle_div_2 = w.acos();
    let rounded_angle_div_2 = round_to_multiple(
        original_angle_div_2 * 2.0,
        ORIENTATION_QUATERNION_ROUNDING_MULTIPLE,
    ) / 2.0;

    if rounded_angle_div_2 == 0.0 {
        // If there's no rotation after rounding, return the identity quaternion.
        w = 1.0;
        x = 0.0;
        y = 0.0;
        z = 0.0;
        reading.w.assign(w);
        reading.x.assign(x);
        reading.y.assign(y);
        reading.z.assign(z);
        return;
    }

    // After this, original_angle_div_2 will definitely not be too close to 0.
    let sin_angle_div_2 = original_angle_div_2.sin();
    let mut axis_x = x / sin_angle_div_2;
    let mut axis_y = y / sin_angle_div_2;
    let mut axis_z = z / sin_angle_div_2;

    // Convert from (x,y,z) vector to azimuth/elevation.
    let xy_dist = (square(axis_x) + square(axis_y)).sqrt();
    let azim = axis_x.atan2(axis_y);
    let elev = axis_z.atan2(xy_dist);

    let azim = round_to_multiple(azim, ORIENTATION_QUATERNION_ROUNDING_MULTIPLE);
    let elev = round_to_multiple(elev, ORIENTATION_QUATERNION_ROUNDING_MULTIPLE);

    // Convert back from azimuth/elevation to the (x,y,z) unit vector.
    axis_x = azim.sin() * elev.cos();
    axis_y = azim.cos() * elev.cos();
    axis_z = elev.sin();

    // Reconstruct the quaternion from (x,y,z,rotation).
    let sin_rounded_angle_div_2 = rounded_angle_div_2.sin();
    x = axis_x * sin_rounded_angle_div_2;
    y = axis_y * sin_rounded_angle_div_2;
    z = axis_z * sin_rounded_angle_div_2;
    w = rounded_angle_div_2.cos();

    reading.x.assign(x);
    reading.y.assign(y);
    reading.z.assign(z);
    reading.w.assign(w);
}

/// `RoundOrientationEulerReading()`.
pub fn round_orientation_euler_reading(reading: &mut SensorReadingXYZ) {
    round_field(&mut reading.x, ORIENTATION_EULER_ROUNDING_MULTIPLE);
    round_field(&mut reading.y, ORIENTATION_EULER_ROUNDING_MULTIPLE);
    round_field(&mut reading.z, ORIENTATION_EULER_ROUNDING_MULTIPLE);
}

/// `RoundMagnetometerReading()`.
pub fn round_magnetometer_reading(reading: &mut SensorReadingXYZ) {
    round_field(&mut reading.x, MAGNETOMETER_ROUNDING_MULTIPLE);
    round_field(&mut reading.y, MAGNETOMETER_ROUNDING_MULTIPLE);
    round_field(&mut reading.z, MAGNETOMETER_ROUNDING_MULTIPLE);
}

/// `RoundSensorReading()`: rounds the view of `reading` that `sensor_type`
/// uses. The C++ union members are the views `xyz()`, `als()` and `quat()`.
pub fn round_sensor_reading(reading: &mut SensorReading, sensor_type: SensorType) {
    match sensor_type {
        SensorType::ACCELEROMETER | SensorType::GRAVITY | SensorType::LINEAR_ACCELERATION => {
            let mut xyz = reading.xyz();
            round_accelerometer_reading(&mut xyz);
            reading.set_xyz(xyz);
        }
        SensorType::GYROSCOPE => {
            let mut xyz = reading.xyz();
            round_gyroscope_reading(&mut xyz);
            reading.set_xyz(xyz);
        }
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
        | SensorType::RELATIVE_ORIENTATION_EULER_ANGLES => {
            let mut xyz = reading.xyz();
            round_orientation_euler_reading(&mut xyz);
            reading.set_xyz(xyz);
        }
        SensorType::ABSOLUTE_ORIENTATION_QUATERNION
        | SensorType::RELATIVE_ORIENTATION_QUATERNION => {
            let mut quat = reading.quat();
            round_orientation_quaternion_reading(&mut quat);
            reading.set_quat(quat);
        }
        SensorType::AMBIENT_LIGHT => {
            let mut als = reading.als();
            round_illuminance_reading(&mut als);
            reading.set_als(als);
        }
        SensorType::MAGNETOMETER => {
            let mut xyz = reading.xyz();
            round_magnetometer_reading(&mut xyz);
            reading.set_xyz(xyz);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `EXPECT_DOUBLE_EQ`: equal, or within 4 units in the last place.
    /// The distance is counted between the bit patterns, as in gtest, so the
    /// largest finite value and infinity are 1 unit apart.
    fn assert_double_eq(expected: f64, actual: f64) {
        assert!(!expected.is_nan() && !actual.is_nan());
        let ordered = |value: f64| {
            let bits = value.abs().to_bits() as i64;
            i128::from(if value.is_sign_negative() {
                -bits
            } else {
                bits
            })
        };
        assert!(
            (ordered(expected) - ordered(actual)).abs() <= 4,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn round_positive() {
        assert_double_eq(1.2, round_to_multiple(1.20, 0.1));
        assert_double_eq(1.2, round_to_multiple(1.24, 0.1));
        assert_double_eq(1.3, round_to_multiple(1.25, 0.1));
        assert_double_eq(1.3, round_to_multiple(1.29, 0.1));
    }

    #[test]
    fn round_negative() {
        assert_double_eq(-1.2, round_to_multiple(-1.20, 0.1));
        assert_double_eq(-1.2, round_to_multiple(-1.24, 0.1));
        assert_double_eq(-1.3, round_to_multiple(-1.25, 0.1));
        assert_double_eq(-1.3, round_to_multiple(-1.29, 0.1));
    }

    #[test]
    fn round_zero() {
        assert_double_eq(0.0, round_to_multiple(0.0, 0.1));
    }

    #[test]
    fn round_max() {
        assert_double_eq(f64::MAX, round_to_multiple(f64::MAX, 0.1));
        assert_double_eq(f64::MAX, round_to_multiple(f64::MAX, 5.0));
    }

    #[test]
    fn round_lowest() {
        assert_double_eq(f64::MIN, round_to_multiple(f64::MIN, 0.1));
        assert_double_eq(f64::MIN, round_to_multiple(f64::MIN, 5.0));
    }

    #[test]
    fn round_min() {
        assert_double_eq(0.0, round_to_multiple(f64::MIN_POSITIVE, 0.1));
        assert_double_eq(0.0, round_to_multiple(f64::MIN_POSITIVE, 5.0));
    }

    #[test]
    fn round_quaternion() {
        // A hard coded quaternion and known outputs.
        let mut quat = SensorReadingQuat::default();
        quat.x.assign(0.408333);
        quat.y.assign(-0.694318);
        quat.z.assign(-0.107955);
        quat.w.assign(0.582693);
        round_orientation_quaternion_reading(&mut quat);
        assert_double_eq(0.408_798_940_459_560_7, *quat.x.value());
        assert_double_eq(-0.694_002_884_437_778, *quat.y.value());
        assert_double_eq(-0.107_470_544_634_438_45, *quat.z.value());
        assert_double_eq(0.582_832_312_682_783_5, *quat.w.value());

        // Zero angle: detects division by zero.
        quat.x.assign(0.408333);
        quat.y.assign(-0.694318);
        quat.z.assign(-0.107955);
        quat.w.assign(1.0);
        round_orientation_quaternion_reading(&mut quat);
        assert_double_eq(0.0, *quat.x.value());
        assert_double_eq(0.0, *quat.y.value());
        assert_double_eq(0.0, *quat.z.value());
        assert_double_eq(1.0, *quat.w.value());

        // w is cos(round(acos(w)*2)/2), which has more floating point error
        // than EXPECT_DOUBLE_EQ allows, so the small values are checked
        // against an epsilon.
        let epsilon = 1.0e-15;
        let root_half = 2.0_f64.sqrt() / 2.0;
        quat.x.assign(root_half);
        quat.y.assign(0.0);
        quat.z.assign(root_half);
        quat.w.assign(0.0);
        round_orientation_quaternion_reading(&mut quat);
        assert_double_eq(root_half, *quat.x.value());
        assert!(quat.y.value().abs() < epsilon);
        assert_double_eq(root_half, *quat.z.value());
        assert!(quat.w.value().abs() < epsilon);
    }

    #[test]
    fn round_sensor_reading_uses_the_view_of_the_type() {
        let mut reading = SensorReading::new();
        let mut xyz = SensorReadingXYZ::default();
        xyz.x.assign(1.24);
        xyz.y.assign(-1.24);
        xyz.z.assign(0.04);
        reading.set_xyz(xyz);
        round_sensor_reading(&mut reading, SensorType::ACCELEROMETER);
        let rounded = reading.xyz();
        assert_double_eq(1.2, *rounded.x.value());
        assert_double_eq(-1.2, *rounded.y.value());
        assert_double_eq(0.0, *rounded.z.value());

        let mut als = SensorReadingSingle::default();
        als.value.assign(120.0);
        reading.set_als(als);
        round_sensor_reading(&mut reading, SensorType::AMBIENT_LIGHT);
        assert_double_eq(100.0, *reading.als().value.value());
    }
}

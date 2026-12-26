// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/generic_sensor/sensor_traits.h` and
//! `sensor_traits.cc`.
//!
//! The C++ `SensorTraits<type>` is a template specialised per sensor type,
//! with two constants. Rust has no class template over an enum value here, so
//! [`SensorTraits`] holds the default constants and [`frequency_limits`] lists
//! the per-type values.

use chromium_mojom::services::device::public::mojom::sensor::SensorType;

/// The primary template: `kMaxAllowedFrequency` and `kDefaultFrequency`.
pub struct SensorTraits;

impl SensorTraits {
    /// `SensorTraits<type>::kMaxAllowedFrequency` for the primary template.
    pub const MAX_ALLOWED_FREQUENCY: f64 = 60.0;
    /// `SensorTraits<type>::kDefaultFrequency` for the primary template. Used
    /// if the actual value cannot be obtained from the platform.
    pub const DEFAULT_FREQUENCY: f64 = 10.0;
}

/// `(kMaxAllowedFrequency, kDefaultFrequency)` of `SensorTraits<type>`.
///
/// AMBIENT_LIGHT and MAGNETOMETER have their own specialisations; the other
/// types use the primary template.
const fn frequency_limits(sensor_type: SensorType) -> (f64, f64) {
    match sensor_type {
        SensorType::AMBIENT_LIGHT => (10.0, 5.0),
        SensorType::MAGNETOMETER => (10.0, 10.0),
        SensorType::ACCELEROMETER
        | SensorType::LINEAR_ACCELERATION
        | SensorType::GRAVITY
        | SensorType::GYROSCOPE
        | SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
        | SensorType::ABSOLUTE_ORIENTATION_QUATERNION
        | SensorType::RELATIVE_ORIENTATION_EULER_ANGLES
        | SensorType::RELATIVE_ORIENTATION_QUATERNION => (
            SensorTraits::MAX_ALLOWED_FREQUENCY,
            SensorTraits::DEFAULT_FREQUENCY,
        ),
    }
}

/// `GetSensorMaxAllowedFrequency()`.
pub fn get_sensor_max_allowed_frequency(sensor_type: SensorType) -> f64 {
    frequency_limits(sensor_type).0
}

/// `GetSensorDefaultFrequency()`.
pub fn get_sensor_default_frequency(sensor_type: SensorType) -> f64 {
    frequency_limits(sensor_type).1
}

/// `IsValidSensorFrequency()`. Rejects NaN, +/-inf, zero and negative frequencies.
pub fn is_valid_sensor_frequency(frequency: f64) -> bool {
    frequency.is_finite() && frequency > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_type_limits_match_the_specialisations() {
        assert_eq!(
            get_sensor_max_allowed_frequency(SensorType::AMBIENT_LIGHT),
            10.0
        );
        assert_eq!(get_sensor_default_frequency(SensorType::AMBIENT_LIGHT), 5.0);
        assert_eq!(
            get_sensor_max_allowed_frequency(SensorType::MAGNETOMETER),
            10.0
        );
        assert_eq!(get_sensor_default_frequency(SensorType::MAGNETOMETER), 10.0);
        assert_eq!(
            get_sensor_max_allowed_frequency(SensorType::GYROSCOPE),
            60.0
        );
        assert_eq!(get_sensor_default_frequency(SensorType::GYROSCOPE), 10.0);
    }

    #[test]
    fn frequency_validity() {
        assert!(is_valid_sensor_frequency(0.5));
        assert!(!is_valid_sensor_frequency(0.0));
        assert!(!is_valid_sensor_frequency(-1.0));
        assert!(!is_valid_sensor_frequency(f64::NAN));
        assert!(!is_valid_sensor_frequency(f64::INFINITY));
    }
}

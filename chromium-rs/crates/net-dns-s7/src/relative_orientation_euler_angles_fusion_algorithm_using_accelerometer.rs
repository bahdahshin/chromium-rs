// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of
//! `services/device/generic_sensor/relative_orientation_euler_angles_fusion_algorithm_using_accelerometer.{h,cc}`:
//! relative orientation in Euler angles, computed from the accelerometer.

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_device_s4::platform_sensor_fusion::{FusionAlgorithm, FusionSources};
use services_on_device_model_s1::sensor_reading::SensorReading;

use crate::fusion_sources_link::{source_reading, SourcesLink};

/// `base::kMeanGravityDouble` from `base/numerics/math_constants.h`.
const MEAN_GRAVITY_DOUBLE: f64 = 9.80665;

/// `base::RadToDeg`: `rad * (180 / pi)`.
pub(crate) fn rad_to_deg(rad: f64) -> f64 {
    rad * (180.0 / PI)
}

/// `ComputeRelativeOrientationFromAccelerometer`. Returns `(alpha, beta, gamma)`
/// in degrees. Alpha cannot be computed from the accelerometer, so it is NaN.
pub fn compute_relative_orientation_from_accelerometer(
    acceleration_x: f64,
    acceleration_y: f64,
    acceleration_z: f64,
) -> (f64, f64, f64) {
    // Transform the accelerometer values to W3C draft angles.
    //
    // Accelerometer values are the dot products of the sensor axes by the
    // gravity vector 'g', with the result for the z axis inverted. Calculate the
    // third row of the z-x-y Euler angles rotation matrix (R = Ry * Rx * Rz),
    // with alpha = 0:
    //
    // x_acc = sin(gamma)
    // y_acc = - cos(gamma) * sin(beta)
    // z_acc = cos(beta) * cos(gamma)
    //
    // Alpha is assumed to be zero, which gives enough information to solve the
    // equations.
    let alpha_in_degrees = f64::NAN;
    let mut beta_in_degrees = rad_to_deg(f64::atan2(-acceleration_y, acceleration_z));
    let mut gamma_in_degrees = rad_to_deg((acceleration_x / MEAN_GRAVITY_DOUBLE).asin());

    // Convert beta and gamma to fit the intervals in the specification. Beta is
    // [-180, 180) and gamma is [-90, 90).
    if beta_in_degrees >= 180.0 {
        beta_in_degrees = -180.0;
    }
    if gamma_in_degrees >= 90.0 {
        gamma_in_degrees = -90.0;
    }
    debug_assert!(beta_in_degrees >= -180.0);
    debug_assert!(beta_in_degrees < 180.0);
    debug_assert!(gamma_in_degrees >= -90.0);
    debug_assert!(gamma_in_degrees < 90.0);
    (alpha_in_degrees, beta_in_degrees, gamma_in_degrees)
}

/// `device::RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer`.
pub struct RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer {
    base: PlatformSensorFusionAlgorithmBase,
    sources: SourcesLink,
}

impl RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer {
    /// `RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer()`.
    pub fn new() -> Self {
        Self {
            base: PlatformSensorFusionAlgorithmBase::new(
                SensorType::RELATIVE_ORIENTATION_EULER_ANGLES,
                BTreeSet::from([SensorType::ACCELEROMETER]),
            ),
            sources: SourcesLink::default(),
        }
    }
}

impl Default for RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformSensorFusionAlgorithm
    for RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer
{
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase {
        &mut self.base
    }

    /// `GetFusedDataInternal`. Every accelerometer reading gives a new value.
    fn get_fused_data_internal(
        &mut self,
        _which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        let sources = self.sources.sources();
        let Some(reading) = source_reading(&*sources, SensorType::ACCELEROMETER) else {
            return false;
        };
        let acc = reading.xyz();
        let (alpha, beta, gamma) = compute_relative_orientation_from_accelerometer(
            *acc.x.value(),
            *acc.y.value(),
            *acc.z.value(),
        );
        // The orientation is stored as (beta, gamma, alpha) in x, y and z.
        let mut euler = fused_reading.xyz();
        euler.z.assign(alpha);
        euler.x.assign(beta);
        euler.y.assign(gamma);
        fused_reading.set_xyz(euler);
        true
    }
}

impl FusionAlgorithm for RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer {
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources.attach(sources);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::fusion_test_support::{accelerometer_reading, attach, xyz_of, FakeFusionSources};

    const G: f64 = MEAN_GRAVITY_DOUBLE;

    /// `EXPECT_DOUBLE_EQ`: the two values are within four units in the last
    /// place of each other, as gtest's `AlmostEquals` decides it.
    fn assert_double_eq(expected: f64, actual: f64) {
        assert!(
            ulps_apart(expected, actual) <= 4,
            "expected {expected}, got {actual}"
        );
    }

    /// The distance of two doubles in units in the last place, as gtest's
    /// `FloatingPoint::DistanceBetweenSignAndMagnitudeNumbers` gives it.
    /// NaN is infinitely far from every value.
    fn ulps_apart(a: f64, b: f64) -> u64 {
        const SIGN: u64 = 1 << 63;
        if a.is_nan() || b.is_nan() {
            return u64::MAX;
        }
        let biased = |x: f64| {
            let bits = x.to_bits();
            if bits & SIGN != 0 {
                (!bits).wrapping_add(1)
            } else {
                SIGN | bits
            }
        };
        let (a, b) = (biased(a), biased(b));
        a.abs_diff(b)
    }

    fn verify(
        acceleration: (f64, f64, f64),
        expected_beta_in_degrees: f64,
        expected_gamma_in_degrees: f64,
    ) {
        let mut algorithm = RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer::new();
        let fused_sensor: Rc<FakeFusionSources> = FakeFusionSources::new();
        attach(&mut algorithm, &fused_sensor);
        assert_eq!(1, algorithm.source_types().len());

        let (x, y, z) = acceleration;
        fused_sensor.set_sensor_reading(
            SensorType::ACCELEROMETER,
            accelerometer_reading(x, y, z, 0.0),
            true,
        );
        let mut fused_reading = SensorReading::new();
        assert!(algorithm.get_fused_data(SensorType::ACCELEROMETER, &mut fused_reading));
        // The orientation is (beta, gamma, alpha) in x, y and z.
        let (beta, gamma, alpha) = xyz_of(&fused_reading);
        // The accelerometer cannot give alpha.
        assert!(alpha.is_nan());
        assert_double_eq(expected_beta_in_degrees, beta);
        assert_double_eq(expected_gamma_in_degrees, gamma);
    }

    #[test]
    fn no_accelerometer_reading() {
        let mut algorithm = RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometer::new();
        let fused_sensor = FakeFusionSources::new();
        attach(&mut algorithm, &fused_sensor);
        fused_sensor.set_sensor_reading(SensorType::ACCELEROMETER, SensorReading::new(), false);
        let mut fused_reading = SensorReading::new();
        assert!(!algorithm.get_fused_data(SensorType::ACCELEROMETER, &mut fused_reading));
    }

    /// A device resting flat.
    #[test]
    fn neutral_orientation() {
        verify((0.0, 0.0, G), 0.0, 0.0);
    }

    /// An upside-down device. The W3C boundary [-180, 180) makes beta negative.
    #[test]
    fn upside_down() {
        verify((0.0, 0.0, -G), -180.0, 0.0);
    }

    /// Before the device is completely upside-down, beta is positive.
    #[test]
    fn before_upside_down_boundary() {
        verify((0.0, -G / 2.0, -G / 2.0), 135.0, 0.0);
    }

    /// A device lying on its top edge.
    #[test]
    fn top_edge() {
        verify((0.0, G, 0.0), -90.0, 0.0);
    }

    /// Before a device is completely on its top edge.
    #[test]
    fn before_top_edge_boundary() {
        verify((0.0, G / 2.0, G / 2.0), -45.0, 0.0);
    }

    /// A device lying on its bottom edge.
    #[test]
    fn bottom_edge() {
        verify((0.0, -G, 0.0), 90.0, 0.0);
    }

    /// Before a device is completely on its bottom edge.
    #[test]
    fn before_bottom_edge_boundary() {
        verify((0.0, -G / 2.0, G / 2.0), 45.0, 0.0);
    }

    /// A device lying on its left edge.
    #[test]
    fn left_edge() {
        verify((-G, 0.0, 0.0), 0.0, -90.0);
    }

    /// Before the device is completely on its left side, gamma is negative.
    #[test]
    fn before_left_edge_boundary() {
        verify((-G / 2f64.sqrt(), 0.0, G / 2f64.sqrt()), 0.0, -45.0);
    }

    /// A device lying on its right edge. The W3C boundary [-90, 90) makes gamma
    /// negative.
    #[test]
    fn right_edge() {
        verify((G, 0.0, 0.0), 0.0, -90.0);
    }

    /// Before the device is completely on its right side, gamma is positive.
    #[test]
    fn before_right_edge_boundary() {
        verify((G / 2f64.sqrt(), 0.0, G / 2f64.sqrt()), 0.0, 45.0);
    }
}

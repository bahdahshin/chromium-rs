// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer.{h,cc}`
//! and of its unit test.
//!
//! The algorithm itself is ported in `services-device-s4`, which is the owner of
//! the file in the source tree. It is re-exported here, unchanged. The twelve
//! tests of `..._unittest.cc` are ported below, with a fake fused sensor that
//! stands in for `FakePlatformSensorFusion`.

pub use services_device_s4::absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer::AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer;

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::{Rc, Weak};

    use chromium_mojom::services::device::public::mojom::sensor::SensorType;
    use services_device_s1::platform_sensor_fusion_algorithm::PlatformSensorFusionAlgorithm;
    use services_device_s4::platform_sensor_fusion::{FusionAlgorithm, FusionSources};
    use services_on_device_model_s1::generic_sensor_consts::EPSILON;
    use services_on_device_model_s1::sensor_reading::SensorReading;

    use super::AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer as Algorithm;

    /// `base::DegToRad`: `deg * (pi / 180)`.
    fn deg_to_rad(degrees: f64) -> f64 {
        degrees * (std::f64::consts::PI / 180.0)
    }

    /// `FakePlatformSensorFusion`: the source readings that the test sets.
    #[derive(Default)]
    struct FakeSources {
        readings: RefCell<BTreeMap<SensorType, (SensorReading, bool)>>,
    }

    impl FakeSources {
        /// `SetSensorReading`.
        fn set_sensor_reading(
            &self,
            sensor_type: SensorType,
            reading: SensorReading,
            success: bool,
        ) {
            self.readings
                .borrow_mut()
                .insert(sensor_type, (reading, success));
        }
    }

    impl FusionSources for FakeSources {
        /// `GetSourceReading`: copies the stored reading when it is valid.
        fn get_source_reading(&self, sensor_type: SensorType, result: &mut SensorReading) -> bool {
            match self.readings.borrow().get(&sensor_type) {
                Some((reading, success)) => {
                    *result = *reading;
                    *success
                }
                None => false,
            }
        }
    }

    /// The fixture of the C++ test. The fake is kept alive here, since the
    /// algorithm holds a `Weak`.
    struct Fixture {
        algorithm: Algorithm,
        fake_fusion_sensor: Rc<FakeSources>,
    }

    fn fixture() -> Fixture {
        let mut algorithm = Algorithm::new();
        let fake: Rc<FakeSources> = Rc::new(FakeSources::default());
        let weak: Weak<dyn FusionSources> = Rc::downgrade(&fake) as Weak<dyn FusionSources>;
        algorithm.attach_sources(weak);
        // EXPECT_EQ(2UL, source_types().size()).
        assert_eq!(algorithm.source_types().len(), 2);
        Fixture {
            algorithm,
            fake_fusion_sensor: fake,
        }
    }

    /// A reading whose `accel` view holds `(x, y, z)`, as the C++ test sets
    /// `accel.x`, `accel.y` and `accel.z`.
    fn accel_reading(x: f64, y: f64, z: f64) -> SensorReading {
        let mut reading = SensorReading::new();
        let mut xyz = reading.xyz();
        *xyz.x.value_mut() = x;
        *xyz.y.value_mut() = y;
        *xyz.z.value_mut() = z;
        reading.set_xyz(xyz);
        reading
    }

    /// `VerifyAbsoluteOrientationEulerAngles`.
    fn verify_absolute_orientation_euler_angles(
        gravity: [f64; 3],
        geomagnetic: [f64; 3],
        expected_alpha_in_degrees: f64,
        expected_beta_in_degrees: f64,
        expected_gamma_in_degrees: f64,
    ) {
        let mut fixture = fixture();
        fixture.fake_fusion_sensor.set_sensor_reading(
            SensorType::ACCELEROMETER,
            accel_reading(gravity[0], gravity[1], gravity[2]),
            true,
        );
        fixture.fake_fusion_sensor.set_sensor_reading(
            SensorType::MAGNETOMETER,
            accel_reading(geomagnetic[0], geomagnetic[1], geomagnetic[2]),
            true,
        );
        let mut fused = SensorReading::new();
        assert!(fixture
            .algorithm
            .get_fused_data(SensorType::ACCELEROMETER, &mut fused));
        let euler = fused.xyz();
        // z is alpha, x is beta and y is gamma.
        assert!((expected_alpha_in_degrees - *euler.z.value()).abs() < EPSILON);
        assert!((expected_beta_in_degrees - *euler.x.value()).abs() < EPSILON);
        assert!((expected_gamma_in_degrees - *euler.y.value()).abs() < EPSILON);
    }

    #[test]
    fn accelerometer_reading_not_changed() {
        let mut fixture = fixture();
        let reading = SensorReading::new();
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(SensorType::ACCELEROMETER, reading, true);
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(SensorType::MAGNETOMETER, reading, true);
        let mut fused = SensorReading::new();
        assert!(!fixture
            .algorithm
            .get_fused_data(SensorType::MAGNETOMETER, &mut fused));
    }

    #[test]
    fn no_accelerometer_reading() {
        let mut fixture = fixture();
        let reading = SensorReading::new();
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(SensorType::ACCELEROMETER, reading, false);
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(SensorType::MAGNETOMETER, reading, true);
        let mut fused = SensorReading::new();
        assert!(!fixture
            .algorithm
            .get_fused_data(SensorType::ACCELEROMETER, &mut fused));
    }

    #[test]
    fn no_magnetometer_reading() {
        let mut fixture = fixture();
        let reading = SensorReading::new();
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(SensorType::ACCELEROMETER, reading, true);
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(SensorType::MAGNETOMETER, reading, false);
        let mut fused = SensorReading::new();
        assert!(!fixture
            .algorithm
            .get_fused_data(SensorType::ACCELEROMETER, &mut fused));
    }

    #[test]
    fn gravity_less_than_ten_percent_of_normal_value() {
        let mut fixture = fixture();
        fixture.fake_fusion_sensor.set_sensor_reading(
            SensorType::ACCELEROMETER,
            accel_reading(0.1, 0.2, 0.3),
            true,
        );
        fixture.fake_fusion_sensor.set_sensor_reading(
            SensorType::MAGNETOMETER,
            accel_reading(1.0, 2.0, 3.0),
            true,
        );
        let mut fused = SensorReading::new();
        assert!(!fixture
            .algorithm
            .get_fused_data(SensorType::ACCELEROMETER, &mut fused));
    }

    #[test]
    fn norm_h_is_too_small() {
        let mut fixture = fixture();
        fixture.fake_fusion_sensor.set_sensor_reading(
            SensorType::ACCELEROMETER,
            accel_reading(1.0, 1.0, 1.0),
            true,
        );
        fixture.fake_fusion_sensor.set_sensor_reading(
            SensorType::MAGNETOMETER,
            accel_reading(1.0, 1.0, 1.0),
            true,
        );
        let mut fused = SensorReading::new();
        assert!(!fixture
            .algorithm
            .get_fused_data(SensorType::ACCELEROMETER, &mut fused));
    }

    #[test]
    fn identity() {
        verify_absolute_orientation_euler_angles([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0.0, 0.0, 0.0);
    }

    #[test]
    fn beta_is_45_degrees() {
        verify_absolute_orientation_euler_angles(
            [0.0, deg_to_rad(45.0).sin(), deg_to_rad(45.0).cos()],
            [0.0, 1.0, 0.0],
            0.0,
            45.0,
            0.0,
        );
    }

    #[test]
    fn gamma_is_45_degrees() {
        verify_absolute_orientation_euler_angles(
            [-deg_to_rad(45.0).sin(), 0.0, deg_to_rad(45.0).cos()],
            [0.0, 1.0, 0.0],
            0.0,
            0.0,
            45.0,
        );
    }

    #[test]
    fn alpha_is_45_degrees() {
        verify_absolute_orientation_euler_angles(
            [0.0, 0.0, 1.0],
            [deg_to_rad(45.0).sin(), deg_to_rad(45.0).cos(), 0.0],
            45.0,
            0.0,
            0.0,
        );
    }

    #[test]
    fn gimbal_lock() {
        // Favor alpha instead of gamma.
        verify_absolute_orientation_euler_angles(
            [0.0, 1.0, 0.0],
            [deg_to_rad(45.0).sin(), 0.0, -deg_to_rad(45.0).cos()],
            45.0,
            90.0,
            0.0,
        );
    }

    #[test]
    fn beta_is_greater_than_90_degrees() {
        verify_absolute_orientation_euler_angles(
            [0.0, deg_to_rad(45.0).cos(), -deg_to_rad(45.0).sin()],
            [0.0, 0.0, -1.0],
            0.0,
            135.0,
            0.0,
        );
    }

    #[test]
    fn gamma_is_minus_90_degrees() {
        verify_absolute_orientation_euler_angles(
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            180.0,
            -180.0,
            -90.0,
        );
    }
}

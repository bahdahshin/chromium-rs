// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of
//! `services/device/generic_sensor/relative_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_gyroscope.{h,cc}`:
//! relative orientation in Euler angles, from the accelerometer and the
//! gyroscope with a complementary filter.

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_device_s4::platform_sensor_fusion::{FusionAlgorithm, FusionSources};
use services_on_device_model_s1::generic_sensor_consts::EPSILON;
use services_on_device_model_s1::sensor_reading::SensorReading;

use crate::fusion_sources_link::{source_reading, SourcesLink};
use crate::relative_orientation_euler_angles_fusion_algorithm_using_accelerometer::rad_to_deg;

/// The weight of the gyroscope in the complementary filter.
const BIAS: f64 = 0.98;

/// `device::RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope`.
pub struct RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope {
    base: PlatformSensorFusionAlgorithmBase,
    sources: SourcesLink,
    timestamp: f64,
    alpha: f64,
    beta: f64,
    gamma: f64,
}

impl RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope {
    /// `RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope()`.
    pub fn new() -> Self {
        let mut algorithm = Self {
            base: PlatformSensorFusionAlgorithmBase::new(
                SensorType::RELATIVE_ORIENTATION_EULER_ANGLES,
                BTreeSet::from([SensorType::ACCELEROMETER, SensorType::GYROSCOPE]),
            ),
            sources: SourcesLink::default(),
            timestamp: 0.0,
            alpha: 0.0,
            beta: 0.0,
            gamma: 0.0,
        };
        algorithm.reset();
        algorithm
    }
}

impl Default for RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformSensorFusionAlgorithm
    for RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope
{
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase {
        &mut self.base
    }

    /// `Reset`.
    fn reset(&mut self) {
        self.timestamp = 0.0;
        self.alpha = 0.0;
        self.beta = 0.0;
        self.gamma = 0.0;
    }

    /// `GetFusedDataInternal`. A new value is made only when the gyroscope
    /// reading changes.
    fn get_fused_data_internal(
        &mut self,
        which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        let sources = self.sources.sources();
        // Only generate a new sensor value when the gyroscope reading changes.
        if which_sensor_changed != SensorType::GYROSCOPE {
            return false;
        }

        let Some(accelerometer_reading) = source_reading(&*sources, SensorType::ACCELEROMETER)
        else {
            return false;
        };
        let Some(gyroscope_reading) = source_reading(&*sources, SensorType::GYROSCOPE) else {
            return false;
        };

        let dt = if self.timestamp != 0.0 {
            gyroscope_reading.timestamp() - self.timestamp
        } else {
            0.0
        };
        self.timestamp = gyroscope_reading.timestamp();

        let accel = accelerometer_reading.xyz();
        let accel_x = *accel.x.value();
        let accel_y = *accel.y.value();
        let accel_z = *accel.z.value();
        let gyro = gyroscope_reading.xyz();
        let gyro_x = *gyro.x.value();
        let gyro_y = *gyro.y.value();
        let gyro_z = *gyro.z.value();

        // Treat the acceleration vector as an orientation vector by normalizing
        // it. If the device is flipped, the vector points the other way, and the
        // accelerometer alone cannot tell which way the device is oriented.
        let norm = (accel_x * accel_x + accel_y * accel_y + accel_z * accel_z).sqrt();
        let mut norm_reciprocal = 0.0;
        // Avoid dividing by zero.
        if norm > EPSILON {
            norm_reciprocal = 1.0 / norm;
        }

        // As only half (PI rad) of the full spectrum (2*PI rad) can be covered,
        // the unit vector, with values in [-1, 1], is multiplied by PI/2. That
        // covers [-PI/2, PI/2].
        let scale = PI / 2.0;

        self.alpha += gyro_z * dt;
        // Make sure |alpha| is in [0, 2*PI).
        self.alpha %= 2.0 * PI;
        if self.alpha < 0.0 {
            self.alpha += 2.0 * PI;
        }

        self.beta =
            BIAS * (self.beta + gyro_x * dt) + (1.0 - BIAS) * (accel_x * scale * norm_reciprocal);
        // Make sure |beta| is in [-PI, PI).
        self.beta %= 2.0 * PI;
        if self.beta >= PI {
            self.beta -= 2.0 * PI;
        } else if self.beta < -PI {
            self.beta += 2.0 * PI;
        }

        self.gamma =
            BIAS * (self.gamma + gyro_y * dt) + (1.0 - BIAS) * (accel_y * -scale * norm_reciprocal);
        // Make sure |gamma| is in [-PI/2, PI/2).
        self.gamma %= PI;
        if self.gamma >= FRAC_PI_2 {
            self.gamma -= PI;
        } else if self.gamma < -FRAC_PI_2 {
            self.gamma += PI;
        }

        // The orientation is stored as (beta, gamma, alpha) in x, y and z.
        let mut euler = fused_reading.xyz();
        euler.z.assign(rad_to_deg(self.alpha));
        euler.x.assign(rad_to_deg(self.beta));
        euler.y.assign(rad_to_deg(self.gamma));
        fused_reading.set_xyz(euler);
        true
    }
}

impl FusionAlgorithm
    for RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope
{
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources.attach(sources);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::fusion_test_support::{accelerometer_reading, attach, xyz_of, FakeFusionSources};
    use services_on_device_model_s1::generic_sensor_consts::EPSILON;

    /// `base::kMeanGravityDouble`.
    const G: f64 = 9.80665;

    struct Fixture {
        algorithm: RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope,
        fused_sensor: Rc<FakeFusionSources>,
    }

    fn fixture() -> Fixture {
        let mut algorithm =
            RelativeOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndGyroscope::new();
        let fused_sensor = FakeFusionSources::new();
        attach(&mut algorithm, &fused_sensor);
        assert_eq!(2, algorithm.source_types().len());
        Fixture {
            algorithm,
            fused_sensor,
        }
    }

    /// A gyroscope reading with the given rates and timestamp.
    fn gyroscope_reading(x: f64, y: f64, z: f64, timestamp: f64) -> SensorReading {
        let mut reading = SensorReading::new();
        let mut xyz = reading.xyz();
        xyz.x.assign(x);
        xyz.y.assign(y);
        xyz.z.assign(z);
        xyz.timestamp.assign(timestamp);
        reading.set_xyz(xyz);
        reading
    }

    impl Fixture {
        /// `VerifyRelativeOrientation`: the fused value of one gyroscope
        /// reading, given the accelerometer reading that is before it.
        fn verify(
            &mut self,
            accel: (f64, f64, f64),
            gyro: (f64, f64, f64),
            gyro_timestamp: f64,
            expected: (f64, f64, f64),
        ) {
            let (accel_x, accel_y, accel_z) = accel;
            self.fused_sensor.set_sensor_reading(
                SensorType::ACCELEROMETER,
                accelerometer_reading(accel_x, accel_y, accel_z, 0.0),
                true,
            );
            let (gyro_x, gyro_y, gyro_z) = gyro;
            self.fused_sensor.set_sensor_reading(
                SensorType::GYROSCOPE,
                gyroscope_reading(gyro_x, gyro_y, gyro_z, gyro_timestamp),
                true,
            );
            let mut fused_reading = SensorReading::new();
            assert!(self
                .algorithm
                .get_fused_data(SensorType::GYROSCOPE, &mut fused_reading));
            // The orientation is (beta, gamma, alpha) in x, y and z.
            let (beta, gamma, alpha) = xyz_of(&fused_reading);
            assert!(
                (expected.0 - alpha).abs() < EPSILON,
                "alpha {alpha} vs {}",
                expected.0
            );
            assert!(
                (expected.1 - beta).abs() < EPSILON,
                "beta {beta} vs {}",
                expected.1
            );
            assert!(
                (expected.2 - gamma).abs() < EPSILON,
                "gamma {gamma} vs {}",
                expected.2
            );
        }
    }

    #[test]
    fn gyroscope_reading_not_changed() {
        let mut f = fixture();
        f.fused_sensor
            .set_sensor_reading(SensorType::ACCELEROMETER, SensorReading::new(), true);
        f.fused_sensor
            .set_sensor_reading(SensorType::GYROSCOPE, SensorReading::new(), true);
        let mut fused_reading = SensorReading::new();
        assert!(!f
            .algorithm
            .get_fused_data(SensorType::ACCELEROMETER, &mut fused_reading));
    }

    #[test]
    fn no_accelerometer_reading() {
        let mut f = fixture();
        f.fused_sensor
            .set_sensor_reading(SensorType::ACCELEROMETER, SensorReading::new(), false);
        f.fused_sensor
            .set_sensor_reading(SensorType::GYROSCOPE, SensorReading::new(), true);
        let mut fused_reading = SensorReading::new();
        assert!(!f
            .algorithm
            .get_fused_data(SensorType::GYROSCOPE, &mut fused_reading));
    }

    #[test]
    fn no_gyroscope_reading() {
        let mut f = fixture();
        f.fused_sensor
            .set_sensor_reading(SensorType::ACCELEROMETER, SensorReading::new(), true);
        f.fused_sensor
            .set_sensor_reading(SensorType::GYROSCOPE, SensorReading::new(), false);
        let mut fused_reading = SensorReading::new();
        assert!(!f
            .algorithm
            .get_fused_data(SensorType::GYROSCOPE, &mut fused_reading));
    }

    #[test]
    fn accelerometer_and_gyroscope_reading_all_zero() {
        let mut f = fixture();
        f.verify((0.0, 0.0, 0.0), (0.0, 0.0, 0.0), 1.0, (0.0, 0.0, 0.0));
    }

    #[test]
    fn gyroscope_z_reading_positive_values() {
        let mut f = fixture();
        let timestamps = [0.5, 1.0, 1.5, 2.0, 2.5];
        let alphas = [0.0, 90.0, 180.0, 270.0, 0.0];
        for (timestamp, alpha) in timestamps.into_iter().zip(alphas) {
            f.verify((0.0, 0.0, G), (0.0, 0.0, PI), timestamp, (alpha, 0.0, 0.0));
        }
    }

    #[test]
    fn gyroscope_z_reading_negative_values() {
        let mut f = fixture();
        let timestamps = [0.5, 1.0, 1.5, 2.0, 2.5];
        let alphas = [0.0, 270.0, 180.0, 90.0, 0.0];
        for (timestamp, alpha) in timestamps.into_iter().zip(alphas) {
            f.verify((0.0, 0.0, G), (0.0, 0.0, -PI), timestamp, (alpha, 0.0, 0.0));
        }
    }

    /// The device rotates around the x-axis in 360 degrees, a step of pi/6
    /// radians at a time. Then the same in the opposite direction.
    #[test]
    fn gyroscope_x_reading_non_zero_values() {
        let beta = [
            0.0,
            29.3999999999,
            58.212,
            86.4477599999,
            114.1188047999,
            141.2364287039,
            167.8117001299,
            -166.1445338726,
            -133.4216431952,
            -101.3532103313,
            -69.9261461246,
            -39.1276232022,
            -8.9450707381,
        ];
        let gamma = [
            0.0,
            -0.9,
            -2.4408457268,
            -4.1920288122,
            -5.6670339628,
            -6.4536932835,
            -6.3246194179,
            -5.2981270295,
            -3.6333187621,
            -1.7606523869,
            -0.1665936123,
            0.7367382598,
            0.7220034946,
        ];
        let timestamp_increment = 1.0 / 6.0;
        let angle_increment = timestamp_increment * PI;

        let mut f = fixture();
        let mut gyro_timestamp = 1.0 / 6.0;
        let mut angle = 0.0;
        let (mut accel_y, mut accel_z) = (0.0, 0.0);
        for i in 0..beta.len() {
            f.verify(
                (0.0, accel_y, accel_z),
                (PI, 0.0, 0.0),
                gyro_timestamp,
                (0.0, beta[i], gamma[i]),
            );
            gyro_timestamp += timestamp_increment;
            angle += angle_increment;
            accel_y = G * angle.sin();
            accel_z = G * angle.cos();
        }

        // The negative direction. The accelerometer moves the other way.
        f.algorithm.reset();
        let (mut accel_y, mut accel_z) = (0.0, 0.0);
        let mut gyro_timestamp = 1.0 / 6.0;
        let mut angle = 0.0;
        for i in 0..beta.len() {
            f.verify(
                (0.0, accel_y, accel_z),
                (-PI, 0.0, 0.0),
                gyro_timestamp,
                (0.0, -beta[i], -gamma[i]),
            );
            gyro_timestamp += timestamp_increment;
            angle += angle_increment;
            accel_y = -G * angle.sin();
            accel_z = G * angle.cos();
        }
    }

    /// The device rotates around the y-axis in 360 degrees, a step of pi/6
    /// radians at a time. Then the same in the opposite direction.
    #[test]
    fn gyroscope_y_reading_non_zero_values() {
        let beta = [
            0.0,
            -0.9,
            -2.4408457268,
            -4.1920288122,
            -5.6670339628,
            -6.4536932835,
            -6.3246194179,
            -5.2981270295,
            -3.6333187621,
            -1.7606523869,
            -0.1665936123,
            0.7367382598,
            0.7220034946,
        ];
        let gamma = [
            0.0,
            29.3999999999,
            58.212,
            86.4477599999,
            -65.8811952,
            -35.163571296,
            -5.06029987,
            24.4409061273,
            53.3520880047,
            81.6850462446,
            -70.5486546802,
            -39.7376815866,
            -9.5429279548,
        ];
        let timestamp_increment = 1.0 / 6.0;
        let angle_increment = timestamp_increment * PI;

        let mut f = fixture();
        let mut gyro_timestamp = 1.0 / 6.0;
        let mut angle = 0.0;
        let (mut accel_x, mut accel_z) = (0.0, 0.0);
        for i in 0..beta.len() {
            f.verify(
                (accel_x, 0.0, accel_z),
                (0.0, PI, 0.0),
                gyro_timestamp,
                (0.0, beta[i], gamma[i]),
            );
            gyro_timestamp += timestamp_increment;
            angle += angle_increment;
            accel_x = -G * angle.sin();
            accel_z = G * angle.cos();
        }

        // The negative direction. The accelerometer moves the other way.
        f.algorithm.reset();
        let (mut accel_x, mut accel_z) = (0.0, 0.0);
        let mut gyro_timestamp = 1.0 / 6.0;
        let mut angle = 0.0;
        for i in 0..beta.len() {
            f.verify(
                (accel_x, 0.0, accel_z),
                (0.0, -PI, 0.0),
                gyro_timestamp,
                (0.0, -beta[i], -gamma[i]),
            );
            gyro_timestamp += timestamp_increment;
            angle += angle_increment;
            accel_x = G * angle.sin();
            accel_z = G * angle.cos();
        }
    }

    /// The accelerometer z value does not change alpha.
    #[test]
    fn accelerometer_z_reading_change_not_affecting_alpha() {
        let mut f = fixture();
        let accel_z = [0.0, 1.0, 2.0, 3.0, 4.0];
        let timestamps = [0.5, 1.0, 1.5, 2.0, 2.5];
        let alphas = [0.0, 90.0, 180.0, 270.0, 0.0];
        for i in 0..timestamps.len() {
            f.verify(
                (0.0, 0.0, accel_z[i]),
                (0.0, 0.0, PI),
                timestamps[i],
                (alphas[i], 0.0, 0.0),
            );
        }
    }

    /// After `reset()`, the same readings with new timestamps give the same
    /// fused data as before, as long as the timestamp steps are the same.
    #[test]
    fn stop_sensor_should_clear_all_internal_statistical_data() {
        let mut f = fixture();
        let accel_1 = (1.0, 2.0, 3.0);
        let gyro_1 = (4.0, 5.0, 6.0);
        let expected_1 = (0.0, 0.48107023544, -0.9621404708);
        let accel_2 = (7.0, 8.0, 9.0);
        let gyro_2 = (10.0, 11.0, 12.0);
        let expected_2 = (327.5493541569, -157.1252846612, 75.6717457411);

        f.verify(accel_1, gyro_1, 1.0, expected_1);
        f.verify(accel_2, gyro_2, 2.0, expected_2);

        f.algorithm.reset();
        // After the sensor stops, all statistics are reset.
        f.verify(accel_1, gyro_1, 3.0, expected_1);
        f.verify(accel_2, gyro_2, 4.0, expected_2);
    }
}

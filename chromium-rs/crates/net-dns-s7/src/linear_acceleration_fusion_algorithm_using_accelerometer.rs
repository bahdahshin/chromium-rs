// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of
//! `services/device/generic_sensor/linear_acceleration_fusion_algorithm_using_accelerometer.{h,cc}`:
//! linear acceleration. A low-pass filter isolates gravity, which is subtracted
//! from the accelerometer data.

use std::collections::BTreeSet;
use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_device_s4::platform_sensor_fusion::{FusionAlgorithm, FusionSources};
use services_on_device_model_s1::sensor_reading::SensorReading;

use crate::fusion_sources_link::{source_reading, SourcesLink};

/// `device::LinearAccelerationFusionAlgorithmUsingAccelerometer`.
pub struct LinearAccelerationFusionAlgorithmUsingAccelerometer {
    base: PlatformSensorFusionAlgorithmBase,
    sources: SourcesLink,
    reading_updates_count: u64,
    /// The time constant for the low-pass filter.
    time_constant: f64,
    initial_timestamp: f64,
    gravity_x: f64,
    gravity_y: f64,
    gravity_z: f64,
}

impl LinearAccelerationFusionAlgorithmUsingAccelerometer {
    /// `LinearAccelerationFusionAlgorithmUsingAccelerometer()`.
    pub fn new() -> Self {
        let mut algorithm = Self {
            base: PlatformSensorFusionAlgorithmBase::new(
                SensorType::LINEAR_ACCELERATION,
                BTreeSet::from([SensorType::ACCELEROMETER]),
            ),
            sources: SourcesLink::default(),
            reading_updates_count: 0,
            time_constant: 0.0,
            initial_timestamp: 0.0,
            gravity_x: 0.0,
            gravity_y: 0.0,
            gravity_z: 0.0,
        };
        algorithm.reset();
        algorithm
    }
}

impl Default for LinearAccelerationFusionAlgorithmUsingAccelerometer {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformSensorFusionAlgorithm for LinearAccelerationFusionAlgorithmUsingAccelerometer {
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase {
        &mut self.base
    }

    /// `SetFrequency`: the time constant is bound to the requested rate. The
    /// C++ `DCHECK(frequency > 0)` is a debug assertion here.
    fn set_frequency(&mut self, frequency: f64) {
        debug_assert!(frequency > 0.0);
        // If the sensor can provide data at such rate, the low-pass filter
        // alpha is about 0.5, which smooths the data with little latency.
        self.time_constant = 1.0 / frequency;
    }

    /// `Reset`.
    fn reset(&mut self) {
        self.reading_updates_count = 0;
        self.time_constant = 0.0;
        self.initial_timestamp = 0.0;
        self.gravity_x = 0.0;
        self.gravity_y = 0.0;
        self.gravity_z = 0.0;
    }

    /// `GetFusedDataInternal`. Returns false for the first reading, which only
    /// sets the initial timestamp.
    fn get_fused_data_internal(
        &mut self,
        _which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        let sources = self.sources.sources();
        self.reading_updates_count += 1;
        let Some(reading) = source_reading(&*sources, SensorType::ACCELEROMETER) else {
            return false;
        };

        // First reading.
        if self.initial_timestamp == 0.0 {
            self.initial_timestamp = reading.timestamp();
            return false;
        }

        let delivery_rate =
            (reading.timestamp() - self.initial_timestamp) / self.reading_updates_count as f64;
        let alpha = self.time_constant / (self.time_constant + delivery_rate);
        let acc = reading.xyz();
        let acceleration_x = *acc.x.value();
        let acceleration_y = *acc.y.value();
        let acceleration_z = *acc.z.value();

        // Isolate gravity.
        self.gravity_x = alpha * self.gravity_x + (1.0 - alpha) * acceleration_x;
        self.gravity_y = alpha * self.gravity_y + (1.0 - alpha) * acceleration_y;
        self.gravity_z = alpha * self.gravity_z + (1.0 - alpha) * acceleration_z;

        // Get linear acceleration.
        let mut fused = fused_reading.xyz();
        fused.x.assign(acceleration_x - self.gravity_x);
        fused.y.assign(acceleration_y - self.gravity_y);
        fused.z.assign(acceleration_z - self.gravity_z);
        fused_reading.set_xyz(fused);
        true
    }
}

impl FusionAlgorithm for LinearAccelerationFusionAlgorithmUsingAccelerometer {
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

    struct Fixture {
        algorithm: LinearAccelerationFusionAlgorithmUsingAccelerometer,
        fused_sensor: Rc<FakeFusionSources>,
    }

    fn fixture() -> Fixture {
        let mut algorithm = LinearAccelerationFusionAlgorithmUsingAccelerometer::new();
        let fused_sensor = FakeFusionSources::new();
        attach(&mut algorithm, &fused_sensor);
        assert_eq!(1, algorithm.source_types().len());
        Fixture {
            algorithm,
            fused_sensor,
        }
    }

    impl Fixture {
        fn verify_no_fused_data_on_first_reading(
            &mut self,
            x: f64,
            y: f64,
            z: f64,
            timestamp: f64,
        ) {
            self.fused_sensor.set_sensor_reading(
                SensorType::ACCELEROMETER,
                accelerometer_reading(x, y, z, timestamp),
                true,
            );
            let mut fused_reading = SensorReading::new();
            assert!(!self
                .algorithm
                .get_fused_data(SensorType::ACCELEROMETER, &mut fused_reading));
        }

        fn verify_linear_acceleration(
            &mut self,
            x: f64,
            y: f64,
            z: f64,
            timestamp: f64,
            expected: (f64, f64, f64),
        ) {
            self.fused_sensor.set_sensor_reading(
                SensorType::ACCELEROMETER,
                accelerometer_reading(x, y, z, timestamp),
                true,
            );
            let mut fused_reading = SensorReading::new();
            assert!(self
                .algorithm
                .get_fused_data(SensorType::ACCELEROMETER, &mut fused_reading));
            let (fx, fy, fz) = xyz_of(&fused_reading);
            assert!(
                (expected.0 - fx).abs() < EPSILON,
                "x: {fx} vs {}",
                expected.0
            );
            assert!(
                (expected.1 - fy).abs() < EPSILON,
                "y: {fy} vs {}",
                expected.1
            );
            assert!(
                (expected.2 - fz).abs() < EPSILON,
                "z: {fz} vs {}",
                expected.2
            );
        }

        fn verify_linear_acceleration_when_accelerometer_reading_different_non_zero_xyz(
            &mut self,
            timestamp1: f64,
            timestamp2: f64,
            timestamp3: f64,
        ) {
            self.verify_no_fused_data_on_first_reading(1.0, 2.0, 3.0, timestamp1);
            self.verify_linear_acceleration(
                4.0,
                5.0,
                6.0,
                timestamp2,
                (0.6666666666, 0.8333333333, 1.0),
            );
            self.verify_linear_acceleration(
                7.0,
                8.0,
                9.0,
                timestamp3,
                (0.4782608695, 0.5, 0.5217391304),
            );
        }
    }

    #[test]
    fn no_accelerometer_reading() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.fused_sensor
            .set_sensor_reading(SensorType::ACCELEROMETER, SensorReading::new(), false);
        let mut fused_reading = SensorReading::new();
        assert!(!f
            .algorithm
            .get_fused_data(SensorType::ACCELEROMETER, &mut fused_reading));
    }

    #[test]
    fn no_fused_data_on_first_reading() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_no_fused_data_on_first_reading(1.0, 2.0, 3.0, 1.0);
    }

    #[test]
    fn accelerometer_reading_all_zero() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_no_fused_data_on_first_reading(0.0, 0.0, 0.0, 1.0);
        f.verify_linear_acceleration(0.0, 0.0, 0.0, 2.0, (0.0, 0.0, 0.0));
    }

    #[test]
    fn accelerometer_reading_non_zero_x() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_no_fused_data_on_first_reading(1.0, 0.0, 0.0, 1.0);
        f.verify_linear_acceleration(2.0, 0.0, 0.0, 2.0, (0.3333333333, 0.0, 0.0));
    }

    #[test]
    fn accelerometer_reading_non_zero_y() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_no_fused_data_on_first_reading(0.0, 1.0, 0.0, 1.0);
        f.verify_linear_acceleration(0.0, 2.0, 0.0, 2.0, (0.0, 0.3333333333, 0.0));
    }

    #[test]
    fn accelerometer_reading_non_zero_z() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_no_fused_data_on_first_reading(0.0, 0.0, 1.0, 1.0);
        f.verify_linear_acceleration(0.0, 0.0, 2.0, 2.0, (0.0, 0.0, 0.3333333333));
    }

    #[test]
    fn accelerometer_reading_same_non_zero_xyz() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_no_fused_data_on_first_reading(1.0, 1.0, 1.0, 1.0);
        f.verify_linear_acceleration(
            2.0,
            2.0,
            2.0,
            2.0,
            (0.3333333333, 0.3333333333, 0.3333333333),
        );
        f.verify_linear_acceleration(
            3.0,
            3.0,
            3.0,
            3.0,
            (0.1739130434, 0.1739130434, 0.1739130434),
        );
    }

    #[test]
    fn accelerometer_reading_different_non_zero_xyz() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_linear_acceleration_when_accelerometer_reading_different_non_zero_xyz(
            1.0, 2.0, 3.0,
        );
    }

    #[test]
    fn stop_sensor_should_clear_all_internal_statistical_data() {
        let mut f = fixture();
        f.algorithm.set_frequency(10.0);
        f.verify_linear_acceleration_when_accelerometer_reading_different_non_zero_xyz(
            1.0, 2.0, 3.0,
        );

        f.algorithm.reset();
        // After the sensor stops, all statistics are reset. The same readings
        // with different timestamps give the same fused data as before.
        f.algorithm.set_frequency(10.0);
        f.verify_linear_acceleration_when_accelerometer_reading_different_non_zero_xyz(
            4.0, 5.0, 6.0,
        );
    }
}

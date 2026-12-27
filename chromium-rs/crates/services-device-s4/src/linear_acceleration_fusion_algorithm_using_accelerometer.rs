// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/linear_acceleration_fusion_algorithm_using_accelerometer.{h,cc}`.
//!
//! Its fused sensor, the linear acceleration, is the accelerometer reading
//! without the gravity, which is estimated with a low-pass filter.

use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_on_device_model_s1::sensor_reading::SensorReading;

use crate::platform_sensor_fusion::{FusionAlgorithm, FusionSources};

/// `device::LinearAccelerationFusionAlgorithmUsingAccelerometer`.
pub struct LinearAccelerationFusionAlgorithmUsingAccelerometer {
    base: PlatformSensorFusionAlgorithmBase,
    /// `fusion_sensor_`: the source readings of the fused sensor.
    sources: Option<Weak<dyn FusionSources>>,
    reading_updates_count: u64,
    time_constant: f64,
    initial_timestamp: f64,
    gravity_x: f64,
    gravity_y: f64,
    gravity_z: f64,
}

impl LinearAccelerationFusionAlgorithmUsingAccelerometer {
    /// `LinearAccelerationFusionAlgorithmUsingAccelerometer()`: the fused type
    /// is the linear acceleration, and the source is the accelerometer.
    pub fn new() -> Self {
        let mut source_types = std::collections::BTreeSet::new();
        source_types.insert(SensorType::ACCELEROMETER);
        Self {
            base: PlatformSensorFusionAlgorithmBase::new(
                SensorType::LINEAR_ACCELERATION,
                source_types,
            ),
            sources: None,
            reading_updates_count: 0,
            time_constant: 0.0,
            initial_timestamp: 0.0,
            gravity_x: 0.0,
            gravity_y: 0.0,
            gravity_z: 0.0,
        }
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

    /// `GetFusedDataInternal`. The C++ does not check `which_sensor_changed`.
    fn get_fused_data_internal(
        &mut self,
        _which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        self.reading_updates_count += 1;
        let mut reading = SensorReading::new();
        let Some(sources) = self.sources.as_ref().and_then(Weak::upgrade) else {
            // DCHECK(fusion_sensor_) in the C++.
            debug_assert!(false, "the algorithm has no fused sensor");
            return false;
        };
        if !sources.get_source_reading(SensorType::ACCELEROMETER, &mut reading) {
            return false;
        }
        if self.initial_timestamp == 0.0 {
            self.initial_timestamp = reading.timestamp();
            return false;
        }

        let delivery_rate =
            (reading.timestamp() - self.initial_timestamp) / self.reading_updates_count as f64;
        let alpha = self.time_constant / (self.time_constant + delivery_rate);

        let acceleration = reading.xyz();
        let acceleration_x = *acceleration.x.value();
        let acceleration_y = *acceleration.y.value();
        let acceleration_z = *acceleration.z.value();

        self.gravity_x = alpha * self.gravity_x + (1.0 - alpha) * acceleration_x;
        self.gravity_y = alpha * self.gravity_y + (1.0 - alpha) * acceleration_y;
        self.gravity_z = alpha * self.gravity_z + (1.0 - alpha) * acceleration_z;

        // Only the values change: the timestamp of the fused reading stays.
        let mut fused = fused_reading.xyz();
        *fused.x.value_mut() = acceleration_x - self.gravity_x;
        *fused.y.value_mut() = acceleration_y - self.gravity_y;
        *fused.z.value_mut() = acceleration_z - self.gravity_z;
        fused_reading.set_xyz(fused);
        true
    }

    /// `SetFrequency(frequency)`.
    fn set_frequency(&mut self, frequency: f64) {
        debug_assert!(frequency > 0.0);
        self.time_constant = 1.0 / frequency;
    }

    /// `Reset()`.
    fn reset(&mut self) {
        self.reading_updates_count = 0;
        self.time_constant = 0.0;
        self.initial_timestamp = 0.0;
        self.gravity_x = 0.0;
        self.gravity_y = 0.0;
        self.gravity_z = 0.0;
    }
}

impl FusionAlgorithm for LinearAccelerationFusionAlgorithmUsingAccelerometer {
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources = Some(sources);
    }
}

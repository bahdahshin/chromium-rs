// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test support for the fusion algorithms: a fused sensor whose source readings
//! the test sets. The C++ `FakePlatformSensorFusion` does the same.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s4::platform_sensor_fusion::{FusionAlgorithm, FusionSources};
use services_on_device_model_s1::sensor_reading::SensorReading;

/// The source readings of a fused sensor. Each has a flag for whether the read
/// succeeds.
#[derive(Default)]
pub(crate) struct FakeFusionSources {
    readings: RefCell<Vec<(SensorType, SensorReading, bool)>>,
}

impl FakeFusionSources {
    /// A new fused sensor with no source readings.
    pub(crate) fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// `SetSensorReading(type, reading, success)`.
    pub(crate) fn set_sensor_reading(
        &self,
        sensor_type: SensorType,
        reading: SensorReading,
        success: bool,
    ) {
        let mut readings = self.readings.borrow_mut();
        readings.retain(|(stored, _, _)| *stored != sensor_type);
        readings.push((sensor_type, reading, success));
    }
}

impl FusionSources for FakeFusionSources {
    fn get_source_reading(&self, sensor_type: SensorType, result: &mut SensorReading) -> bool {
        let readings = self.readings.borrow();
        for (stored, reading, success) in readings.iter() {
            if *stored == sensor_type {
                if *success {
                    *result = *reading;
                }
                return *success;
            }
        }
        false
    }
}

/// An accelerometer reading with the given values and timestamp.
pub(crate) fn accelerometer_reading(x: f64, y: f64, z: f64, timestamp: f64) -> SensorReading {
    let mut reading = SensorReading::new();
    let mut xyz = reading.xyz();
    xyz.x.assign(x);
    xyz.y.assign(y);
    xyz.z.assign(z);
    xyz.timestamp.assign(timestamp);
    reading.set_xyz(xyz);
    reading
}

/// The values of a reading, in x, y and z.
pub(crate) fn xyz_of(reading: &SensorReading) -> (f64, f64, f64) {
    let xyz = reading.xyz();
    (*xyz.x.value(), *xyz.y.value(), *xyz.z.value())
}

/// Connects the algorithm to the fused sensor, as `set_fusion_sensor()` does.
pub(crate) fn attach(algorithm: &mut impl FusionAlgorithm, fused_sensor: &Rc<FakeFusionSources>) {
    let strong: Rc<dyn FusionSources> = fused_sensor.clone();
    let sources: Weak<dyn FusionSources> = Rc::downgrade(&strong);
    algorithm.attach_sources(sources);
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/generic_sensor/sensor_mojom_traits.{h,cc}`.
//!
//! `StructTraits<device::mojom::SensorConfigurationDataView,
//! device::PlatformSensorConfiguration>` and
//! `StructTraits<device::mojom::SensorReadingRawDataView, device::SensorReading>`.

use chromium_mojom::services::device::public::mojom::sensor::{
    SensorConfiguration, SensorReadingRaw,
};
use services_device_s1::platform_sensor_configuration::PlatformSensorConfiguration;
use services_on_device_model_s1::sensor_reading::{
    SensorReading, SensorReadingField, SensorReadingQuat,
};

/// The largest frequency that any sensor supports (sensor_traits.h).
const MAX_ALLOWED_FREQUENCY: f64 = 60.0;

/// The traits of the two generic sensor structs.
pub struct SensorMojomTraits;

impl SensorMojomTraits {
    /// `StructTraits<SensorConfigurationDataView, PlatformSensorConfiguration>::
    /// frequency`.
    pub fn configuration_frequency(input: &PlatformSensorConfiguration) -> f64 {
        input.frequency()
    }

    /// `StructTraits<SensorConfigurationDataView, PlatformSensorConfiguration>::
    /// Read`. Returns `None` for a frequency that is above 60 Hz or not above
    /// zero, which makes the C++ reject the message. A NaN frequency passes the
    /// check, as in the C++.
    pub fn read_configuration(data: &SensorConfiguration) -> Option<PlatformSensorConfiguration> {
        if data.frequency > MAX_ALLOWED_FREQUENCY || data.frequency <= 0.0 {
            return None;
        }
        Some(PlatformSensorConfiguration::new(data.frequency))
    }

    /// `StructTraits<SensorReadingRawDataView, SensorReading>::timestamp`.
    pub fn reading_timestamp(reading: &SensorReading) -> f64 {
        reading.timestamp()
    }

    /// `StructTraits<SensorReadingRawDataView, SensorReading>::values`: the four
    /// raw values.
    pub fn reading_values(reading: &SensorReading) -> [f64; 4] {
        let raw = reading.raw();
        [
            *raw.values[0].value(),
            *raw.values[1].value(),
            *raw.values[2].value(),
            *raw.values[3].value(),
        ]
    }

    /// `StructTraits<SensorReadingRawDataView, SensorReading>::Read`. Returns
    /// `None` when the timestamp is not finite or is negative.
    pub fn read_reading(data: &SensorReadingRaw) -> Option<SensorReading> {
        if !data.timestamp.is_finite() || data.timestamp < 0.0 {
            return None;
        }
        let mut out = SensorReading::new();
        // The raw timestamp and the four raw values, in the layout of the
        // quaternion view: `set_quat` writes the timestamp and values 0 to 3.
        out.set_quat(SensorReadingQuat {
            timestamp: SensorReadingField::new(data.timestamp),
            x: SensorReadingField::new(data.values[0]),
            y: SensorReadingField::new(data.values[1]),
            z: SensorReadingField::new(data.values[2]),
            w: SensorReadingField::new(data.values[3]),
        });
        Some(out)
    }
}

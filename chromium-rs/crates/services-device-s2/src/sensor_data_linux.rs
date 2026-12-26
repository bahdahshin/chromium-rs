// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/linux/sensor_data_linux.h` and
//! `sensor_data_linux.cc`: the sysfs (IIO) file names, scalings and default
//! frequency of each sensor type on Linux.

use std::path::PathBuf;
use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::sensor::{ReportingMode, SensorType};
use services_device_s1::platform_sensor_configuration::PlatformSensorConfiguration;
use services_on_device_model_s1::generic_sensor_consts::MICROTESLA_IN_GAUSS;
use services_on_device_model_s1::sensor_reading::SensorReading;

use crate::sensor_traits::get_sensor_default_frequency;

/// `SensorPathsLinux::ReaderFunctor`: applies the scaling and offset of the
/// device to a raw reading.
pub type ReaderFunctor = Rc<dyn Fn(f64, f64, &mut SensorReading)>;

/// `SensorPathsLinux`: how to find and read a sensor.
#[derive(Clone, Default)]
pub struct SensorPathsLinux {
    /// The sensor file names to search for. Different sensors might have up
    /// to 3 different name lists. One file must be found from each list.
    pub sensor_file_names: Vec<Vec<String>>,
    /// The scaling file to find.
    pub sensor_scale_name: String,
    /// The frequency file to find.
    pub sensor_frequency_file_name: String,
    /// The offset file to find.
    pub sensor_offset_file_name: String,
    /// Applies the scalings to the raw sensor data.
    pub apply_scaling_func: Option<ReaderFunctor>,
    /// The sensor type.
    pub type_: SensorType,
    /// The default configuration of the sensor.
    pub default_configuration: PlatformSensorConfiguration,
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_string()).collect()
}

fn init_ambient_light_sensor_data(data: &mut SensorPathsLinux) {
    data.sensor_file_names.push(names(&[
        "in_illuminance0_input",
        "in_illuminance_input",
        "in_illuminance0_raw",
        "in_illuminance_raw",
        "in_intensity_both_raw",
    ]));
    data.sensor_frequency_file_name = "in_intensity_sampling_frequency".to_string();
    data.sensor_scale_name = "in_intensity_scale".to_string();
    data.apply_scaling_func = Some(Rc::new(|scaling_value, offset, reading| {
        let mut als = reading.als();
        let value = *als.value.value();
        als.value.assign(scaling_value * (value + offset));
        reading.set_als(als);
    }));
    data.default_configuration =
        PlatformSensorConfiguration::new(get_sensor_default_frequency(SensorType::AMBIENT_LIGHT));
}

fn init_accelerometer_sensor_data(data: &mut SensorPathsLinux) {
    data.sensor_file_names
        .push(names(&["in_accel_x_base_raw", "in_accel_x_raw"]));
    data.sensor_file_names
        .push(names(&["in_accel_y_base_raw", "in_accel_y_raw"]));
    data.sensor_file_names
        .push(names(&["in_accel_z_base_raw", "in_accel_z_raw"]));
    data.sensor_scale_name = "in_accel_scale".to_string();
    data.sensor_offset_file_name = "in_accel_offset".to_string();
    data.sensor_frequency_file_name = "in_accel_sampling_frequency".to_string();
    data.apply_scaling_func = Some(Rc::new(|scaling_value, offset, reading| {
        // Adapt Linux reading values to generic sensor api specs.
        let mut xyz = reading.xyz();
        let x = *xyz.x.value();
        let y = *xyz.y.value();
        let z = *xyz.z.value();
        xyz.x.assign(-scaling_value * (x + offset));
        xyz.y.assign(-scaling_value * (y + offset));
        xyz.z.assign(-scaling_value * (z + offset));
        reading.set_xyz(xyz);
    }));
    data.default_configuration =
        PlatformSensorConfiguration::new(get_sensor_default_frequency(SensorType::ACCELEROMETER));
}

fn init_gyroscope_sensor_data(data: &mut SensorPathsLinux) {
    data.sensor_file_names
        .push(names(&["in_anglvel_x_base_raw", "in_anglvel_x_raw"]));
    data.sensor_file_names
        .push(names(&["in_anglvel_y_base_raw", "in_anglvel_y_raw"]));
    data.sensor_file_names
        .push(names(&["in_anglvel_z_base_raw", "in_anglvel_z_raw"]));
    data.sensor_scale_name = "in_anglvel_scale".to_string();
    data.sensor_offset_file_name = "in_anglvel_offset".to_string();
    data.sensor_frequency_file_name = "in_anglvel_sampling_frequency".to_string();
    data.apply_scaling_func = Some(Rc::new(|scaling_value, offset, reading| {
        let mut xyz = reading.xyz();
        let x = *xyz.x.value();
        let y = *xyz.y.value();
        let z = *xyz.z.value();
        xyz.x.assign(scaling_value * (x + offset));
        xyz.y.assign(scaling_value * (y + offset));
        xyz.z.assign(scaling_value * (z + offset));
        reading.set_xyz(xyz);
    }));
    data.default_configuration =
        PlatformSensorConfiguration::new(get_sensor_default_frequency(SensorType::GYROSCOPE));
}

fn init_magnetometer_sensor_data(data: &mut SensorPathsLinux) {
    data.sensor_file_names.push(names(&["in_magn_x_raw"]));
    data.sensor_file_names.push(names(&["in_magn_y_raw"]));
    data.sensor_file_names.push(names(&["in_magn_z_raw"]));
    data.sensor_scale_name = "in_magn_scale".to_string();
    data.sensor_offset_file_name = "in_magn_offset".to_string();
    data.sensor_frequency_file_name = "in_magn_sampling_frequency".to_string();
    data.apply_scaling_func = Some(Rc::new(|scaling_value, offset, reading| {
        let scaling = scaling_value * MICROTESLA_IN_GAUSS;
        let mut xyz = reading.xyz();
        let x = *xyz.x.value();
        let y = *xyz.y.value();
        let z = *xyz.z.value();
        xyz.x.assign(scaling * (x + offset));
        xyz.y.assign(scaling * (y + offset));
        xyz.z.assign(scaling * (z + offset));
        reading.set_xyz(xyz);
    }));
    data.default_configuration =
        PlatformSensorConfiguration::new(get_sensor_default_frequency(SensorType::MAGNETOMETER));
}

/// `InitSensorData()`. Appends the paths of `type` to `data`. Returns false
/// for a sensor type that Linux does not provide. Only the four types with
/// data are handled, and the rest return false.
pub fn init_sensor_data(sensor_type: SensorType, data: &mut SensorPathsLinux) -> bool {
    data.type_ = sensor_type;
    match sensor_type {
        SensorType::AMBIENT_LIGHT => init_ambient_light_sensor_data(data),
        SensorType::ACCELEROMETER => init_accelerometer_sensor_data(data),
        SensorType::GYROSCOPE => init_gyroscope_sensor_data(data),
        SensorType::MAGNETOMETER => init_magnetometer_sensor_data(data),
        _ => return false,
    }
    true
}

/// `SensorInfoLinux`: a sensor device that was found.
#[derive(Clone)]
pub struct SensorInfoLinux {
    /// The current sensor device node.
    pub device_node: String,
    /// The frequency of the sensor.
    pub device_frequency: f64,
    /// The scaling value to apply to the raw data.
    pub device_scaling_value: f64,
    /// The offset value to apply to the raw data.
    pub device_offset_value: f64,
    /// The reporting mode of the sensor, from `SensorDataLinux`.
    pub reporting_mode: ReportingMode,
    /// Converts the raw data.
    pub apply_scaling_func: Option<ReaderFunctor>,
    /// The sensor files in sysfs, used to poll the data.
    pub device_reading_files: Vec<PathBuf>,
}

impl SensorInfoLinux {
    /// The `SensorInfoLinux` constructor.
    pub fn new(
        sensor_device_node: &str,
        sensor_device_frequency: f64,
        sensor_device_scaling_value: f64,
        sensor_device_offset_value: f64,
        mode: ReportingMode,
        scaling_func: Option<ReaderFunctor>,
        device_reading_files: Vec<PathBuf>,
    ) -> Self {
        Self {
            device_node: sensor_device_node.to_string(),
            device_frequency: sensor_device_frequency,
            device_scaling_value: sensor_device_scaling_value,
            device_offset_value: sensor_device_offset_value,
            reporting_mode: mode,
            apply_scaling_func: scaling_func,
            device_reading_files,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_types_return_false_and_set_the_type() {
        let mut data = SensorPathsLinux::default();
        assert!(!init_sensor_data(SensorType::GRAVITY, &mut data));
        assert_eq!(data.type_, SensorType::GRAVITY);
        assert!(data.sensor_file_names.is_empty());
        assert!(data.apply_scaling_func.is_none());
    }

    #[test]
    fn ambient_light_paths_and_default_frequency() {
        let mut data = SensorPathsLinux::default();
        assert!(init_sensor_data(SensorType::AMBIENT_LIGHT, &mut data));
        assert_eq!(data.sensor_file_names.len(), 1);
        assert_eq!(data.sensor_file_names.first().map(Vec::len), Some(5));
        assert_eq!(data.sensor_scale_name, "in_intensity_scale");
        assert_eq!(
            data.sensor_frequency_file_name,
            "in_intensity_sampling_frequency"
        );
        assert_eq!(data.default_configuration.frequency(), 5.0);
    }

    #[test]
    fn accelerometer_negates_and_applies_offset() {
        let mut data = SensorPathsLinux::default();
        assert!(init_sensor_data(SensorType::ACCELEROMETER, &mut data));
        assert_eq!(data.sensor_file_names.len(), 3);
        assert_eq!(data.sensor_offset_file_name, "in_accel_offset");
        let mut reading = SensorReading::new();
        let mut xyz = reading.xyz();
        xyz.x.assign(1.0);
        xyz.y.assign(2.0);
        xyz.z.assign(3.0);
        reading.set_xyz(xyz);
        let scaling = data.apply_scaling_func.clone();
        if let Some(scaling) = scaling {
            scaling(2.0, 1.0, &mut reading);
        }
        let out = reading.xyz();
        assert_eq!(*out.x.value(), -4.0);
        assert_eq!(*out.y.value(), -6.0);
        assert_eq!(*out.z.value(), -8.0);
        assert_eq!(data.default_configuration.frequency(), 10.0);
    }

    #[test]
    fn magnetometer_uses_microtesla_in_gauss() {
        let mut data = SensorPathsLinux::default();
        assert!(init_sensor_data(SensorType::MAGNETOMETER, &mut data));
        let mut reading = SensorReading::new();
        let mut xyz = reading.xyz();
        xyz.x.assign(1.0);
        reading.set_xyz(xyz);
        if let Some(scaling) = data.apply_scaling_func.clone() {
            scaling(0.5, 0.0, &mut reading);
        }
        assert_eq!(*reading.xyz().x.value(), 50.0);
    }

    #[test]
    fn info_keeps_its_fields() {
        let info = SensorInfoLinux::new(
            "/dev/iio:device0",
            10.0,
            1.0,
            0.0,
            ReportingMode::CONTINUOUS,
            None,
            vec![PathBuf::from("/sys/x")],
        );
        assert_eq!(info.device_node, "/dev/iio:device0");
        assert_eq!(info.device_reading_files.len(), 1);
        assert_eq!(info.reporting_mode, ReportingMode::CONTINUOUS);
    }
}

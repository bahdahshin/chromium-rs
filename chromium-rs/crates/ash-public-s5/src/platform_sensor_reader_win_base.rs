// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/device/generic_sensor/platform_sensor_reader_win_base.h`: the
//! interface of the platform sensor readers.
//!
//! The C++ `std::unique_ptr` with an `OnTaskRunnerDeleter` is a `Box` here:
//! the deleter is not modelled, since the reader is dropped on the thread that
//! drops it.

use std::rc::Weak;

use chromium_base::time::TimeDelta;
use services_device_s1::platform_sensor_configuration::PlatformSensorConfiguration;
use services_on_device_model_s1::sensor_reading::SensorReading;

/// `device::PlatformSensorReaderWinBase::Client`.
pub trait PlatformSensorReaderClient {
    /// A reading was updated.
    fn on_reading_updated(&self, reading: &SensorReading);

    /// The sensor failed.
    fn on_sensor_error(&self);
}

/// `device::PlatformSensorReaderWinBase`. The methods are thread safe in the
/// C++, so the trait is `Send`.
pub trait PlatformSensorReaderWinBase: Send {
    /// Sets the client that gets the notifications. Only one client at a time;
    /// `None` removes it.
    fn set_client(&self, client: Option<Weak<dyn PlatformSensorReaderClient>>);

    /// The minimal reporting interval of the sensor.
    fn get_minimal_reporting_interval(&self) -> TimeDelta;

    /// Starts the sensor. `false` means the sensor definitely could not be
    /// started. `true` means no failure was seen synchronously; a later failure
    /// is reported with [`PlatformSensorReaderClient::on_sensor_error`].
    fn start_sensor(&self, configuration: &PlatformSensorConfiguration) -> bool;

    /// Stops the sensor.
    fn stop_sensor(&self);
}

/// `device::ScopedPlatformSensorReaderWinBase`.
pub type ScopedPlatformSensorReaderWinBase = Box<dyn PlatformSensorReaderWinBase>;

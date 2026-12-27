// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `services/device/generic_sensor/platform_sensor.h` and
//! `platform_sensor_provider.h` that `PlatformSensorFusion` uses.
//!
//! Neither header has a crate of its own. The C++ `PlatformSensor` is a base
//! class with virtual methods and with the state that the base keeps. In Rust
//! these are two traits:
//!
//! - [`PlatformSensorImpl`]: the virtual methods that a subclass overrides,
//!   such as `StartSensor`, `GetReportingMode` and `IsSignificantlyDifferent`.
//! - [`PlatformSensorBase`]: the base-class behaviour, which is clients,
//!   listening configurations, the latest readings and notifications. It takes
//!   the subclass as `owner`, so that the base can call the virtual methods.
//!
//! [`PlatformSensor`] is an object that is both: its [`PlatformSensor::base`]
//! is the base-class part, and it implements [`PlatformSensorImpl`] itself.

use std::rc::{Rc, Weak};

use chromium_mojom::services::device::public::mojom::sensor::{ReportingMode, SensorType};
use services_device_s1::platform_sensor_configuration::PlatformSensorConfiguration;
use services_on_device_model_s1::sensor_reading::SensorReading;

/// `PlatformSensor::Client`, held by a sensor with a weak pointer, as the C++
/// holds clients with a raw pointer and an observer list.
pub trait PlatformSensorClient {
    /// `OnSensorReadingChanged(type)`.
    fn on_sensor_reading_changed(&self, sensor_type: SensorType);

    /// `OnSensorReadingUpdated(reading, type)`.
    fn on_sensor_reading_updated(&self, reading: &SensorReading, sensor_type: SensorType);

    /// `OnSensorError()`.
    fn on_sensor_error(&self);

    /// `IsSuspended()`.
    fn is_suspended(&self) -> bool;
}

/// A client of a sensor. Two references to the same client compare equal with
/// [`Weak::ptr_eq`], as two pointers to the same C++ client do.
pub type ClientRef = Weak<dyn PlatformSensorClient>;

/// The virtual methods of `PlatformSensor` that a subclass overrides.
pub trait PlatformSensorImpl {
    /// `GetReportingMode()`.
    fn reporting_mode(&self) -> ReportingMode;

    /// `IsVirtual()`.
    fn is_virtual(&self) -> bool;

    /// `GetDefaultConfiguration()`.
    fn default_configuration(&self) -> PlatformSensorConfiguration;

    /// `CheckSensorConfiguration(configuration)`.
    fn check_sensor_configuration(&self, configuration: &PlatformSensorConfiguration) -> bool;

    /// `GetMaximumSupportedFrequency()`.
    fn maximum_supported_frequency(&self) -> f64;

    /// `GetMinimumSupportedFrequency()`.
    fn minimum_supported_frequency(&self) -> f64;

    /// `StartSensor(configuration)`.
    fn start_sensor(&self, configuration: &PlatformSensorConfiguration) -> bool;

    /// `StopSensor()`.
    fn stop_sensor(&self);

    /// `IsSignificantlyDifferent(reading1, reading2, sensor_type)`.
    fn is_significantly_different(
        &self,
        reading1: &SensorReading,
        reading2: &SensorReading,
        sensor_type: SensorType,
    ) -> bool;
}

/// The base-class part of `PlatformSensor`. Each call takes the subclass as
/// `owner`, which is where the C++ base calls its virtual methods.
pub trait PlatformSensorBase {
    /// `GetType()`.
    fn sensor_type(&self) -> SensorType;

    /// `StartListening(client, config)`.
    fn start_listening(
        &self,
        owner: &dyn PlatformSensorImpl,
        client: &ClientRef,
        configuration: &PlatformSensorConfiguration,
    ) -> bool;

    /// `StopListening(client, config)`: removes one configuration of a client.
    fn stop_listening_with_configuration(
        &self,
        owner: &dyn PlatformSensorImpl,
        client: &ClientRef,
        configuration: &PlatformSensorConfiguration,
    ) -> bool;

    /// `StopListening(client)`: removes all configurations of a client.
    fn stop_listening(&self, owner: &dyn PlatformSensorImpl, client: &ClientRef) -> bool;

    /// `AddClient(client)`.
    fn add_client(&self, client: ClientRef);

    /// `RemoveClient(client)`: removes the client and stops its listening.
    fn remove_client(&self, owner: &dyn PlatformSensorImpl, client: &ClientRef);

    /// `GetLatestReading(result)`: the last rounded reading that was written
    /// to the shared buffer.
    fn get_latest_reading(&self, result: &mut SensorReading) -> bool;

    /// `GetLatestRawReading(result)`.
    fn get_latest_raw_reading(&self, result: &mut SensorReading) -> bool;

    /// `PostNewReading(reading)`: notifies the clients of a reading that was
    /// produced by the subclass.
    fn post_new_reading(&self, owner: &dyn PlatformSensorImpl, reading: &SensorReading);

    /// `UpdateSharedBufferAndNotifyClients(reading)`.
    fn update_shared_buffer_and_notify_clients(
        &self,
        owner: &dyn PlatformSensorImpl,
        reading: &SensorReading,
    );

    /// `NotifySensorError()`.
    fn notify_sensor_error(&self);

    /// `IsSuspended()` of the base: true when every client is suspended.
    fn all_clients_suspended(&self) -> bool;
}

/// `device::PlatformSensor`: a sensor is its subclass, which is the
/// [`PlatformSensorImpl`], and the base-class part.
pub trait PlatformSensor: PlatformSensorImpl {
    /// The base-class part of the sensor.
    fn base(&self) -> &dyn PlatformSensorBase;
}

/// `PlatformSensorProvider::CreateSensorCallback`.
pub type CreateSensorCallback = Box<dyn FnOnce(Option<Rc<dyn PlatformSensor>>)>;

/// The calls of `PlatformSensorProvider` that `PlatformSensorFusion` makes.
pub trait PlatformSensorProvider {
    /// `GetSensor(type)`: the sensor of this type, when it already exists.
    fn get_sensor(&self, sensor_type: SensorType) -> Option<Rc<dyn PlatformSensor>>;

    /// `CreateSensor(type, callback)`. The callback is called once, with the
    /// new sensor or with `None`. It may be called later.
    fn create_sensor(&self, sensor_type: SensorType, callback: CreateSensorCallback);

    /// `GetSensorReadingSharedBufferForType(type)`, for the base-class part of
    /// a fused sensor. `None` when the provider has no buffer for the type.
    fn new_fused_base(&self, sensor_type: SensorType) -> Option<Rc<dyn PlatformSensorBase>>;
}

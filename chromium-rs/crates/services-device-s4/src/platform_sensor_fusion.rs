// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/platform_sensor_fusion.{h,cc}`.
//!
//! `PlatformSensor` and `PlatformSensorProvider` are the traits of
//! [`crate::platform_sensor`]. The base-class part of the fused sensor is a
//! [`PlatformSensorBase`], which the caller supplies.

use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_mojom::services::device::public::mojom::sensor::{ReportingMode, SensorType};
use services_device_s1::platform_sensor_configuration::PlatformSensorConfiguration;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusion as FusionSensorMarker, PlatformSensorFusionAlgorithm,
};
use services_on_device_model_s1::sensor_reading::{
    SensorReading, SensorReadingField, SensorReadingXYZ,
};

use crate::platform_sensor::{
    ClientRef, CreateSensorCallback, PlatformSensor, PlatformSensorBase, PlatformSensorClient,
    PlatformSensorImpl, PlatformSensorProvider,
};

/// The calls of the fused sensor that its algorithm makes:
/// `fusion_sensor_->GetSourceReading(type, &reading)`.
pub trait FusionSources {
    /// `GetSourceReading(type, result)`.
    fn get_source_reading(&self, sensor_type: SensorType, result: &mut SensorReading) -> bool;
}

/// A `PlatformSensorFusionAlgorithm` that reads its source sensors through
/// the fused sensor. In C++ the algorithm keeps a pointer to the fused sensor,
/// which is set by `set_fusion_sensor()`. The Rust trait of the algorithm has
/// no such parameter, so the fused sensor gives it the [`FusionSources`] here.
pub trait FusionAlgorithm: PlatformSensorFusionAlgorithm {
    /// Gives the algorithm the source readings of its fused sensor.
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>);
}

/// `base::TimeTicks::Now() - base::TimeTicks()` in seconds. The C++ measures
/// from the platform's tick origin. This port measures from the first call in
/// the process, which is the same kind of clock: monotonic and in seconds.
fn ticks_now_seconds() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// A reading with only the timestamp set, as `SensorReading reading;` followed
/// by `reading.raw.timestamp = ...` in the C++.
fn reading_with_timestamp(timestamp: f64) -> SensorReading {
    let mut reading = SensorReading::new();
    reading.set_xyz(SensorReadingXYZ {
        timestamp: SensorReadingField::new(timestamp),
        ..SensorReadingXYZ::default()
    });
    reading
}

/// `PlatformSensorFusion::Factory`: fetches the sources of a fused sensor,
/// creates the missing ones, and then creates the fused sensor.
struct Factory {
    fusion_algorithm: RefCell<Option<Box<dyn FusionAlgorithm>>>,
    result_callback: RefCell<Option<CreateSensorCallback>>,
    provider: Weak<dyn PlatformSensorProvider>,
    sources_map: RefCell<BTreeMap<SensorType, Rc<dyn PlatformSensor>>>,
}

impl Factory {
    /// `CreateSensorFusion`.
    fn create_sensor_fusion(
        fusion_algorithm: Box<dyn FusionAlgorithm>,
        callback: CreateSensorCallback,
        provider: Weak<dyn PlatformSensorProvider>,
    ) {
        debug_assert!(!fusion_algorithm.source_types().is_empty());
        let factory = Rc::new(Factory {
            fusion_algorithm: RefCell::new(Some(fusion_algorithm)),
            result_callback: RefCell::new(Some(callback)),
            provider,
            sources_map: RefCell::new(BTreeMap::new()),
        });
        factory.fetch_sources();
    }

    fn take_callback(&self) -> Option<CreateSensorCallback> {
        self.result_callback.borrow_mut().take()
    }

    /// `FetchSources`.
    fn fetch_sources(self: &Rc<Self>) {
        let Some(provider) = self.provider.upgrade() else {
            if let Some(callback) = self.take_callback() {
                callback(None);
            }
            return;
        };
        // The types are copied first: the sources may be created while the
        // loop runs, and the algorithm is taken when the fused sensor is made.
        let types: Vec<SensorType> = match self.fusion_algorithm.borrow().as_ref() {
            Some(algorithm) => algorithm.source_types().iter().copied().collect(),
            None => return,
        };
        for sensor_type in types {
            if let Some(sensor) = provider.get_sensor(sensor_type) {
                self.sensor_created(Some(sensor));
            } else {
                let factory = Rc::clone(self);
                provider.create_sensor(
                    sensor_type,
                    Box::new(move |sensor| factory.sensor_created(sensor)),
                );
            }
        }
    }

    /// `SensorCreated`.
    fn sensor_created(self: &Rc<Self>, sensor: Option<Rc<dyn PlatformSensor>>) {
        if self.result_callback.borrow().is_none() {
            return;
        }
        let provider = self.provider.upgrade();
        let (Some(sensor), Some(_provider)) = (sensor, provider) else {
            if let Some(callback) = self.take_callback() {
                callback(None);
            }
            return;
        };
        let sensor_type = sensor.base().sensor_type();
        self.sources_map.borrow_mut().insert(sensor_type, sensor);

        let all_sources_created = match self.fusion_algorithm.borrow().as_ref() {
            Some(algorithm) => self.sources_map.borrow().len() == algorithm.source_types().len(),
            None => false,
        };
        if !all_sources_created {
            return;
        }
        let (Some(algorithm), Some(provider)) = (
            self.fusion_algorithm.borrow_mut().take(),
            self.provider.upgrade(),
        ) else {
            return;
        };
        let fused_type = algorithm.fused_type();
        // CHECK(reading_buffer)
        let Some(base) = provider.new_fused_base(fused_type) else {
            panic!("no reading buffer for the fused sensor type");
        };
        let sources = std::mem::take(&mut *self.sources_map.borrow_mut());
        let fusion = PlatformSensorFusion::build(base, algorithm, sources);
        if let Some(callback) = self.take_callback() {
            callback(Some(fusion));
        }
    }
}

/// `device::PlatformSensorFusion`: a sensor that is computed from one or more
/// source sensors.
pub struct PlatformSensorFusion {
    /// The base-class part of the sensor, which keeps the clients and the
    /// readings.
    base: Rc<dyn PlatformSensorBase>,
    /// `fusion_algorithm_`. It is changed when readings come in, so it is in a
    /// `RefCell`.
    fusion_algorithm: RefCell<Box<dyn FusionAlgorithm>>,
    /// `source_sensors_`, in the order of the sensor types.
    source_sensors: BTreeMap<SensorType, Rc<dyn PlatformSensor>>,
    /// `reporting_mode_`.
    reporting_mode: ReportingMode,
    /// The fused sensor is a client of its sources, as `this` in the C++.
    self_client: ClientRef,
}

impl PlatformSensorFusion {
    /// `PlatformSensorFusion::Create`: creates the sources that do not exist
    /// yet, then calls `callback` with the fused sensor, or with `None`.
    /// `provider` is held weakly, as the C++ `WeakPtr`.
    pub fn create(
        provider: Weak<dyn PlatformSensorProvider>,
        fusion_algorithm: Box<dyn FusionAlgorithm>,
        callback: CreateSensorCallback,
    ) {
        Factory::create_sensor_fusion(fusion_algorithm, callback, provider);
    }

    /// The private constructor: the fused sensor is a client of each source,
    /// and the algorithm is given the fused sensor.
    fn build(
        base: Rc<dyn PlatformSensorBase>,
        mut fusion_algorithm: Box<dyn FusionAlgorithm>,
        sources: BTreeMap<SensorType, Rc<dyn PlatformSensor>>,
    ) -> Rc<dyn PlatformSensor> {
        let fused = Rc::new_cyclic(|weak: &Weak<PlatformSensorFusion>| {
            let self_client: ClientRef = weak.clone();
            let reporting_mode = if sources
                .values()
                .any(|source| source.reporting_mode() == ReportingMode::ON_CHANGE)
            {
                ReportingMode::ON_CHANGE
            } else {
                ReportingMode::CONTINUOUS
            };
            let fusion_sensor: Weak<dyn FusionSensorMarker> = weak.clone();
            fusion_algorithm.set_fusion_sensor(Some(fusion_sensor));
            let sources_weak: Weak<dyn FusionSources> = weak.clone();
            fusion_algorithm.attach_sources(sources_weak);
            for source in sources.values() {
                source.base().add_client(self_client.clone());
            }
            PlatformSensorFusion {
                base,
                fusion_algorithm: RefCell::new(fusion_algorithm),
                source_sensors: sources,
                reporting_mode,
                self_client,
            }
        });
        fused
    }

    /// `fusion_algorithm()`.
    pub fn fusion_algorithm(&self) -> Ref<'_, Box<dyn FusionAlgorithm>> {
        self.fusion_algorithm.borrow()
    }

    /// The base-class part of the sensor. The base is called with `self` as
    /// the owner, which is where the C++ base calls the virtual methods.
    pub fn base(&self) -> &dyn PlatformSensorBase {
        &*self.base
    }

    /// `StartSensor(configuration)`, without the `StopSensor()` that the C++
    /// does first. The base calls it with the owner.
    fn start_sensor_impl(&self, configuration: &PlatformSensorConfiguration) -> bool {
        self.stop_sensor_impl();
        for source in self.source_sensors.values() {
            let frequency = configuration
                .frequency()
                .min(source.maximum_supported_frequency());
            let source_configuration = PlatformSensorConfiguration::new(frequency);
            let owner: &dyn PlatformSensorImpl = &**source;
            if !source
                .base()
                .start_listening(owner, &self.self_client, &source_configuration)
            {
                self.stop_sensor_impl();
                return false;
            }
        }
        self.fusion_algorithm
            .borrow_mut()
            .set_frequency(configuration.frequency());
        true
    }

    /// `StopSensor()`.
    fn stop_sensor_impl(&self) {
        for source in self.source_sensors.values() {
            let owner: &dyn PlatformSensorImpl = &**source;
            source.base().stop_listening(owner, &self.self_client);
        }
        self.fusion_algorithm.borrow_mut().reset();
    }

    /// `GetSourceReading(type, result)`.
    pub fn get_source_reading(&self, sensor_type: SensorType, result: &mut SensorReading) -> bool {
        match self.source_sensors.get(&sensor_type) {
            Some(source) => source.base().get_latest_raw_reading(result),
            None => {
                // NOTREACHED() in the C++.
                debug_assert!(false, "source sensor {sensor_type:?} is not a source");
                false
            }
        }
    }
}

impl Drop for PlatformSensorFusion {
    /// `~PlatformSensorFusion()`: removes the fused sensor from its sources.
    fn drop(&mut self) {
        for source in self.source_sensors.values() {
            let owner: &dyn PlatformSensorImpl = &**source;
            source.base().remove_client(owner, &self.self_client);
        }
    }
}

impl FusionSources for PlatformSensorFusion {
    fn get_source_reading(&self, sensor_type: SensorType, result: &mut SensorReading) -> bool {
        PlatformSensorFusion::get_source_reading(self, sensor_type, result)
    }
}

impl PlatformSensorImpl for PlatformSensorFusion {
    /// `GetReportingMode()`.
    fn reporting_mode(&self) -> ReportingMode {
        self.reporting_mode
    }

    /// `IsVirtual()`: true when there is a source and all sources are virtual.
    fn is_virtual(&self) -> bool {
        !self.source_sensors.is_empty()
            && self
                .source_sensors
                .values()
                .all(|source| source.is_virtual())
    }

    /// `GetDefaultConfiguration()`: the highest default frequency of a source.
    fn default_configuration(&self) -> PlatformSensorConfiguration {
        let mut default_configuration = PlatformSensorConfiguration::default();
        for source in self.source_sensors.values() {
            let frequency = source.default_configuration().frequency();
            if frequency > default_configuration.frequency() {
                default_configuration.set_frequency(frequency);
            }
        }
        default_configuration
    }

    /// `CheckSensorConfiguration(configuration)`.
    fn check_sensor_configuration(&self, configuration: &PlatformSensorConfiguration) -> bool {
        self.source_sensors.values().all(|source| {
            let frequency = configuration
                .frequency()
                .min(source.maximum_supported_frequency());
            source.check_sensor_configuration(&PlatformSensorConfiguration::new(frequency))
        })
    }

    /// `GetMaximumSupportedFrequency()`: the highest maximum of the sources.
    fn maximum_supported_frequency(&self) -> f64 {
        let mut maximum_frequency = 0.0_f64;
        for source in self.source_sensors.values() {
            maximum_frequency = maximum_frequency.max(source.maximum_supported_frequency());
        }
        maximum_frequency
    }

    /// `GetMinimumSupportedFrequency()`: the lowest minimum of the sources.
    fn minimum_supported_frequency(&self) -> f64 {
        let mut minimum_frequency = f64::INFINITY;
        for source in self.source_sensors.values() {
            minimum_frequency = minimum_frequency.min(source.minimum_supported_frequency());
        }
        minimum_frequency
    }

    fn start_sensor(&self, configuration: &PlatformSensorConfiguration) -> bool {
        self.start_sensor_impl(configuration)
    }

    fn stop_sensor(&self) {
        self.stop_sensor_impl();
    }

    /// `IsSignificantlyDifferent`: true when one of the values of the two
    /// readings differs by at least the threshold of the algorithm.
    fn is_significantly_different(
        &self,
        reading1: &SensorReading,
        reading2: &SensorReading,
        _sensor_type: SensorType,
    ) -> bool {
        let threshold = self.fusion_algorithm.borrow().threshold();
        reading1
            .raw()
            .values
            .iter()
            .zip(reading2.raw().values.iter())
            .any(|(value1, value2)| (value1.value() - value2.value()).abs() >= threshold)
    }
}

impl PlatformSensor for PlatformSensorFusion {
    fn base(&self) -> &dyn PlatformSensorBase {
        &*self.base
    }
}

impl PlatformSensorClient for PlatformSensorFusion {
    /// `OnSensorReadingChanged(type)`: computes the fused reading from the
    /// source that changed, and updates the shared buffer.
    fn on_sensor_reading_changed(&self, sensor_type: SensorType) {
        let mut reading = reading_with_timestamp(ticks_now_seconds());
        if !self
            .fusion_algorithm
            .borrow_mut()
            .get_fused_data(sensor_type, &mut reading)
        {
            return;
        }
        self.base
            .update_shared_buffer_and_notify_clients(self, &reading);
    }

    /// `OnSensorReadingUpdated(reading, type)`: the reading of the source is
    /// not used; the fused reading is computed from the source readings.
    fn on_sensor_reading_updated(&self, _reading: &SensorReading, sensor_type: SensorType) {
        let mut reading = reading_with_timestamp(ticks_now_seconds());
        if !self
            .fusion_algorithm
            .borrow_mut()
            .get_fused_data(sensor_type, &mut reading)
        {
            return;
        }
        self.base.post_new_reading(self, &reading);
    }

    fn on_sensor_error(&self) {
        self.base.notify_sensor_error();
    }

    /// `IsSuspended()`: true when every client of the fused sensor is
    /// suspended.
    fn is_suspended(&self) -> bool {
        self.base.all_clients_suspended()
    }
}

impl FusionSensorMarker for PlatformSensorFusion {}

#[cfg(test)]
mod fakes;
#[cfg(test)]
mod tests;

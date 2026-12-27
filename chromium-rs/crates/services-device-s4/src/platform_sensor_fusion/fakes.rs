// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fakes of `fake_platform_sensor_and_provider.{h,cc}`, and the
//! base-class behaviour of `platform_sensor.cc` that the tests need.
//!
//! Posted tasks run at once, on the one thread of the test, where the C++ posts
//! them to the main sequence. The `WithFeatureOverride` of the C++ tests is a
//! parameter, `over_mojo`, which selects the same paths as the feature.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_mojom::services::device::public::mojom::sensor::{ReportingMode, SensorType};
use services_device_s1::platform_sensor_configuration::PlatformSensorConfiguration;
use services_device_s2::platform_sensor_util::{round_sensor_reading, ALS_SIGNIFICANCE_THRESHOLD};
use services_on_device_model_s1::sensor_reading::{
    SensorReading, SensorReadingField, SensorReadingSingle, SensorReadingXYZ,
};

use crate::platform_sensor::{
    ClientRef, CreateSensorCallback, PlatformSensor, PlatformSensorBase, PlatformSensorClient,
    PlatformSensorImpl, PlatformSensorProvider,
};

/// `base::TimeTicks::Now()` in seconds, as in the fusion module.
fn ticks_now_seconds() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// `PlatformSensor::IsSignificantlyDifferent` of the base class, for the
/// sensors that do not override it.
pub fn base_is_significantly_different(
    lhs: &SensorReading,
    rhs: &SensorReading,
    sensor_type: SensorType,
) -> bool {
    match sensor_type {
        SensorType::AMBIENT_LIGHT => {
            (lhs.als().value.value() - rhs.als().value.value()).abs()
                >= f64::from(ALS_SIGNIFICANCE_THRESHOLD)
        }
        _ => lhs.raw().values != rhs.raw().values,
    }
}

/// The base-class state of a sensor, as `PlatformSensor` keeps it.
pub struct Core {
    sensor_type: SensorType,
    over_mojo: bool,
    /// `clients_`, in the order they were added.
    clients: RefCell<Vec<ClientRef>>,
    /// `config_map_`: the configurations of each client.
    config_map: RefCell<Vec<(ClientRef, Vec<PlatformSensorConfiguration>)>>,
    is_active: Cell<bool>,
    last_raw_reading: RefCell<Option<SensorReading>>,
    last_rounded_reading: RefCell<Option<SensorReading>>,
    /// The reading buffer that the clients read with `GetLatestReading()`
    /// when `over_mojo` is false.
    shared_buffer: RefCell<SensorReading>,
}

fn same_client(a: &ClientRef, b: &ClientRef) -> bool {
    Weak::ptr_eq(a, b)
}

impl Core {
    pub fn new(sensor_type: SensorType, over_mojo: bool) -> Self {
        Self {
            sensor_type,
            over_mojo,
            clients: RefCell::new(Vec::new()),
            config_map: RefCell::new(Vec::new()),
            is_active: Cell::new(false),
            last_raw_reading: RefCell::new(None),
            last_rounded_reading: RefCell::new(None),
            shared_buffer: RefCell::new(SensorReading::new()),
        }
    }

    /// `IsActiveForTesting()`.
    pub fn is_active_for_testing(&self) -> bool {
        self.is_active.get()
    }

    /// `GetConfigMapForTesting().size()`.
    pub fn config_map_size(&self) -> usize {
        self.config_map.borrow().len()
    }

    /// `GetConfigMapForTesting().find(client)->second.size()`, or `None` when
    /// the client has no entry.
    pub fn config_count(&self, client: &ClientRef) -> Option<usize> {
        self.config_map
            .borrow()
            .iter()
            .find(|(key, _)| same_client(key, client))
            .map(|(_, list)| list.len())
    }

    /// The keys of the configuration map, in order.
    pub fn config_clients(&self) -> Vec<ClientRef> {
        self.config_map
            .borrow()
            .iter()
            .map(|(client, _)| client.clone())
            .collect()
    }

    /// The clients that are still alive, copied out so that no borrow is held
    /// while a client runs.
    fn live_clients(&self) -> Vec<Rc<dyn PlatformSensorClient>> {
        self.clients
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// `UpdateSensorInternal(config_map_)`: starts the sensor with the
    /// highest frequency that any client that is not suspended asks for, or
    /// stops it.
    fn update_sensor_internal(&self, owner: &dyn PlatformSensorImpl) -> bool {
        let snapshot: Vec<(ClientRef, Vec<PlatformSensorConfiguration>)> =
            self.config_map.borrow().clone();
        let mut optimal: Option<PlatformSensorConfiguration> = None;
        for (client, configurations) in &snapshot {
            if let Some(client) = client.upgrade() {
                if client.is_suspended() {
                    continue;
                }
            }
            for configuration in configurations {
                let better = match optimal {
                    None => true,
                    Some(current) => configuration.greater_than(&current),
                };
                if better {
                    optimal = Some(*configuration);
                }
            }
        }

        match optimal {
            None => {
                owner.stop_sensor();
                self.reset_shared_buffer(owner);
                self.is_active.set(false);
                true
            }
            Some(configuration) => {
                self.is_active.set(true);
                let started = owner.start_sensor(&configuration);
                self.is_active.set(started);
                started
            }
        }
    }

    /// `ResetSharedBuffer()`.
    fn reset_shared_buffer(&self, _owner: &dyn PlatformSensorImpl) {
        *self.last_raw_reading.borrow_mut() = None;
        *self.last_rounded_reading.borrow_mut() = None;
        if self.is_active.get() {
            self.write_to_shared_buffer(SensorReading::new());
        }
    }

    /// `WriteToSharedBuffer(reading)`.
    fn write_to_shared_buffer(&self, reading: SensorReading) {
        debug_assert!(self.is_active.get(), "CHECK(is_active_)");
        *self.shared_buffer.borrow_mut() = reading;
    }

    /// `UpdateSharedBuffer(reading)`: true when the buffer changed.
    fn update_shared_buffer(
        &self,
        owner: &dyn PlatformSensorImpl,
        reading: &SensorReading,
    ) -> bool {
        if !self.is_active.get() {
            return false;
        }
        let last_raw = *self.last_raw_reading.borrow();
        if owner.reporting_mode() == ReportingMode::ON_CHANGE {
            if let Some(last_raw) = last_raw {
                if !owner.is_significantly_different(&last_raw, reading, self.sensor_type) {
                    return false;
                }
            }
        }
        *self.last_raw_reading.borrow_mut() = Some(*reading);
        let mut rounded = *reading;
        round_sensor_reading(&mut rounded, self.sensor_type);
        if owner.reporting_mode() == ReportingMode::ON_CHANGE {
            let last_rounded = *self.last_rounded_reading.borrow();
            if let Some(last_rounded) = last_rounded {
                if rounded.raw().values == last_rounded.raw().values {
                    return false;
                }
            }
        }
        *self.last_rounded_reading.borrow_mut() = Some(rounded);
        self.write_to_shared_buffer(rounded);
        true
    }

    /// `NotifySensorReadingChanged()`.
    fn notify_sensor_reading_changed(&self) {
        for client in self.live_clients() {
            if !client.is_suspended() {
                client.on_sensor_reading_changed(self.sensor_type);
            }
        }
    }

    /// `NotifySensorReadingUpdated(reading)`.
    fn notify_sensor_reading_updated(&self, reading: &SensorReading) {
        if !self.is_active.get() {
            return;
        }
        for client in self.live_clients() {
            if !client.is_suspended() {
                client.on_sensor_reading_updated(reading, self.sensor_type);
            }
        }
    }
}

impl PlatformSensorBase for Core {
    fn sensor_type(&self) -> SensorType {
        self.sensor_type
    }

    /// `StartListening(client, config)`.
    fn start_listening(
        &self,
        owner: &dyn PlatformSensorImpl,
        client: &ClientRef,
        configuration: &PlatformSensorConfiguration,
    ) -> bool {
        if !owner.check_sensor_configuration(configuration) {
            return false;
        }
        {
            let mut map = self.config_map.borrow_mut();
            let index = match map.iter().position(|(key, _)| same_client(key, client)) {
                Some(index) => index,
                None => {
                    map.push((client.clone(), Vec::new()));
                    map.len() - 1
                }
            };
            map[index].1.push(*configuration);
        }
        if !self.update_sensor_internal(owner) {
            let mut map = self.config_map.borrow_mut();
            if let Some((_, list)) = map.iter_mut().find(|(key, _)| same_client(key, client)) {
                list.pop();
            }
            return false;
        }
        true
    }

    /// `StopListening(client, config)`.
    fn stop_listening_with_configuration(
        &self,
        owner: &dyn PlatformSensorImpl,
        client: &ClientRef,
        configuration: &PlatformSensorConfiguration,
    ) -> bool {
        {
            let mut map = self.config_map.borrow_mut();
            let Some((_, list)) = map.iter_mut().find(|(key, _)| same_client(key, client)) else {
                return false;
            };
            let Some(position) = list.iter().position(|item| item == configuration) else {
                return false;
            };
            list.remove(position);
        }
        self.update_sensor_internal(owner)
    }

    /// `StopListening(client)`.
    fn stop_listening(&self, owner: &dyn PlatformSensorImpl, client: &ClientRef) -> bool {
        {
            let mut map = self.config_map.borrow_mut();
            let Some(position) = map.iter().position(|(key, _)| same_client(key, client)) else {
                return false;
            };
            map.remove(position);
        }
        self.update_sensor_internal(owner)
    }

    /// `AddClient(client)`: a client that is already there is not added again.
    fn add_client(&self, client: ClientRef) {
        let mut clients = self.clients.borrow_mut();
        if !clients.iter().any(|item| same_client(item, &client)) {
            clients.push(client);
        }
    }

    /// `RemoveClient(client)`.
    fn remove_client(&self, owner: &dyn PlatformSensorImpl, client: &ClientRef) {
        self.clients
            .borrow_mut()
            .retain(|item| !same_client(item, client));
        self.stop_listening(owner, client);
    }

    /// `GetLatestReading(result)`.
    fn get_latest_reading(&self, result: &mut SensorReading) -> bool {
        *result = if self.over_mojo {
            self.last_rounded_reading.borrow().unwrap_or_default()
        } else {
            *self.shared_buffer.borrow()
        };
        true
    }

    /// `GetLatestRawReading(result)`.
    fn get_latest_raw_reading(&self, result: &mut SensorReading) -> bool {
        match *self.last_raw_reading.borrow() {
            Some(reading) => {
                *result = reading;
                true
            }
            None => false,
        }
    }

    /// `PostNewReading(reading)`.
    fn post_new_reading(&self, owner: &dyn PlatformSensorImpl, reading: &SensorReading) {
        if !self.is_active.get() {
            return;
        }
        let last_raw = *self.last_raw_reading.borrow();
        if owner.reporting_mode() == ReportingMode::ON_CHANGE {
            if let Some(last_raw) = last_raw {
                if !owner.is_significantly_different(&last_raw, reading, self.sensor_type) {
                    return;
                }
            }
        }
        *self.last_raw_reading.borrow_mut() = Some(*reading);
        let mut rounded = *reading;
        round_sensor_reading(&mut rounded, self.sensor_type);
        if owner.reporting_mode() == ReportingMode::ON_CHANGE {
            let last_rounded = *self.last_rounded_reading.borrow();
            if let Some(last_rounded) = last_rounded {
                if rounded.raw().values == last_rounded.raw().values {
                    return;
                }
            }
        }
        *self.last_rounded_reading.borrow_mut() = Some(rounded);
        // PostTask(NotifySensorReadingUpdated) in the C++.
        self.notify_sensor_reading_updated(&rounded);
    }

    /// `UpdateSharedBufferAndNotifyClients(reading)`.
    fn update_shared_buffer_and_notify_clients(
        &self,
        owner: &dyn PlatformSensorImpl,
        reading: &SensorReading,
    ) {
        if self.update_shared_buffer(owner, reading) {
            // PostTask(NotifySensorReadingChanged) in the C++.
            self.notify_sensor_reading_changed();
        }
    }

    /// `NotifySensorError()`.
    fn notify_sensor_error(&self) {
        for client in self.live_clients() {
            client.on_sensor_error();
        }
    }

    /// `IsSuspended()` of the base: every client is suspended.
    fn all_clients_suspended(&self) -> bool {
        self.live_clients()
            .iter()
            .all(|client| client.is_suspended())
    }
}

/// `FakePlatformSensor`: a source sensor with the default behaviour of the
/// C++ fake, which can be overridden for each test, as `ON_CALL` does.
pub struct FakeSensor {
    core: Core,
    reporting_mode: Cell<ReportingMode>,
    maximum_supported_frequency: Cell<f64>,
    /// `ON_CALL(*this, StartSensor(_)).WillByDefault(Return(...))`. `None` is
    /// the default action, which adds a reading and returns true.
    start_sensor_result: Cell<Option<bool>>,
}

impl FakeSensor {
    pub fn new(sensor_type: SensorType, over_mojo: bool) -> Self {
        Self {
            core: Core::new(sensor_type, over_mojo),
            // reporting_mode_ = ON_CHANGE and maximum_supported_frequency_ = 50.
            reporting_mode: Cell::new(ReportingMode::ON_CHANGE),
            maximum_supported_frequency: Cell::new(50.0),
            start_sensor_result: Cell::new(None),
        }
    }

    pub fn set_maximum_supported_frequency(&self, frequency: f64) {
        self.maximum_supported_frequency.set(frequency);
    }

    /// `ON_CALL(*sensor, StartSensor(_)).WillByDefault(Return(result))`.
    pub fn set_start_sensor_result(&self, result: bool) {
        self.start_sensor_result.set(Some(result));
    }

    /// `FakePlatformSensor::AddNewReading(reading)`.
    pub fn add_new_reading(&self, reading: &SensorReading) {
        let mut stamped = *reading;
        if stamped.timestamp() == 0.0 {
            let mut xyz = stamped.xyz();
            xyz.timestamp = SensorReadingField::new(ticks_now_seconds());
            stamped.set_xyz(xyz);
        }
        if self.core.over_mojo {
            self.core.post_new_reading(self, &stamped);
        } else {
            self.core
                .update_shared_buffer_and_notify_clients(self, &stamped);
        }
    }

    pub fn core(&self) -> &Core {
        &self.core
    }
}

impl PlatformSensorImpl for FakeSensor {
    fn reporting_mode(&self) -> ReportingMode {
        self.reporting_mode.get()
    }

    fn is_virtual(&self) -> bool {
        false
    }

    /// `GetDefaultConfiguration()`: 30 Hz.
    fn default_configuration(&self) -> PlatformSensorConfiguration {
        PlatformSensorConfiguration::new(30.0)
    }

    fn check_sensor_configuration(&self, configuration: &PlatformSensorConfiguration) -> bool {
        configuration.frequency() <= self.maximum_supported_frequency()
            && configuration.frequency() >= self.minimum_supported_frequency()
    }

    fn maximum_supported_frequency(&self) -> f64 {
        self.maximum_supported_frequency.get()
    }

    /// `GetMinimumSupportedFrequency()`: 1 Hz.
    fn minimum_supported_frequency(&self) -> f64 {
        1.0
    }

    /// `StartSensor(configuration)`: the default action of the C++ fake gives
    /// the frequency as the value of the reading of an ambient light or
    /// accelerometer sensor, and returns true.
    fn start_sensor(&self, configuration: &PlatformSensorConfiguration) -> bool {
        if let Some(result) = self.start_sensor_result.get() {
            return result;
        }
        let frequency = configuration.frequency();
        let mut reading = SensorReading::new();
        match self.core.sensor_type {
            SensorType::AMBIENT_LIGHT => reading.set_als(SensorReadingSingle {
                timestamp: SensorReadingField::new(0.0),
                value: SensorReadingField::new(frequency),
            }),
            SensorType::ACCELEROMETER => reading.set_xyz(SensorReadingXYZ {
                timestamp: SensorReadingField::new(0.0),
                x: SensorReadingField::new(frequency),
                y: SensorReadingField::new(frequency),
                z: SensorReadingField::new(frequency),
            }),
            _ => {}
        }
        if matches!(
            self.core.sensor_type,
            SensorType::AMBIENT_LIGHT | SensorType::ACCELEROMETER
        ) {
            self.add_new_reading(&reading);
        }
        true
    }

    fn stop_sensor(&self) {}

    fn is_significantly_different(
        &self,
        reading1: &SensorReading,
        reading2: &SensorReading,
        sensor_type: SensorType,
    ) -> bool {
        base_is_significantly_different(reading1, reading2, sensor_type)
    }
}

impl PlatformSensor for FakeSensor {
    fn base(&self) -> &dyn PlatformSensorBase {
        &self.core
    }
}

/// What `FakePlatformSensorProvider::CreateSensorInternal` does for a type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CreateBehavior {
    /// The default action: a new `FakePlatformSensor` is created at once.
    Create,
    /// The sensor is not available: the callback gets `nullptr`.
    NotAvailable,
    /// The callback is kept, for the test to run later.
    Defer,
}

type DeferredCallback = Box<dyn FnOnce(Option<Rc<dyn PlatformSensor>>)>;

/// `FakePlatformSensorProvider` with the base `PlatformSensorProvider`.
pub struct FakeProvider {
    over_mojo: bool,
    self_weak: RefCell<Weak<FakeProvider>>,
    /// `sensor_map_`: the sensors that exist, which the provider does not own.
    sensors: RefCell<BTreeMap<SensorType, Weak<dyn PlatformSensor>>>,
    /// `requests_map_`: the callbacks waiting for each type.
    requests: RefCell<BTreeMap<SensorType, Vec<CreateSensorCallback>>>,
    /// `ON_CALL(*provider, CreateSensorInternal(type, _))` for each type.
    behaviors: RefCell<BTreeMap<SensorType, CreateBehavior>>,
    /// `ON_CALL(*provider, CreateSensorInternal(_, _))`: for every type without
    /// its own behavior.
    default_behavior: Cell<CreateBehavior>,
    deferred: RefCell<Vec<(SensorType, DeferredCallback)>>,
    /// The sensors that the provider created, with their own type, for the
    /// tests.
    created: RefCell<Vec<Rc<FakeSensor>>>,
    /// The base-class parts of the fused sensors, in the order they were made.
    fused_cores: RefCell<Vec<Rc<Core>>>,
}

impl FakeProvider {
    pub fn new(over_mojo: bool) -> Rc<Self> {
        let provider = Rc::new(Self {
            over_mojo,
            self_weak: RefCell::new(Weak::new()),
            sensors: RefCell::new(BTreeMap::new()),
            requests: RefCell::new(BTreeMap::new()),
            behaviors: RefCell::new(BTreeMap::new()),
            default_behavior: Cell::new(CreateBehavior::Create),
            deferred: RefCell::new(Vec::new()),
            created: RefCell::new(Vec::new()),
            fused_cores: RefCell::new(Vec::new()),
        });
        *provider.self_weak.borrow_mut() = Rc::downgrade(&provider);
        provider
    }

    /// `AsWeakPtr()`.
    pub fn as_weak(&self) -> Weak<dyn PlatformSensorProvider> {
        self.self_weak.borrow().clone()
    }

    /// `ON_CALL(*provider, CreateSensorInternal(type, _))`.
    pub fn set_create_behavior(&self, sensor_type: SensorType, behavior: CreateBehavior) {
        self.behaviors.borrow_mut().insert(sensor_type, behavior);
    }

    /// `ON_CALL(*provider, CreateSensorInternal(_, _))` for all types.
    pub fn set_default_create_behavior(&self, behavior: CreateBehavior) {
        self.default_behavior.set(behavior);
    }

    /// The sensor that the provider created last for `sensor_type`.
    pub fn last_created(&self, sensor_type: SensorType) -> Option<Rc<FakeSensor>> {
        self.created
            .borrow()
            .iter()
            .rev()
            .find(|sensor| sensor.core.sensor_type == sensor_type)
            .cloned()
    }

    /// The base-class part of the last fused sensor that was made.
    pub fn last_fused_core(&self) -> Option<Rc<Core>> {
        self.fused_cores.borrow().last().cloned()
    }

    /// Takes the callback that was deferred for `sensor_type`.
    pub fn take_deferred(&self, sensor_type: SensorType) -> Option<DeferredCallback> {
        let mut deferred = self.deferred.borrow_mut();
        let position = deferred.iter().position(|(kind, _)| *kind == sensor_type)?;
        Some(deferred.remove(position).1)
    }

    /// `NotifySensorCreated(type, sensor)`.
    fn notify_sensor_created(
        &self,
        sensor_type: SensorType,
        sensor: Option<Rc<dyn PlatformSensor>>,
    ) {
        if let Some(sensor) = &sensor {
            self.sensors
                .borrow_mut()
                .insert(sensor_type, Rc::downgrade(sensor));
        }
        // The requests are taken out before any callback runs.
        let callbacks = self
            .requests
            .borrow_mut()
            .remove(&sensor_type)
            .unwrap_or_default();
        for callback in callbacks {
            callback(sensor.clone());
        }
    }

    /// `CreateSensorInternal(type, NotifySensorCreated)`, as the behavior of
    /// the type says.
    fn create_sensor_internal(&self, sensor_type: SensorType) {
        let behavior = self
            .behaviors
            .borrow()
            .get(&sensor_type)
            .copied()
            .unwrap_or_else(|| self.default_behavior.get());
        match behavior {
            CreateBehavior::Create => {
                let sensor = Rc::new(FakeSensor::new(sensor_type, self.over_mojo));
                self.created.borrow_mut().push(Rc::clone(&sensor));
                let typed: Rc<dyn PlatformSensor> = sensor;
                self.notify_sensor_created(sensor_type, Some(typed));
            }
            CreateBehavior::NotAvailable => self.notify_sensor_created(sensor_type, None),
            CreateBehavior::Defer => {
                // The callback is bound to a WeakPtr of the provider, as in the
                // C++, so it does nothing once the provider is destroyed.
                let weak = self.self_weak.borrow().clone();
                let callback: DeferredCallback = Box::new(move |sensor| {
                    if let Some(provider) = weak.upgrade() {
                        provider.notify_sensor_created(sensor_type, sensor);
                    }
                });
                self.deferred.borrow_mut().push((sensor_type, callback));
            }
        }
    }
}

impl PlatformSensorProvider for FakeProvider {
    /// `GetSensor(type)`.
    fn get_sensor(&self, sensor_type: SensorType) -> Option<Rc<dyn PlatformSensor>> {
        self.sensors
            .borrow()
            .get(&sensor_type)
            .and_then(Weak::upgrade)
    }

    /// `CreateSensor(type, callback)`: a second request while one is pending
    /// waits for the same sensor.
    fn create_sensor(&self, sensor_type: SensorType, callback: CreateSensorCallback) {
        let queue_was_empty = {
            let mut requests = self.requests.borrow_mut();
            let queue = requests.entry(sensor_type).or_default();
            let was_empty = queue.is_empty();
            queue.push(callback);
            was_empty
        };
        if queue_was_empty {
            self.create_sensor_internal(sensor_type);
        }
    }

    /// The reading buffer of the type, which the fake always has.
    fn new_fused_base(&self, sensor_type: SensorType) -> Option<Rc<dyn PlatformSensorBase>> {
        let core = Rc::new(Core::new(sensor_type, self.over_mojo));
        self.fused_cores.borrow_mut().push(Rc::clone(&core));
        let base: Rc<dyn PlatformSensorBase> = core;
        Some(base)
    }
}

impl Drop for FakeProvider {
    /// `~PlatformSensorProvider()`: the pending requests get `nullptr`.
    fn drop(&mut self) {
        let requests = std::mem::take(self.requests.get_mut());
        for (_, callbacks) in requests {
            for callback in callbacks {
                callback(None);
            }
        }
    }
}

/// `MockPlatformSensorClient`: records the events that the mock would
/// expect, and is suspended only when the test says so.
#[derive(Default)]
pub struct MockClient {
    /// `OnSensorReadingChanged(type)` calls, in order.
    pub changed: RefCell<Vec<SensorType>>,
    /// `OnSensorError()` calls.
    pub errors: Cell<usize>,
    /// `ON_CALL(*client, IsSuspended())`.
    pub suspended: Cell<bool>,
    /// The sensor that the client was created for, with its `AddClient`.
    sensor: RefCell<Option<Rc<dyn PlatformSensor>>>,
    /// The client's own weak pointer, for `RemoveClient` in the destructor.
    own: RefCell<Option<ClientRef>>,
}

impl MockClient {
    /// `MockPlatformSensorClient()`.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// `MockPlatformSensorClient(sensor)`: the client is added to the sensor.
    pub fn new_for(sensor: &Rc<dyn PlatformSensor>) -> Rc<Self> {
        let client = Self::new();
        let weak: ClientRef = Rc::downgrade(&client) as ClientRef;
        sensor.base().add_client(weak.clone());
        *client.sensor.borrow_mut() = Some(Rc::clone(sensor));
        *client.own.borrow_mut() = Some(weak);
        client
    }

    /// The weak pointer of this client, as the sensors hold it.
    pub fn as_client_ref(self: &Rc<Self>) -> ClientRef {
        Rc::downgrade(self) as ClientRef
    }
}

impl PlatformSensorClient for MockClient {
    fn on_sensor_reading_changed(&self, sensor_type: SensorType) {
        self.changed.borrow_mut().push(sensor_type);
    }

    fn on_sensor_reading_updated(&self, _reading: &SensorReading, sensor_type: SensorType) {
        self.on_sensor_reading_changed(sensor_type);
    }

    fn on_sensor_error(&self) {
        self.errors.set(self.errors.get() + 1);
    }

    fn is_suspended(&self) -> bool {
        self.suspended.get()
    }
}

impl Drop for MockClient {
    /// `~MockPlatformSensorClient()`: `RemoveClient(this)` on its sensor.
    fn drop(&mut self) {
        if let (Some(sensor), Some(own)) = (self.sensor.get_mut().take(), self.own.get_mut().take())
        {
            sensor.base().remove_client(&*sensor, &own);
        }
    }
}

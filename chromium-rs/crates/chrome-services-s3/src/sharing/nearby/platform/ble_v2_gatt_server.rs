// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/ble_v2_gatt_server.{h,cc}`.
//!
//! The Mojo remotes are traits that the caller supplies: [`AdapterRemote`] is
//! `bluetooth::mojom::Adapter`, and [`GattServiceRemote`] is
//! `bluetooth::mojom::GattService`. Calls run on the calling thread. A result
//! that C++ gets in a callback is the return value of the trait method, so
//! the callback of `Register` runs inside the call that registers the service.
//!
//! The `api::ble_v2::GattCharacteristic` of Nearby is [`GattCharacteristic`]
//! here, since no crate has it. Metrics are recorded through [`Histograms`],
//! with the functions of `nearby_platform_metrics`.
//!
//! `LOG`, `VLOG` and `NOTIMPLEMENTED` are not ported. The
//! `BluetoothAdapter` wrapper of the C++ constructor is not ported: this file
//! never calls it, so the adapter remote is used directly.

use std::any::Any;
use std::collections::BTreeMap;
use std::convert::Infallible;

use chrome_services_s1::sharing::nearby::platform::bluetooth_utils::bluetooth_uuid_to_nearby_uuid;
use chrome_services_s1::sharing::nearby::platform::nearby_platform_metrics as metrics;
use chrome_services_s1::sharing::nearby::platform::{ByteArray, Uuid};
use chromium_base::metrics::Histograms;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    Permissions, Properties, PERMISSION_NONE, PERMISSION_READ, PERMISSION_WRITE, PROPERTY_INDICATE,
    PROPERTY_NONE, PROPERTY_NOTIFY, PROPERTY_READ, PROPERTY_WRITE,
};
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `api::ble_v2::GattCharacteristic::Permission`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    None,
    Read,
    Write,
    /// `kLast`, the end marker. C++ does not accept it.
    Last,
}

/// `api::ble_v2::GattCharacteristic::Property`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    None,
    Read,
    Write,
    Indicate,
    Notify,
    /// `kLast`, the end marker. C++ does not accept it.
    Last,
}

/// `api::ble_v2::GattCharacteristic`. The fields are in the order of the C++
/// aggregate: the UUID, the service UUID, the permission and the property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GattCharacteristic {
    pub uuid: Uuid,
    pub service_uuid: Uuid,
    pub permission: Permission,
    pub property: Property,
}

/// The result of `OnLocalCharacteristicRead`: the data, or the error code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalCharacteristicReadResult {
    /// `NewData`.
    Data(ByteArray),
    /// `NewErrorCode`.
    ErrorCode(GattErrorCode),
}

/// `bluetooth::mojom::Adapter`, the part that this class calls.
pub trait AdapterRemote {
    /// `CreateLocalGattService`. Returns the remote of the new service, or
    /// `None` when the browser process gives no remote.
    fn create_local_gatt_service(
        &self,
        service_uuid: &BluetoothUuid,
    ) -> Option<Box<dyn GattServiceRemote>>;
}

/// `bluetooth::mojom::GattService`, the part that this class calls.
pub trait GattServiceRemote {
    /// `CreateCharacteristic`. Returns whether it succeeded.
    fn create_characteristic(
        &self,
        characteristic_uuid: &BluetoothUuid,
        permissions: Permissions,
        properties: Properties,
    ) -> bool;

    /// `Register`. Returns the error code, or `None` when the service is
    /// registered.
    fn register(&self) -> Option<GattErrorCode>;
}

/// `BleV2GattServer::GattService`: a local GATT service, its characteristics
/// and their values.
///
/// `owner` keeps an object that the factory gives, which runs its own code
/// when the service is destroyed, as a subclass does in C++.
#[derive(Default)]
pub struct GattService {
    /// `gatt_service_remote`, once it is bound.
    pub gatt_service_remote: Option<Box<dyn GattServiceRemote>>,
    /// `characteristic_uuid_to_characteristic_map`, in key order.
    pub characteristic_uuid_to_characteristic_map: BTreeMap<UuidKey, GattCharacteristic>,
    /// `characteristic_uuid_to_value_map`, in key order.
    pub characteristic_uuid_to_value_map: BTreeMap<UuidKey, ByteArray>,
    /// An object that the factory gives. It is dropped with the service.
    pub owner: Option<Box<dyn Any>>,
}

/// `BleV2GattServer::GattService::Factory`.
pub trait GattServiceFactory {
    /// `Create`.
    fn create(&self) -> GattService;
}

/// `BleV2GattServer::GattService::Factory`, which makes a plain service.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultGattServiceFactory;

impl GattServiceFactory for DefaultGattServiceFactory {
    fn create(&self) -> GattService {
        GattService::default()
    }
}

/// A `Uuid` as a map key. The order is that of `(most, least)`, which is the
/// order of the `base::flat_map` in C++.
pub type UuidKey = (u64, u64);

/// The map key of a `Uuid`.
pub fn uuid_key(uuid: &Uuid) -> UuidKey {
    (uuid.most_sig_bits, uuid.least_sig_bits)
}

/// The Bluetooth UUID of a Nearby UUID: its 16 bytes, big-endian. This is the
/// inverse of `bluetooth_uuid_to_nearby_uuid`.
fn nearby_uuid_to_bluetooth_uuid(uuid: &Uuid) -> BluetoothUuid {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&uuid.most_sig_bits.to_be_bytes());
    bytes[8..].copy_from_slice(&uuid.least_sig_bits.to_be_bytes());
    BluetoothUuid::from_uuid_bytes(&bytes)
}

/// `ConvertPermission`.
///
/// # Panics
///
/// Panics for `Permission::Last`, which C++ rejects with `NOTREACHED()`.
pub fn convert_permission(permission: Permission) -> Permissions {
    match permission {
        Permission::None => PERMISSION_NONE,
        Permission::Read => PERMISSION_READ,
        Permission::Write => PERMISSION_WRITE,
        Permission::Last => panic!("ConvertPermission: NOTREACHED for kLast"),
    }
}

/// `ConvertProperty`.
///
/// # Panics
///
/// Panics for `Property::Last`, which C++ rejects with `NOTREACHED()`.
pub fn convert_property(property: Property) -> Properties {
    match property {
        Property::None => PROPERTY_NONE,
        Property::Read => PROPERTY_READ,
        Property::Write => PROPERTY_WRITE,
        Property::Indicate => PROPERTY_INDICATE,
        Property::Notify => PROPERTY_NOTIFY,
        Property::Last => panic!("ConvertProperty: NOTREACHED for kLast"),
    }
}

/// `GattErrorCodeToString`.
pub fn gatt_error_code_to_string(error_code: GattErrorCode) -> &'static str {
    match error_code {
        GattErrorCode::Unknown => "Unknown",
        GattErrorCode::Failed => "Failed",
        GattErrorCode::InProgress => "In Progress",
        GattErrorCode::InvalidLength => "Invalid Length",
        GattErrorCode::NotPermitted => "Not Permitted",
        GattErrorCode::NotAuthorized => "Not Authorized",
        GattErrorCode::NotPaired => "Not Paired",
        GattErrorCode::NotSupported => "Not Supported",
    }
}

/// `BleV2GattServer`: the GATT server of the local device, on top of the
/// Bluetooth adapter of the browser process.
pub struct BleV2GattServer {
    /// `has_registration_started_`.
    has_registration_started: bool,
    /// `did_any_gatt_services_fail_to_register_`.
    did_any_gatt_services_fail_to_register: bool,
    /// The count of `registration_barrier_`: the services that still have to
    /// finish registering.
    registration_barrier: usize,
    /// `on_registration_complete_callback_`.
    on_registration_complete_callback: Option<Box<dyn FnOnce(bool)>>,
    gatt_service_factory: Box<dyn GattServiceFactory>,
    adapter_remote: Box<dyn AdapterRemote>,
    /// `uuid_to_gatt_service_map_`.
    uuid_to_gatt_service_map: BTreeMap<UuidKey, GattService>,
    histograms: Histograms,
}

impl BleV2GattServer {
    /// `BleV2GattServer::BleV2GattServer`. The C++ `CHECK(adapter_remote_.is_bound())`
    /// is not needed: the remote is always given.
    pub fn new(
        adapter_remote: Box<dyn AdapterRemote>,
        gatt_service_factory: Box<dyn GattServiceFactory>,
        histograms: Histograms,
    ) -> Self {
        Self {
            has_registration_started: false,
            did_any_gatt_services_fail_to_register: false,
            registration_barrier: 0,
            on_registration_complete_callback: None,
            gatt_service_factory,
            adapter_remote,
            uuid_to_gatt_service_map: BTreeMap::new(),
            histograms,
        }
    }

    /// `CreateCharacteristic`.
    ///
    /// # Panics
    ///
    /// Panics when registration has started, as the C++ `CHECK` does.
    pub fn create_characteristic(
        &mut self,
        service_uuid: &Uuid,
        characteristic_uuid: &Uuid,
        permission: Permission,
        property: Property,
    ) -> Option<GattCharacteristic> {
        // Characteristics can only be added before registration has begun.
        assert!(
            !self.has_registration_started,
            "CreateCharacteristic after registration"
        );
        let histograms = self.histograms.clone();
        let service_key = uuid_key(service_uuid);

        // If there is no GATT service for `service_uuid`, create one.
        if !self.uuid_to_gatt_service_map.contains_key(&service_key) {
            let bluetooth_service_uuid = nearby_uuid_to_bluetooth_uuid(service_uuid);
            let Some(remote) = self
                .adapter_remote
                .create_local_gatt_service(&bluetooth_service_uuid)
            else {
                metrics::record_create_local_gatt_service_result(&histograms, false);
                return None;
            };
            metrics::record_create_local_gatt_service_result(&histograms, true);
            let mut gatt_service = self.gatt_service_factory.create();
            gatt_service.gatt_service_remote = Some(remote);
            self.uuid_to_gatt_service_map
                .insert(service_key, gatt_service);
        }

        let gatt_service = self.uuid_to_gatt_service_map.get_mut(&service_key)?;
        // If the characteristic already exists, return it without a call to
        // the browser process.
        if let Some(existing) = gatt_service
            .characteristic_uuid_to_characteristic_map
            .get(&uuid_key(characteristic_uuid))
        {
            return Some(*existing);
        }

        let remote = gatt_service.gatt_service_remote.as_ref();
        assert!(remote.is_some(), "the GATT service remote is not bound");
        let bluetooth_characteristic_uuid = nearby_uuid_to_bluetooth_uuid(characteristic_uuid);
        let created = remote.is_some_and(|remote| {
            remote.create_characteristic(
                &bluetooth_characteristic_uuid,
                convert_permission(permission),
                convert_property(property),
            )
        });
        if !created {
            metrics::record_create_local_gatt_characteristic_result(&histograms, false);
            return None;
        }

        metrics::record_create_local_gatt_characteristic_result(&histograms, true);
        let gatt_characteristic = GattCharacteristic {
            uuid: *characteristic_uuid,
            service_uuid: *service_uuid,
            permission,
            property,
        };
        gatt_service
            .characteristic_uuid_to_characteristic_map
            .insert(uuid_key(characteristic_uuid), gatt_characteristic);
        Some(gatt_characteristic)
    }

    /// `UpdateCharacteristic`: stores the value that a read of the
    /// characteristic returns.
    pub fn update_characteristic(
        &mut self,
        characteristic: &GattCharacteristic,
        value: &ByteArray,
    ) -> bool {
        let histograms = self.histograms.clone();
        let Some(gatt_service) = self
            .uuid_to_gatt_service_map
            .get_mut(&uuid_key(&characteristic.service_uuid))
        else {
            metrics::record_update_characteristic_result(&histograms, false);
            return false;
        };
        if !gatt_service
            .characteristic_uuid_to_characteristic_map
            .contains_key(&uuid_key(&characteristic.uuid))
        {
            metrics::record_update_characteristic_result(&histograms, false);
            return false;
        }
        // `emplace` keeps an existing value, as in C++.
        gatt_service
            .characteristic_uuid_to_value_map
            .entry(uuid_key(&characteristic.uuid))
            .or_insert_with(|| value.clone());
        metrics::record_update_characteristic_result(&histograms, true);
        true
    }

    /// `NotifyCharacteristicChanged`. The C++ body is `NOTIMPLEMENTED()` and
    /// returns an OK status, and so does this port.
    pub fn notify_characteristic_changed(
        &self,
        _characteristic: &GattCharacteristic,
        _confirm: bool,
        _new_value: &ByteArray,
    ) -> Result<(), Infallible> {
        Ok(())
    }

    /// `Stop`: destroys all GATT services, and their remotes.
    pub fn stop(&mut self) {
        self.uuid_to_gatt_service_map.clear();
    }

    /// `RegisterGattServices`. The callback gets whether every service
    /// registered. The registration is synchronous, so the callback runs
    /// before this call returns.
    ///
    /// # Panics
    ///
    /// Panics when called twice, as the C++ `CHECK` does. Panics when there
    /// are no GATT services.
    pub fn register_gatt_services(
        &mut self,
        on_registration_complete_callback: Box<dyn FnOnce(bool)>,
    ) {
        assert!(
            !self.has_registration_started,
            "RegisterGattServices called twice"
        );
        self.has_registration_started = true;

        if self.uuid_to_gatt_service_map.is_empty() {
            let callback = self.on_registration_complete_callback.take();
            assert!(callback.is_some(), "no GATT services to register");
            if let Some(callback) = callback {
                callback(true);
            }
            return;
        }

        self.on_registration_complete_callback = Some(on_registration_complete_callback);
        self.registration_barrier = self.uuid_to_gatt_service_map.len();
        let keys: Vec<UuidKey> = self.uuid_to_gatt_service_map.keys().copied().collect();
        for key in keys {
            self.do_register_gatt_service(key);
        }
    }

    /// `DoRegisterGattService`.
    fn do_register_gatt_service(&mut self, key: UuidKey) {
        let error_code = match self.uuid_to_gatt_service_map.get(&key) {
            Some(gatt_service) => {
                let remote = gatt_service.gatt_service_remote.as_ref();
                assert!(remote.is_some(), "the GATT service remote is not bound");
                remote.and_then(|remote| remote.register())
            }
            None => return,
        };
        self.on_register_gatt_service(error_code);
    }

    /// `OnRegisterGattService`. The services are all registered, even when one
    /// fails, so that no service is destroyed while it registers.
    fn on_register_gatt_service(&mut self, error_code: Option<GattErrorCode>) {
        if let Some(error_code) = error_code {
            self.did_any_gatt_services_fail_to_register = true;
            metrics::record_gatt_service_registration_error_reason(&self.histograms, error_code);
        }

        // `!registration_barrier_->Decrement()`: the last service is done.
        self.registration_barrier = self.registration_barrier.saturating_sub(1);
        if self.registration_barrier != 0 {
            return;
        }
        let success = !self.did_any_gatt_services_fail_to_register;
        metrics::record_gatt_service_registration_result(&self.histograms, success);
        let callback = self.on_registration_complete_callback.take();
        assert!(callback.is_some(), "no registration callback");
        if let Some(callback) = callback {
            callback(success);
        }
    }

    /// `OnLocalCharacteristicRead`: the read request of a GATT client. The
    /// observer of the C++ class gets the device, which is not used here.
    ///
    /// # Panics
    ///
    /// Panics when the service or the characteristic does not exist, as the
    /// C++ `CHECK`s do.
    pub fn on_local_characteristic_read(
        &self,
        characteristic_uuid: &BluetoothUuid,
        service_uuid: &BluetoothUuid,
        offset: u32,
    ) -> LocalCharacteristicReadResult {
        let histograms = &self.histograms;
        let nearby_service_uuid = bluetooth_uuid_to_nearby_uuid(service_uuid);
        let nearby_characteristic_uuid = bluetooth_uuid_to_nearby_uuid(characteristic_uuid);

        let gatt_service = self
            .uuid_to_gatt_service_map
            .get(&uuid_key(&nearby_service_uuid));
        assert!(gatt_service.is_some(), "the GATT service does not exist");
        let Some(gatt_service) = gatt_service else {
            return LocalCharacteristicReadResult::ErrorCode(GattErrorCode::NotSupported);
        };
        let characteristic = gatt_service
            .characteristic_uuid_to_characteristic_map
            .get(&uuid_key(&nearby_characteristic_uuid));
        assert!(
            characteristic.is_some(),
            "the characteristic does not exist"
        );
        let Some(characteristic) = characteristic else {
            return LocalCharacteristicReadResult::ErrorCode(GattErrorCode::NotSupported);
        };

        // Only a characteristic with read property and read permission can be read.
        if characteristic.property != Property::Read
            || characteristic.permission != Permission::Read
        {
            metrics::record_on_local_characteristic_read_result(histograms, false);
            return LocalCharacteristicReadResult::ErrorCode(GattErrorCode::NotPermitted);
        }

        let Some(value) = gatt_service
            .characteristic_uuid_to_value_map
            .get(&uuid_key(&nearby_characteristic_uuid))
        else {
            metrics::record_on_local_characteristic_read_result(histograms, false);
            return LocalCharacteristicReadResult::ErrorCode(GattErrorCode::NotSupported);
        };

        let offset = usize::try_from(offset).unwrap_or(usize::MAX);
        if offset >= value.len() {
            return LocalCharacteristicReadResult::ErrorCode(GattErrorCode::InvalidLength);
        }
        let read_value = value.get(offset..).map(<[u8]>::to_vec).unwrap_or_default();
        metrics::record_on_local_characteristic_read_result(histograms, true);
        LocalCharacteristicReadResult::Data(read_value)
    }

    /// `OnGattServiceDisconnected`: the remote of a GATT service went away, so
    /// the service is removed. The C++ disconnect handler of the remote calls
    /// this; the port calls it directly.
    pub fn on_gatt_service_disconnected(&mut self, gatt_service_id: &Uuid) {
        self.uuid_to_gatt_service_map
            .remove(&uuid_key(gatt_service_id));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use super::*;

    /// Shared state of a fake GATT service, which the test reads.
    #[derive(Default)]
    struct FakeGattServiceState {
        create_characteristic_result: Cell<bool>,
        should_register_succeed: Cell<bool>,
        characteristic_uuids: RefCell<BTreeSet<String>>,
    }

    /// The remote fake. Dropping it runs `on_destroyed`.
    struct FakeGattServiceRemote {
        state: Rc<FakeGattServiceState>,
        on_destroyed: Option<Box<dyn FnOnce()>>,
    }

    impl GattServiceRemote for FakeGattServiceRemote {
        fn create_characteristic(
            &self,
            characteristic_uuid: &BluetoothUuid,
            _permissions: Permissions,
            _properties: Properties,
        ) -> bool {
            if self.state.create_characteristic_result.get() {
                self.state
                    .characteristic_uuids
                    .borrow_mut()
                    .insert(characteristic_uuid.canonical_value().to_owned());
                true
            } else {
                false
            }
        }

        fn register(&self) -> Option<GattErrorCode> {
            if self.state.should_register_succeed.get() {
                None
            } else {
                Some(GattErrorCode::Failed)
            }
        }
    }

    impl Drop for FakeGattServiceRemote {
        fn drop(&mut self) {
            if let Some(on_destroyed) = self.on_destroyed.take() {
                on_destroyed();
            }
        }
    }

    /// The adapter fake. It gives the next remote it was set with.
    #[derive(Default)]
    struct FakeAdapter {
        next_remote: RefCell<Option<Box<dyn GattServiceRemote>>>,
        create_calls: Cell<usize>,
    }

    impl AdapterRemote for Rc<FakeAdapter> {
        fn create_local_gatt_service(
            &self,
            _service_uuid: &BluetoothUuid,
        ) -> Option<Box<dyn GattServiceRemote>> {
            self.create_calls.set(self.create_calls.get() + 1);
            self.next_remote.borrow_mut().take()
        }
    }

    /// Makes the remote of a service with the given settings.
    fn remote(
        create_characteristic_result: bool,
        should_register_succeed: bool,
        on_destroyed: Option<Box<dyn FnOnce()>>,
    ) -> (Rc<FakeGattServiceState>, Box<dyn GattServiceRemote>) {
        let state = Rc::new(FakeGattServiceState::default());
        state
            .create_characteristic_result
            .set(create_characteristic_result);
        state.should_register_succeed.set(should_register_succeed);
        let remote = FakeGattServiceRemote {
            state: Rc::clone(&state),
            on_destroyed,
        };
        (state, Box::new(remote))
    }

    /// The factory fake. The service it makes runs `on_destroyed` when the
    /// service is destroyed.
    #[derive(Default)]
    struct FakeGattServiceFactory {
        next_destroyed: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    /// Runs a closure when dropped.
    struct OnDrop(Option<Box<dyn FnOnce()>>);

    impl Drop for OnDrop {
        fn drop(&mut self) {
            if let Some(callback) = self.0.take() {
                callback();
            }
        }
    }

    impl GattServiceFactory for Rc<FakeGattServiceFactory> {
        fn create(&self) -> GattService {
            GattService {
                owner: Some(Box::new(OnDrop(self.next_destroyed.borrow_mut().take()))),
                ..GattService::default()
            }
        }
    }

    const NEW_CHARACTERISTIC_VALUE: &[u8] = b"123456";
    const PARTIAL_BUFFER_OFFSET: u32 = 2;

    fn service_id() -> BluetoothUuid {
        BluetoothUuid::new("12345678-1234-5678-9abc-def123456789")
    }

    fn characteristic_uuid1() -> BluetoothUuid {
        BluetoothUuid::new("00001101-0000-1000-8000-00805f9b34fb")
    }

    fn characteristic_uuid2() -> BluetoothUuid {
        BluetoothUuid::new("00001102-0000-1000-8000-00805f9b34fc")
    }

    struct Fixture {
        adapter: Rc<FakeAdapter>,
        factory: Rc<FakeGattServiceFactory>,
        histograms: Histograms,
        server: BleV2GattServer,
    }

    fn fixture() -> Fixture {
        let adapter = Rc::new(FakeAdapter::default());
        let factory = Rc::new(FakeGattServiceFactory::default());
        let histograms = Histograms::default();
        let server = BleV2GattServer::new(
            Box::new(Rc::clone(&adapter)),
            Box::new(Rc::clone(&factory)),
            histograms.clone(),
        );
        Fixture {
            adapter,
            factory,
            histograms,
            server,
        }
    }

    fn nearby(uuid: &BluetoothUuid) -> Uuid {
        bluetooth_uuid_to_nearby_uuid(uuid)
    }

    /// `CallCreateCharacteristic`.
    fn call_create_characteristic(
        fixture: &mut Fixture,
        characteristic_uuid: &BluetoothUuid,
        expected_success: bool,
        permission: Permission,
        property: Property,
    ) -> Option<GattCharacteristic> {
        let result = fixture.server.create_characteristic(
            &nearby(&service_id()),
            &nearby(characteristic_uuid),
            permission,
            property,
        );
        assert_eq!(expected_success, result.is_some());
        result
    }

    /// `CallUpdateCharacteristic`.
    fn call_update_characteristic(
        fixture: &mut Fixture,
        characteristic_uuid: &BluetoothUuid,
        expected_success: bool,
        permission: Permission,
        property: Property,
    ) {
        let characteristic = GattCharacteristic {
            uuid: nearby(characteristic_uuid),
            service_uuid: nearby(&service_id()),
            permission,
            property,
        };
        let result = fixture
            .server
            .update_characteristic(&characteristic, &NEW_CHARACTERISTIC_VALUE.to_vec());
        assert_eq!(expected_success, result);
    }

    fn create_with_service(fixture: &mut Fixture, state_result: bool) -> Rc<FakeGattServiceState> {
        let (state, remote) = remote(state_result, true, None);
        *fixture.adapter.next_remote.borrow_mut() = Some(remote);
        state
    }

    #[test]
    fn create_characteristic_create_gatt_service_already_exists() {
        let mut fixture = fixture();
        let state = create_with_service(&mut fixture, true);

        // First time, the browser process creates the service.
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(fixture.adapter.create_calls.get(), 1);
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateLocalGattService.Result",
                1
            ),
            1
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateCharacteristic.Result",
                1
            ),
            1
        );

        // Second time, the service exists, so the browser process is not called.
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid2(),
            true,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(fixture.adapter.create_calls.get(), 1);
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateLocalGattService.Result",
                1
            ),
            1
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateCharacteristic.Result",
                1
            ),
            2
        );
        assert_eq!(state.characteristic_uuids.borrow().len(), 2);
    }

    #[test]
    fn create_characteristic_success() {
        let mut fixture = fixture();
        create_with_service(&mut fixture, true);

        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateLocalGattService.Result",
                1
            ),
            1
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateCharacteristic.Result",
                1
            ),
            1
        );
    }

    #[test]
    fn create_characteristic_failure() {
        let mut fixture = fixture();
        create_with_service(&mut fixture, false);

        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            false,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateLocalGattService.Result",
                1
            ),
            1
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateCharacteristic.Result",
                0
            ),
            1
        );
    }

    #[test]
    fn create_characteristic_create_characteristic_already_exists() {
        let mut fixture = fixture();
        let state = create_with_service(&mut fixture, true);

        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(state.characteristic_uuids.borrow().len(), 1);

        // The second call returns the existing characteristic.
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(state.characteristic_uuids.borrow().len(), 1);
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateLocalGattService.Result",
                1
            ),
            1
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.CreateCharacteristic.Result",
                1
            ),
            1
        );
    }

    #[test]
    fn update_characteristic_failure_if_characteristic_doesnt_exist() {
        let mut fixture = fixture();
        call_update_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            false,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.UpdateCharacteristic.Result",
                0
            ),
            1
        );
    }

    #[test]
    fn update_characteristic_read_characteristic_request_success() {
        let mut fixture = fixture();
        create_with_service(&mut fixture, true);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        call_update_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.UpdateCharacteristic.Result",
                1
            ),
            1
        );

        let read =
            fixture
                .server
                .on_local_characteristic_read(&characteristic_uuid1(), &service_id(), 0);
        assert_eq!(
            read,
            LocalCharacteristicReadResult::Data(NEW_CHARACTERISTIC_VALUE.to_vec())
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.OnLocalCharacteristicRead.Result",
                1
            ),
            1
        );
    }

    #[test]
    fn update_characteristic_read_characteristic_request_failure_if_characteristic_doesnt_support_read(
    ) {
        let mut fixture = fixture();
        create_with_service(&mut fixture, true);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Write,
            Property::Write,
        );

        call_update_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Write,
            Property::Write,
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.UpdateCharacteristic.Result",
                1
            ),
            1
        );

        let read =
            fixture
                .server
                .on_local_characteristic_read(&characteristic_uuid1(), &service_id(), 0);
        assert_eq!(
            read,
            LocalCharacteristicReadResult::ErrorCode(GattErrorCode::NotPermitted)
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.OnLocalCharacteristicRead.Result",
                0
            ),
            1
        );
    }

    #[test]
    fn update_characteristic_read_characteristic_request_failure_if_read_request_for_value_doesnt_exist(
    ) {
        let mut fixture = fixture();
        create_with_service(&mut fixture, true);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        let read =
            fixture
                .server
                .on_local_characteristic_read(&characteristic_uuid1(), &service_id(), 0);
        assert_eq!(
            read,
            LocalCharacteristicReadResult::ErrorCode(GattErrorCode::NotSupported)
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.OnLocalCharacteristicRead.Result",
                0
            ),
            1
        );
    }

    #[test]
    fn stop() {
        let mut fixture = fixture();
        let destroyed = Rc::new(Cell::new(false));
        let destroyed_in_remote = Rc::clone(&destroyed);
        let (_state, remote) = remote(
            true,
            true,
            Some(Box::new(move || destroyed_in_remote.set(true))),
        );
        *fixture.adapter.next_remote.borrow_mut() = Some(remote);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        // Stop destroys the services, and with them the remotes.
        fixture.server.stop();
        assert!(destroyed.get());
    }

    #[test]
    fn register_success() {
        let mut fixture = fixture();
        create_with_service(&mut fixture, true);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        let result = Rc::new(Cell::new(None));
        let result_in_callback = Rc::clone(&result);
        fixture
            .server
            .register_gatt_services(Box::new(move |success| {
                result_in_callback.set(Some(success))
            }));
        assert_eq!(result.get(), Some(true));
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.RegisterGattServices.Result",
                1
            ),
            1
        );
    }

    #[test]
    fn register_failure() {
        let mut fixture = fixture();
        let (_state, remote) = remote(true, false, None);
        *fixture.adapter.next_remote.borrow_mut() = Some(remote);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        let result = Rc::new(Cell::new(None));
        let result_in_callback = Rc::clone(&result);
        fixture
            .server
            .register_gatt_services(Box::new(move |success| {
                result_in_callback.set(Some(success))
            }));
        assert_eq!(result.get(), Some(false));
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.RegisterGattServices.Result",
                0
            ),
            1
        );
        assert_eq!(
            fixture.histograms.count(
                "Nearby.Connections.BleV2.GattServer.RegisterGattService.FailureReason",
                GattErrorCode::Failed as i64
            ),
            1
        );
    }

    #[test]
    fn mojo_gatt_service_disconnect() {
        let mut fixture = fixture();
        let (_state, remote) = remote(true, false, None);
        *fixture.adapter.next_remote.borrow_mut() = Some(remote);
        let destroyed = Rc::new(Cell::new(false));
        let destroyed_in_factory = Rc::clone(&destroyed);
        *fixture.factory.next_destroyed.borrow_mut() =
            Some(Box::new(move || destroyed_in_factory.set(true)));

        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        // The remote went away: the service is removed and destroyed.
        fixture
            .server
            .on_gatt_service_disconnected(&nearby(&service_id()));
        assert!(destroyed.get());
    }

    #[test]
    fn update_characteristic_read_characteristic_request_success_partial_buffer_reads() {
        let mut fixture = fixture();
        create_with_service(&mut fixture, true);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );
        call_update_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        let read = fixture.server.on_local_characteristic_read(
            &characteristic_uuid1(),
            &service_id(),
            PARTIAL_BUFFER_OFFSET,
        );
        assert_eq!(
            read,
            LocalCharacteristicReadResult::Data(
                NEW_CHARACTERISTIC_VALUE[PARTIAL_BUFFER_OFFSET as usize..].to_vec()
            )
        );
    }

    #[test]
    fn update_characteristic_read_characteristic_request_failure_if_invalid_offset() {
        let mut fixture = fixture();
        create_with_service(&mut fixture, true);
        call_create_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );
        call_update_characteristic(
            &mut fixture,
            &characteristic_uuid1(),
            true,
            Permission::Read,
            Property::Read,
        );

        let read =
            fixture
                .server
                .on_local_characteristic_read(&characteristic_uuid1(), &service_id(), 10);
        assert_eq!(
            read,
            LocalCharacteristicReadResult::ErrorCode(GattErrorCode::InvalidLength)
        );
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/gatt_service.h` and `.cc` (namespace
//! `bluetooth`): the service that serves one local GATT service for a Mojo
//! client, and reports its reads to the client's observer.
//!
//! The C++ class is a `mojom::GattService` and a
//! `BluetoothLocalGattService::Delegate`, and its Mojo pipes and adapter are
//! given by the caller. This port takes the calls it needs as traits:
//! [`GattServiceAdapter`] for the adapter's `CreateLocalGattService` and
//! `GetGattService`, [`LocalGattServiceHandle`] for the platform service, and
//! [`GattServiceObserver`] for the Mojo observer. The Mojo pipe handling is
//! replaced by explicit calls: the caller invokes [`GattService::on_mojo_disconnect`]
//! where the C++ disconnect handler runs.
//!
//! The delegate of the platform service is not passed in: the adapter of this
//! tree has no delegate parameter, so the `Delegate` methods are inherent
//! methods, which the caller invokes.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use chromium_mojom::device::bluetooth::public::mojom::adapter::{
    GattServiceObserver, LocalCharacteristicReadResult,
};
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{Permissions, Properties};
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `std::string_view GattErrorCodeToString(...)` in the anonymous namespace.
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

/// The platform local GATT service that [`GattService`] owns through the
/// adapter: the calls of `BluetoothLocalGattService` that the class makes.
pub trait LocalGattServiceHandle {
    /// `CreateCharacteristic(uuid, properties, permissions)`: whether the
    /// characteristic was created. The C++ returns the characteristic, which
    /// this class only checks for a missing characteristic.
    fn create_characteristic(
        &self,
        uuid: &BluetoothUuid,
        properties: Properties,
        permissions: Permissions,
    ) -> bool;

    /// `Register(callback, error_callback)`.
    fn register(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce(GattErrorCode)>);

    /// `Delete()`.
    fn delete(&self);
}

/// The adapter calls of [`GattService`].
pub trait GattServiceAdapter {
    /// `CreateLocalGattService(uuid, is_primary, this)->GetIdentifier()`.
    /// `None` when the adapter creates no service.
    fn create_local_gatt_service(&self, uuid: &BluetoothUuid, is_primary: bool) -> Option<String>;

    /// `GetGattService(identifier)`: `None` when no service has that identifier.
    fn get_gatt_service(&self, identifier: &str) -> Option<Rc<dyn LocalGattServiceHandle>>;
}

/// The reply of an observer read, as `mojom::LocalCharacteristicReadResult`
/// is read by `OnLocalCharacteristicReadResponse`.
pub type ReadResponse = Box<dyn FnOnce(Option<GattErrorCode>, Vec<u8>)>;

/// The callback that runs once the service is invalidated.
pub type InvalidatedCallback = Box<dyn FnOnce(BluetoothUuid)>;

/// `GattService`.
pub struct GattService<A: GattServiceAdapter> {
    /// `on_gatt_service_invalidated_`. Run once, by [`Self::on_mojo_disconnect`].
    on_gatt_service_invalidated: RefCell<Option<InvalidatedCallback>>,
    /// `service_id_`.
    service_id: BluetoothUuid,
    /// `gatt_service_identifier_`. `None` when the adapter created no service.
    gatt_service_identifier: Option<String>,
    /// `characteristic_uuids_`: the UUIDs created through [`Self::create_characteristic`].
    characteristic_uuids: RefCell<HashSet<String>>,
    /// `observer_remote_`.
    observer: Rc<dyn GattServiceObserver>,
    /// `adapter_`.
    adapter: A,
}

impl<A: GattServiceAdapter> GattService<A> {
    /// `GattService(pending_gatt_service_receiver, pending_observer_remote,
    /// service_id, adapter, on_gatt_service_invalidated)`. The Mojo receiver is
    /// not bound here, see the module documentation.
    pub fn new(
        observer: Rc<dyn GattServiceObserver>,
        service_id: BluetoothUuid,
        adapter: A,
        on_gatt_service_invalidated: InvalidatedCallback,
    ) -> Self {
        let gatt_service_identifier = adapter.create_local_gatt_service(&service_id, true);
        Self {
            on_gatt_service_invalidated: RefCell::new(Some(on_gatt_service_invalidated)),
            service_id,
            gatt_service_identifier,
            characteristic_uuids: RefCell::new(HashSet::new()),
            observer,
            adapter,
        }
    }

    /// The platform service, `adapter_->GetGattService(gatt_service_identifier_)`.
    fn service(&self) -> Option<Rc<dyn LocalGattServiceHandle>> {
        let identifier = self.gatt_service_identifier.as_deref()?;
        self.adapter.get_gatt_service(identifier)
    }

    /// `CreateCharacteristic(uuid, permissions, properties, callback)`.
    pub fn create_characteristic(
        &self,
        characteristic_uuid: &BluetoothUuid,
        permissions: Permissions,
        properties: Properties,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let Some(service) = self.service() else {
            // The C++ logs that the local GATT service does not exist.
            callback(false);
            return;
        };
        if !service.create_characteristic(characteristic_uuid, properties, permissions) {
            callback(false);
            return;
        }
        self.characteristic_uuids
            .borrow_mut()
            .insert(characteristic_uuid.canonical_value().to_string());
        callback(true);
    }

    /// `Register(callback)`. The callback gets the error code, `None` on success.
    pub fn register(&self, callback: Box<dyn FnOnce(Option<GattErrorCode>)>) {
        let Some(service) = self.service() else {
            // The C++ logs that the local GATT service was destroyed.
            callback(Some(GattErrorCode::Failed));
            return;
        };
        // `base::SplitOnceCallback`: only one of the two callbacks runs.
        let shared = Rc::new(RefCell::new(Some(callback)));
        let on_success = Rc::clone(&shared);
        let on_error = shared;
        service.register(
            Box::new(move || {
                // `OnRegisterSuccess`.
                let callback = on_success.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(None);
                }
            }),
            Box::new(move |error_code| {
                // `OnRegisterFailure`.
                let callback = on_error.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(Some(error_code));
                }
            }),
        );
    }

    /// `Delegate::OnCharacteristicReadRequest`: the observer reads the
    /// characteristic, and `callback` gets its answer.
    ///
    /// # Panics
    ///
    /// Panics when the characteristic was not created through
    /// [`Self::create_characteristic`], as the C++ `CHECK` does.
    pub fn on_characteristic_read_request(
        &self,
        device: DeviceInfo,
        characteristic_uuid: &BluetoothUuid,
        offset: i32,
        callback: ReadResponse,
    ) {
        assert!(
            self.characteristic_uuids
                .borrow()
                .contains(characteristic_uuid.canonical_value()),
            "the characteristic was created by this service"
        );
        let uuid = chromium_mojom::device::bluetooth::public::mojom::uuid::UUID {
            uuid: characteristic_uuid.canonical_value().to_string(),
        };
        let service_uuid = chromium_mojom::device::bluetooth::public::mojom::uuid::UUID {
            uuid: self.service_id.canonical_value().to_string(),
        };
        // The C++ `int` offset is passed as the `uint32_t` of the mojom
        // message, so a negative offset wraps, as in C++.
        let offset = offset as u32;
        self.observer.on_local_characteristic_read(
            device,
            uuid,
            service_uuid,
            offset,
            Box::new(move |read_result| {
                on_local_characteristic_read_response(read_result, callback)
            }),
        );
    }

    /// `Delegate::OnCharacteristicWriteRequest`: NOTIMPLEMENTED in the C++, so
    /// nothing happens and no callback runs.
    pub fn on_characteristic_write_request(&self) {}

    /// `Delegate::OnCharacteristicPrepareWriteRequest`: NOTIMPLEMENTED in the C++.
    pub fn on_characteristic_prepare_write_request(&self) {}

    /// `Delegate::OnDescriptorReadRequest`: NOTIMPLEMENTED in the C++.
    pub fn on_descriptor_read_request(&self) {}

    /// `Delegate::OnDescriptorWriteRequest`: NOTIMPLEMENTED in the C++.
    pub fn on_descriptor_write_request(&self) {}

    /// `Delegate::OnNotificationsStart`: NOTIMPLEMENTED in the C++.
    pub fn on_notifications_start(&self) {}

    /// `Delegate::OnNotificationsStop`: NOTIMPLEMENTED in the C++.
    pub fn on_notifications_stop(&self) {}

    /// `OnMojoDisconnect()`. Deletes the platform service when it still
    /// exists, then reports the invalidation with the service id. The C++ runs
    /// the invalidation last, because the owner destroys this object then.
    pub fn on_mojo_disconnect(&self) {
        // The C++ logs when the local GATT service does not exist.
        if let Some(service) = self.service() {
            service.delete();
        }
        let callback = self.on_gatt_service_invalidated.borrow_mut().take();
        if let Some(callback) = callback {
            callback(self.service_id.clone());
        }
    }
}

/// `OnLocalCharacteristicReadResponse(callback, read_result)`: an error code
/// is passed on with an empty value, and data is passed with no error.
fn on_local_characteristic_read_response(
    read_result: LocalCharacteristicReadResult,
    callback: ReadResponse,
) {
    match read_result {
        LocalCharacteristicReadResult::ErrorCode(error_code) => {
            // The C++ logs the error. The mojom enum is converted with the
            // traits of `gatt_service_mojom_traits`.
            let error_code = crate::public_mojom::gatt_service_mojom_traits::from_mojom(error_code);
            callback(Some(error_code), Vec::new());
        }
        LocalCharacteristicReadResult::Data(data) => callback(None, data),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
    use device_bluetooth_s1::bluetooth_gatt_characteristic::{
        PERMISSION_READ, PERMISSION_WRITE, PROPERTY_READ, PROPERTY_WRITE,
    };

    use super::*;
    use crate::public_mojom::gatt_service_mojom_traits::to_mojom;

    /// `kServiceId`: the identifier and the UUID of the service of the tests.
    const SERVICE_ID: &str = "12345678-1234-5678-9abc-def123456789";
    /// `kCharacteristicUuid`.
    const CHARACTERISTIC_UUID: &str = "00001101-0000-1000-8000-00805f9b34fb";

    /// The platform local GATT service of the tests. It records the
    /// characteristics that were created, and has the settings of the tests.
    struct FakeService {
        /// `should_create_local_gatt_characteristic_succeed_`.
        should_create: Cell<bool>,
        /// `set_should_registration_succeed_`.
        should_register: Cell<bool>,
        /// `deleted_`.
        deleted: Cell<bool>,
        /// The created characteristics: properties and permissions, by UUID.
        characteristics: RefCell<BTreeMap<String, (Properties, Permissions)>>,
    }

    impl FakeService {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                should_create: Cell::new(true),
                should_register: Cell::new(true),
                deleted: Cell::new(false),
                characteristics: RefCell::new(BTreeMap::new()),
            })
        }

        /// `GetCharacteristic(uuid)`: the settings of a created characteristic.
        fn characteristic(&self, uuid: &str) -> Option<(Properties, Permissions)> {
            self.characteristics.borrow().get(uuid).copied()
        }
    }

    impl LocalGattServiceHandle for FakeService {
        fn create_characteristic(
            &self,
            uuid: &BluetoothUuid,
            properties: Properties,
            permissions: Permissions,
        ) -> bool {
            if !self.should_create.get() {
                return false;
            }
            self.characteristics.borrow_mut().insert(
                uuid.canonical_value().to_string(),
                (properties, permissions),
            );
            true
        }

        fn register(
            &self,
            callback: Box<dyn FnOnce()>,
            error_callback: Box<dyn FnOnce(GattErrorCode)>,
        ) {
            if self.should_register.get() {
                callback();
            } else {
                error_callback(GattErrorCode::Failed);
            }
        }

        fn delete(&self) {
            self.deleted.set(true);
        }
    }

    /// The adapter of the tests. It creates the service with
    /// [`SERVICE_ID`], and `GetGattService` returns `service`.
    struct FakeAdapter {
        /// The service that `GetGattService` returns. `None` simulates a
        /// platform service that was destroyed.
        service: RefCell<Option<Rc<FakeService>>>,
        /// The number of `CreateLocalGattService` calls.
        created: Cell<usize>,
    }

    impl GattServiceAdapter for Rc<FakeAdapter> {
        fn create_local_gatt_service(
            &self,
            _uuid: &BluetoothUuid,
            _is_primary: bool,
        ) -> Option<String> {
            self.created.set(self.created.get() + 1);
            Some(SERVICE_ID.to_string())
        }

        fn get_gatt_service(&self, identifier: &str) -> Option<Rc<dyn LocalGattServiceHandle>> {
            if identifier != SERVICE_ID {
                return None;
            }
            let service: Rc<FakeService> = self.service.borrow().clone()?;
            let handle: Rc<dyn LocalGattServiceHandle> = service;
            Some(handle)
        }
    }

    /// The Mojo observer of the tests. It answers each read with `answer`.
    struct FakeObserver {
        /// The answer to a read: the data, or the error code.
        answer: RefCell<Result<Vec<u8>, GattErrorCode>>,
        /// The number of reads.
        reads: Cell<usize>,
        /// The offset of the last read.
        last_offset: Cell<Option<u32>>,
    }

    impl GattServiceObserver for FakeObserver {
        fn on_local_characteristic_read(
            &self,
            _remote_device: DeviceInfo,
            _characteristic_uuid: UUID,
            _service_uuid: UUID,
            offset: u32,
            callback: Box<dyn FnOnce(LocalCharacteristicReadResult)>,
        ) {
            self.reads.set(self.reads.get() + 1);
            self.last_offset.set(Some(offset));
            let answer = self.answer.borrow().clone();
            let result = match answer {
                Ok(data) => LocalCharacteristicReadResult::Data(data),
                Err(error_code) => LocalCharacteristicReadResult::ErrorCode(to_mojom(error_code)),
            };
            callback(result);
        }
    }

    /// The reply of a read request: the error code and the value.
    type ReadReply = (Option<GattErrorCode>, Vec<u8>);

    /// The state of one test: the service, its fakes, and what it reported.
    struct Fixture {
        adapter: Rc<FakeAdapter>,
        platform: Rc<FakeService>,
        observer: Rc<FakeObserver>,
        service: GattService<Rc<FakeAdapter>>,
        /// The identifiers that `on_gatt_service_invalidated` reported.
        invalidated: Rc<RefCell<Vec<BluetoothUuid>>>,
    }

    impl Fixture {
        /// `GattServiceTest::SetUp`: the service is created with its adapter and
        /// observer. No platform service is returned yet.
        fn new() -> Self {
            let adapter = Rc::new(FakeAdapter {
                service: RefCell::new(None),
                created: Cell::new(0),
            });
            let platform = FakeService::new();
            let observer = Rc::new(FakeObserver {
                answer: RefCell::new(Ok(Vec::new())),
                reads: Cell::new(0),
                last_offset: Cell::new(None),
            });
            let invalidated = Rc::new(RefCell::new(Vec::new()));
            let invalidated_in_callback = Rc::clone(&invalidated);
            let observer_dyn: Rc<dyn GattServiceObserver> = observer.clone();
            let service = GattService::new(
                observer_dyn,
                BluetoothUuid::new(SERVICE_ID),
                Rc::clone(&adapter),
                Box::new(move |service_id| {
                    invalidated_in_callback.borrow_mut().push(service_id);
                }),
            );
            Self {
                adapter,
                platform,
                observer,
                service,
                invalidated,
            }
        }

        /// `ON_CALL(GetGattService).WillByDefault(Return(fake))`.
        fn attach_platform_service(&self) {
            *self.adapter.service.borrow_mut() = Some(Rc::clone(&self.platform));
        }

        /// `CallCreateCharacteristic`: creates the characteristic, with the
        /// platform service present or destroyed, and returns the result. The
        /// characteristic exists in the platform service exactly when the call
        /// succeeded.
        fn create_characteristic(
            &self,
            gatt_service_exists: bool,
            permissions: Permissions,
            properties: Properties,
        ) -> bool {
            if gatt_service_exists {
                self.attach_platform_service();
            } else {
                *self.adapter.service.borrow_mut() = None;
            }
            let result: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
            let result_in_callback = Rc::clone(&result);
            self.service.create_characteristic(
                &BluetoothUuid::new(CHARACTERISTIC_UUID),
                permissions,
                properties,
                Box::new(move |success| result_in_callback.set(Some(success))),
            );
            let success = result.get().expect("the callback ran");
            assert_eq!(
                success,
                self.platform.characteristic(CHARACTERISTIC_UUID).is_some()
            );
            success
        }

        /// One read request of the characteristic, with `offset`. Returns the
        /// error code and the value that the callback got.
        fn read(&self, offset: i32) -> (Option<GattErrorCode>, Vec<u8>) {
            let reply: Rc<RefCell<Option<ReadReply>>> = Rc::new(RefCell::new(None));
            let reply_in_callback = Rc::clone(&reply);
            self.service.on_characteristic_read_request(
                DeviceInfo::default(),
                &BluetoothUuid::new(CHARACTERISTIC_UUID),
                offset,
                Box::new(move |error_code, value| {
                    *reply_in_callback.borrow_mut() = Some((error_code, value));
                }),
            );
            let answer = reply.borrow_mut().take();
            answer.expect("the callback ran")
        }
    }

    /// `CreateGattServiceOnConstruction`: the platform service is created once.
    #[test]
    fn create_gatt_service_on_construction() {
        let fx = Fixture::new();
        assert_eq!(fx.adapter.created.get(), 1);
    }

    /// `CreateCharacteristic_FailureIfGattServiceIsDestroyed`.
    #[test]
    fn create_characteristic_failure_if_gatt_service_is_destroyed() {
        let fx = Fixture::new();
        assert!(!fx.create_characteristic(false, PERMISSION_READ, PROPERTY_READ));
    }

    /// `CreateCharacteristic_FailureIfCreateGattCharacteristicFails`: the
    /// service is destroyed, as in the C++ test. A platform service that
    /// refuses the characteristic fails too.
    #[test]
    fn create_characteristic_failure_if_create_gatt_characteristic_fails() {
        let fx = Fixture::new();
        assert!(!fx.create_characteristic(false, PERMISSION_READ, PROPERTY_READ));
        fx.platform.should_create.set(false);
        assert!(!fx.create_characteristic(true, PERMISSION_READ, PROPERTY_READ));
    }

    /// `CreateCharacteristic_SuccessIfCreated`.
    #[test]
    fn create_characteristic_success_if_created() {
        let fx = Fixture::new();
        assert!(fx.create_characteristic(true, PERMISSION_READ, PROPERTY_READ));
    }

    /// `CreateCharacteristic_Success_MultiplePermissionsAndProperties`: the
    /// settings are passed on as they are.
    #[test]
    fn create_characteristic_success_multiple_permissions_and_properties() {
        let fx = Fixture::new();
        let permissions = PERMISSION_READ | PERMISSION_WRITE;
        let properties = PROPERTY_READ | PROPERTY_WRITE;
        assert!(fx.create_characteristic(true, permissions, properties));
        assert_eq!(
            fx.platform.characteristic(CHARACTERISTIC_UUID),
            Some((properties, permissions))
        );
    }

    /// `OnReadCharacteristic_Success`: the observer's data reaches the callback
    /// with no error, and the offset is passed on.
    #[test]
    fn on_read_characteristic_success() {
        let fx = Fixture::new();
        assert!(fx.create_characteristic(true, PERMISSION_READ, PROPERTY_READ));
        *fx.observer.answer.borrow_mut() = Ok(vec![0x01, 0x02, 0x03]);
        let (error_code, value) = fx.read(0);
        assert_eq!(error_code, None);
        assert_eq!(value, vec![0x01, 0x02, 0x03]);
        assert_eq!(fx.observer.reads.get(), 1);
        assert_eq!(fx.observer.last_offset.get(), Some(0));
    }

    /// `OnReadCharacteristic_Failure`: the error code reaches the callback with
    /// an empty value.
    #[test]
    fn on_read_characteristic_failure() {
        let fx = Fixture::new();
        assert!(fx.create_characteristic(true, PERMISSION_READ, PROPERTY_READ));
        *fx.observer.answer.borrow_mut() = Err(GattErrorCode::Failed);
        let (error_code, value) = fx.read(0);
        assert_eq!(error_code, Some(GattErrorCode::Failed));
        assert!(value.is_empty());
        assert_eq!(fx.observer.reads.get(), 1);
    }

    /// A negative offset is passed on as the C++ `int` to `uint32_t`
    /// conversion does, so it wraps. Not a C++ test.
    #[test]
    fn negative_offset_wraps_as_in_cpp() {
        let fx = Fixture::new();
        assert!(fx.create_characteristic(true, PERMISSION_READ, PROPERTY_READ));
        *fx.observer.answer.borrow_mut() = Ok(Vec::new());
        let _ = fx.read(-1);
        assert_eq!(fx.observer.last_offset.get(), Some(u32::MAX));
    }

    /// `MojoDisconnect_GattServiceRemote`: the disconnect deletes the platform
    /// service and reports the service id. The C++ test resets the
    /// `GattService` remote, which runs the same disconnect handler.
    #[test]
    fn mojo_disconnect_gatt_service_remote() {
        let fx = Fixture::new();
        fx.attach_platform_service();
        fx.service.on_mojo_disconnect();
        assert_eq!(
            *fx.invalidated.borrow(),
            vec![BluetoothUuid::new(SERVICE_ID)]
        );
        assert!(fx.platform.deleted.get());
    }

    /// `MojoDisconnect_GattServiceObserverRemote`: the observer's disconnect
    /// runs the same handler as the service's.
    #[test]
    fn mojo_disconnect_gatt_service_observer_remote() {
        let fx = Fixture::new();
        fx.attach_platform_service();
        fx.service.on_mojo_disconnect();
        assert_eq!(
            *fx.invalidated.borrow(),
            vec![BluetoothUuid::new(SERVICE_ID)]
        );
        assert!(fx.platform.deleted.get());
    }

    /// `Register_Success`: the callback gets no error.
    #[test]
    fn register_success() {
        let fx = Fixture::new();
        fx.attach_platform_service();
        fx.platform.should_register.set(true);
        let reply: Rc<RefCell<Option<Option<GattErrorCode>>>> = Rc::new(RefCell::new(None));
        let reply_in_callback = Rc::clone(&reply);
        fx.service.register(Box::new(move |error_code| {
            *reply_in_callback.borrow_mut() = Some(error_code);
        }));
        assert_eq!(*reply.borrow(), Some(None));
    }

    /// `Register_Failure`: the callback gets the error code.
    #[test]
    fn register_failure() {
        let fx = Fixture::new();
        fx.attach_platform_service();
        fx.platform.should_register.set(false);
        let reply: Rc<RefCell<Option<Option<GattErrorCode>>>> = Rc::new(RefCell::new(None));
        let reply_in_callback = Rc::clone(&reply);
        fx.service.register(Box::new(move |error_code| {
            *reply_in_callback.borrow_mut() = Some(error_code);
        }));
        assert_eq!(*reply.borrow(), Some(Some(GattErrorCode::Failed)));
    }

    /// `GattErrorCodeToString` gives the text of every error code.
    #[test]
    fn error_code_strings() {
        assert_eq!(gatt_error_code_to_string(GattErrorCode::Unknown), "Unknown");
        assert_eq!(
            gatt_error_code_to_string(GattErrorCode::InProgress),
            "In Progress"
        );
        assert_eq!(
            gatt_error_code_to_string(GattErrorCode::InvalidLength),
            "Invalid Length"
        );
        assert_eq!(
            gatt_error_code_to_string(GattErrorCode::NotPermitted),
            "Not Permitted"
        );
        assert_eq!(
            gatt_error_code_to_string(GattErrorCode::NotAuthorized),
            "Not Authorized"
        );
        assert_eq!(
            gatt_error_code_to_string(GattErrorCode::NotPaired),
            "Not Paired"
        );
        assert_eq!(
            gatt_error_code_to_string(GattErrorCode::NotSupported),
            "Not Supported"
        );
    }
}

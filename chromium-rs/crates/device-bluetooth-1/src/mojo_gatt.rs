// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The local GATT service of the Mojo `bluetooth::Adapter`:
//! `CreateLocalGattService()` in `device/bluetooth/adapter.cc`, with the
//! `bluetooth::GattService` object of `device/bluetooth/gatt_service.cc`.
//!
//! The object itself is [`device_bluetooth_s10::gatt_service::GattService`],
//! which takes the platform adapter through [`PlatformBridge`]. This module
//! binds it to a Mojo pipe ([`GattServiceObject`]), connects its observer
//! remote ([`RemoteObserver`]), and keeps it in the map of the adapter. The
//! service is removed from the map when its Mojo remote disconnects, as
//! `OnGattServiceInvalidated()` does.
//!
//! The replies are posted to the task queue, as the other replies of the Mojo
//! adapter are.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{self, PendingRemote, Remote};
use chromium_mojom::device::bluetooth::public::mojom::adapter::{
    GattService as MojomGattService, GattServiceObserver as MojomGattServiceObserver,
    LocalCharacteristicReadResult,
};
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use chromium_mojom::device::bluetooth::public::mojom::gatt_characteristic_permissions::GattCharacteristicPermissions;
use chromium_mojom::device::bluetooth::public::mojom::gatt_characteristic_properties::GattCharacteristicProperties;
use chromium_mojom::device::bluetooth::public::mojom::gatt_service_error_code::GattServiceErrorCode;
use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    Permissions, Properties, PERMISSION_NONE, PERMISSION_READ, PERMISSION_READ_ENCRYPTED,
    PERMISSION_READ_ENCRYPTED_AUTHENTICATED, PERMISSION_WRITE, PERMISSION_WRITE_ENCRYPTED,
    PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED, PROPERTY_AUTHENTICATED_SIGNED_WRITES,
    PROPERTY_BROADCAST, PROPERTY_EXTENDED_PROPERTIES, PROPERTY_INDICATE, PROPERTY_NONE,
    PROPERTY_NOTIFY, PROPERTY_READ, PROPERTY_READ_ENCRYPTED, PROPERTY_READ_ENCRYPTED_AUTHENTICATED,
    PROPERTY_RELIABLE_WRITE, PROPERTY_WRITABLE_AUXILIARIES, PROPERTY_WRITE,
    PROPERTY_WRITE_ENCRYPTED, PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED,
    PROPERTY_WRITE_WITHOUT_RESPONSE,
};
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s10::gatt_service::{
    GattService, GattServiceAdapter, InvalidatedCallback, LocalGattServiceHandle,
};
use device_bluetooth_s10::public_mojom::gatt_service_mojom_traits::to_mojom;

use crate::adapter::SharedAdapter;
use crate::gatt::LocalGattService;
use crate::mojo_adapter::{Adapter, AdvertisementDataBuilder, MojoDevice};
use crate::platform::Platform;

/// The reply of `CreateLocalGattService()`: the client's remote, or nothing.
pub(crate) type GattServiceReply = Box<dyn FnOnce(Option<PendingRemote<dyn MojomGattService>>)>;

/// The `GattService` object of one local service, as the adapter keeps it.
pub(crate) type LocalService<P> = GattService<PlatformBridge<P>>;

/// The calls that [`GattService`] makes on the platform adapter:
/// `CreateLocalGattService()` and `GetGattService()` of `BluetoothAdapter`.
pub(crate) struct PlatformBridge<P: Platform + 'static> {
    adapter: SharedAdapter<P>,
}

impl<P: Platform + 'static> GattServiceAdapter for PlatformBridge<P> {
    fn create_local_gatt_service(&self, uuid: &BluetoothUuid, is_primary: bool) -> Option<String> {
        let service = self
            .adapter
            .borrow_mut()
            .platform_mut()
            .create_local_gatt_service(uuid.canonical_value(), is_primary)?;
        Some(service.identifier())
    }

    fn get_gatt_service(&self, identifier: &str) -> Option<Rc<dyn LocalGattServiceHandle>> {
        let service = self
            .adapter
            .borrow()
            .platform()
            .get_gatt_service(identifier)?;
        Some(Rc::new(ServiceHandle(service)))
    }
}

/// A platform local service, seen as the calls of [`GattService`].
struct ServiceHandle(Rc<dyn LocalGattService>);

impl LocalGattServiceHandle for ServiceHandle {
    fn create_characteristic(
        &self,
        uuid: &BluetoothUuid,
        properties: Properties,
        permissions: Permissions,
    ) -> bool {
        self.0
            .create_characteristic(uuid.canonical_value(), properties, permissions)
    }

    fn register(
        &self,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(GattErrorCode)>,
    ) {
        self.0.register_with_error_code(callback, error_callback);
    }

    fn delete(&self) {
        self.0.delete();
    }
}

/// The observer of a [`GattService`]: a Mojo remote of
/// `bluetooth::mojom::GattServiceObserver`. Each call is posted to the remote.
struct RemoteObserver(Remote<dyn MojomGattServiceObserver>);

impl MojomGattServiceObserver for RemoteObserver {
    fn on_local_characteristic_read(
        &self,
        remote_device: DeviceInfo,
        characteristic_uuid: UUID,
        service_uuid: UUID,
        offset: u32,
        callback: Box<dyn FnOnce(LocalCharacteristicReadResult)>,
    ) {
        self.0.call(move |observer| {
            observer.on_local_characteristic_read(
                remote_device,
                characteristic_uuid,
                service_uuid,
                offset,
                callback,
            );
        });
    }
}

/// The Mojo `bluetooth::GattService` of one local service. It forwards the
/// calls of the client to the [`GattService`] that the adapter keeps.
struct GattServiceObject<P: Platform + 'static> {
    service: Rc<LocalService<P>>,
}

impl<P: Platform + 'static> MojomGattService for GattServiceObject<P> {
    fn create_characteristic(
        &self,
        characteristic_uuid: UUID,
        permissions: GattCharacteristicPermissions,
        properties: GattCharacteristicProperties,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let uuid = BluetoothUuid::new(characteristic_uuid.uuid.as_bytes());
        self.service.create_characteristic(
            &uuid,
            permissions_from_mojom(&permissions),
            properties_from_mojom(&properties),
            callback,
        );
    }

    fn register(&self, callback: Box<dyn FnOnce(Option<GattServiceErrorCode>)>) {
        self.service
            .register(Box::new(move |error_code: Option<GattErrorCode>| {
                callback(error_code.map(to_mojom));
            }));
    }
}

/// `mojo::StructTraits<GattCharacteristicPropertiesDataView, Properties>::Read`:
/// each set field adds its `PROPERTY_` bit.
fn properties_from_mojom(input: &GattCharacteristicProperties) -> Properties {
    let flags = [
        (input.broadcast, PROPERTY_BROADCAST),
        (input.read, PROPERTY_READ),
        (
            input.write_without_response,
            PROPERTY_WRITE_WITHOUT_RESPONSE,
        ),
        (input.write, PROPERTY_WRITE),
        (input.notify, PROPERTY_NOTIFY),
        (input.indicate, PROPERTY_INDICATE),
        (
            input.authenticated_signed_writes,
            PROPERTY_AUTHENTICATED_SIGNED_WRITES,
        ),
        (input.extended_properties, PROPERTY_EXTENDED_PROPERTIES),
        (input.reliable_write, PROPERTY_RELIABLE_WRITE),
        (input.writable_auxiliaries, PROPERTY_WRITABLE_AUXILIARIES),
        (input.read_encrypted, PROPERTY_READ_ENCRYPTED),
        (input.write_encrypted, PROPERTY_WRITE_ENCRYPTED),
        (
            input.read_encrypted_authenticated,
            PROPERTY_READ_ENCRYPTED_AUTHENTICATED,
        ),
        (
            input.write_encrypted_authenticated,
            PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED,
        ),
    ];
    let mut bits = PROPERTY_NONE;
    for (set, bit) in flags {
        if set {
            bits |= bit;
        }
    }
    bits
}

/// `mojo::StructTraits<GattCharacteristicPermissionsDataView, Permissions>::Read`:
/// each set field adds its `PERMISSION_` bit.
fn permissions_from_mojom(input: &GattCharacteristicPermissions) -> Permissions {
    let flags = [
        (input.read, PERMISSION_READ),
        (input.write, PERMISSION_WRITE),
        (input.read_encrypted, PERMISSION_READ_ENCRYPTED),
        (input.write_encrypted, PERMISSION_WRITE_ENCRYPTED),
        (
            input.read_encrypted_authenticated,
            PERMISSION_READ_ENCRYPTED_AUTHENTICATED,
        ),
        (
            input.write_encrypted_authenticated,
            PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED,
        ),
    ];
    let mut bits = PERMISSION_NONE;
    for (set, bit) in flags {
        if set {
            bits |= bit;
        }
    }
    bits
}

impl<P: Platform + 'static> Adapter<P>
where
    P::Device: MojoDevice,
    P::AdvertisementData: AdvertisementDataBuilder,
{
    /// `CreateLocalGattService(service_id, observer, callback)`. A UUID that was
    /// not allowed is reported as a bad message, and the reply has no service.
    ///
    /// # Panics
    ///
    /// Panics when a service with the UUID already exists, as the C++ `CHECK`
    /// does.
    pub fn create_local_gatt_service(
        &self,
        service_id: &BluetoothUuid,
        observer: PendingRemote<dyn MojomGattServiceObserver>,
        callback: GattServiceReply,
    ) {
        if !self
            .allowed_uuids
            .borrow()
            .contains(service_id.canonical_value())
        {
            self.report_bad_message("CreateLocalGattService called with unauthorized UUID.");
            self.queue.post(move || callback(None));
            return;
        }
        let uuid = service_id.canonical_value().to_string();
        assert!(
            !self.local_gatt_services.borrow().contains_key(&uuid),
            "a local GATT service exists already for this UUID"
        );

        // The observer's disconnect runs `OnMojoDisconnect` of the service, as
        // the C++ `observer_remote_` does. The service is set once it exists.
        let observer_remote = observer.bind();
        let service_slot: Rc<RefCell<Weak<LocalService<P>>>> = Rc::new(RefCell::new(Weak::new()));
        let slot_for_observer = service_slot.clone();
        observer_remote.set_disconnect_handler(move || {
            let service = slot_for_observer.borrow().upgrade();
            if let Some(service) = service {
                service.on_mojo_disconnect();
            }
        });

        // `OnGattServiceInvalidated()`: the service is removed from the map.
        let weak_adapter = self.weak_self.clone();
        let invalidated: InvalidatedCallback = Box::new(move |service_id: BluetoothUuid| {
            if let Some(adapter) = weak_adapter.upgrade() {
                adapter
                    .local_gatt_services
                    .borrow_mut()
                    .remove(service_id.canonical_value());
            }
        });
        let bridge = PlatformBridge {
            adapter: self.adapter.clone(),
        };
        let service: Rc<LocalService<P>> = Rc::new(GattService::new(
            Rc::new(RemoteObserver(observer_remote)),
            service_id.clone(),
            bridge,
            invalidated,
        ));
        *service_slot.borrow_mut() = Rc::downgrade(&service);
        self.local_gatt_services
            .borrow_mut()
            .insert(uuid, service.clone());

        // The client's remote is bound to a receiver that the pipe owns, as
        // `mojo::MakeSelfOwnedReceiver()` does. When the remote is dropped, the
        // receiver ends and the service runs `OnMojoDisconnect`.
        let (remote, pending_receiver) = bindings::pipe::<dyn MojomGattService>(&self.queue);
        let target: Rc<dyn MojomGattService> = Rc::new(GattServiceObject {
            service: service.clone(),
        });
        let receiver = Rc::new(RefCell::new(Some(pending_receiver.bind(target))));
        let owner = receiver.clone();
        let weak_service = Rc::downgrade(&service);
        if let Some(bound) = receiver.borrow().as_ref() {
            bound.set_disconnect_handler(move || {
                owner.borrow_mut().take();
                if let Some(service) = weak_service.upgrade() {
                    service.on_mojo_disconnect();
                }
            });
        }
        self.queue.post(move || callback(Some(remote)));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TestClock};
    use chromium_mojom::bindings::{self, PendingRemote, Remote};
    use chromium_mojom::device::bluetooth::public::mojom::adapter::{
        GattService as MojomGattService, GattServiceObserver as MojomGattServiceObserver,
    };
    use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
    use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

    use crate::adapter::BluetoothAdapter;
    use crate::mojo_adapter::Adapter;
    use crate::testing::{FakePlatform, LocalGattServices};

    /// `kServiceId`.
    const SERVICE_ID: &str = "0000abcd-0000-0000-0000-000000000001";

    struct Fixture {
        mojo: Rc<Adapter<FakePlatform>>,
        queue: TaskQueue,
    }

    fn fixture(platform: FakePlatform) -> Fixture {
        let queue = TaskQueue::default();
        let clock = TestClock::default();
        let adapter = Rc::new(RefCell::new(BluetoothAdapter::new(
            platform,
            Rc::new(clock) as Rc<dyn Clock>,
            queue.clone(),
        )));
        let mojo = Adapter::new(adapter.clone(), queue.clone());
        Fixture { mojo, queue }
    }

    /// A platform with a GATT server, which keeps its services in `services`.
    fn platform_with_services(services: &LocalGattServices) -> FakePlatform {
        FakePlatform {
            local_gatt_services: Some(services.clone()),
            ..FakePlatform::default()
        }
    }

    /// `AdapterTest::AllowConnectionsForUuid` for the service of the tests.
    fn allow(fixture: &Fixture) {
        fixture
            .mojo
            .allow_connections_for_uuid(&BluetoothUuid::new(SERVICE_ID));
    }

    /// The observer remote of the tests. The receiver is kept by the caller,
    /// as `observer_` of the C++ fixture is.
    fn observer(
        fixture: &Fixture,
    ) -> (
        PendingRemote<dyn MojomGattServiceObserver>,
        bindings::Receiver<dyn MojomGattServiceObserver>,
    ) {
        let (remote, pending_receiver) =
            bindings::pipe::<dyn MojomGattServiceObserver>(&fixture.queue);
        // The receiver needs a target, but no observer call is made in the tests.
        struct NoCalls;
        impl MojomGattServiceObserver for NoCalls {
            fn on_local_characteristic_read(
                &self,
                _remote_device: chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo,
                _characteristic_uuid: UUID,
                _service_uuid: UUID,
                _offset: u32,
                _callback: Box<
                    dyn FnOnce(
                        chromium_mojom::device::bluetooth::public::mojom::adapter::LocalCharacteristicReadResult,
                    ),
                >,
            ) {
            }
        }
        let receiver = pending_receiver.bind(Rc::new(NoCalls));
        (remote, receiver)
    }

    /// Calls `CreateLocalGattService` and returns the reply: the client's
    /// remote, if one was given. The queue runs until it is idle.
    fn create(
        fixture: &Fixture,
        observer: PendingRemote<dyn MojomGattServiceObserver>,
    ) -> Option<Remote<dyn MojomGattService>> {
        let reply = Rc::new(RefCell::new(None));
        let sink = reply.clone();
        fixture.mojo.create_local_gatt_service(
            &BluetoothUuid::new(SERVICE_ID),
            observer,
            Box::new(move |remote| *sink.borrow_mut() = Some(remote)),
        );
        fixture.queue.run_until_idle();
        let remote = reply.borrow_mut().take();
        remote.flatten().map(PendingRemote::bind)
    }

    /// `AdapterTest.CreateLocalGattService`.
    #[test]
    fn test_create_local_gatt_service() {
        let services = Rc::new(RefCell::new(Vec::new()));
        let fixture = fixture(platform_with_services(&services));
        allow(&fixture);
        let (observer, _observer_receiver) = observer(&fixture);

        assert!(create(&fixture, observer).is_some());
    }

    /// `AdapterTest.CreateLocalGattService_DisallowedUuid`. The reply has no
    /// service, and the bad message is recorded.
    #[test]
    fn test_create_local_gatt_service_disallowed_uuid() {
        let services = Rc::new(RefCell::new(Vec::new()));
        let fixture = fixture(platform_with_services(&services));
        let (observer, _observer_receiver) = observer(&fixture);

        assert!(create(&fixture, observer).is_none());
        assert_eq!(
            fixture.mojo.bad_messages(),
            vec!["CreateLocalGattService called with unauthorized UUID.".to_string()]
        );
    }

    /// `AdapterTest.MemoryCleanUp_ResetGattServiceMojoRemote`. Dropping the
    /// client's remote deletes the platform service and removes it from the
    /// adapter, so that the UUID can be created again.
    #[test]
    fn test_memory_clean_up_reset_gatt_service_mojo_remote() {
        let services = Rc::new(RefCell::new(Vec::new()));
        let fixture = fixture(platform_with_services(&services));
        allow(&fixture);

        let (observer_remote, observer_receiver) = observer(&fixture);
        let gatt_service_remote = create(&fixture, observer_remote);
        assert!(gatt_service_remote.is_some());
        assert_eq!(fixture.mojo.local_gatt_services.borrow().len(), 1);

        // Delete the GATT service remote, which triggers the memory clean up.
        drop(gatt_service_remote);
        fixture.queue.run_until_idle();
        assert!(services.borrow()[0].is_deleted());
        assert!(fixture.mojo.local_gatt_services.borrow().is_empty());

        // The observer is reset as well, which finds no service to end.
        drop(observer_receiver);
        fixture.queue.run_until_idle();

        // A new call to `CreateLocalGattService` succeeds, since the old service
        // was removed. The CHECK on an existing service would fail otherwise.
        let (observer_remote, _second_receiver) = observer(&fixture);
        assert!(create(&fixture, observer_remote).is_some());
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A local GATT service (`BluetoothLocalGattServiceFloss`).
//!
//! The service owns its characteristics and their descriptors. It gives each
//! of them a Floss handle when the GATT manager reports the service as added,
//! and it routes requests from remote devices to the attribute that has that
//! handle. Registration and unregistration are asynchronous in C++. The port
//! keeps the same callback slots and the same order of checks.
//!
//! The base class `BluetoothGattServiceFloss` is not part of this slice. Its
//! handle-based dispatch is reproduced here, with the same lookup rules.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::host::{GattHost, LocalGattDelegate, ReadResult};
use crate::local_characteristic::LocalCharacteristic;
use crate::local_descriptor::LocalDescriptor;
use crate::types::{
    device_perms, device_props, new_instance_id, GattErrorCode, GattService, GattStatus,
    Permissions, Properties, ServiceType, Uuid, CCCD_UUID,
};

/// Which attribute a handle belongs to. Indices are into this service's
/// `characteristics` and, for descriptors, into the characteristic's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Observer {
    Characteristic(usize),
    Descriptor(usize, usize),
}

/// A local GATT service.
///
/// `D` is the device handle type that the delegate receives.
pub struct LocalService<D> {
    is_included_service: bool,
    is_primary: bool,
    is_registered: bool,
    uuid: Uuid,
    client_instance_id: u32,
    floss_instance_id: i32,

    // The C++ keeps these as two pairs. A pair is cleared one half at a time,
    // so a failed registration leaves its done callback set. The same is true
    // of the unregistration pair. The port keeps the four slots apart so the
    // same behaviour follows.
    register_done: Option<Box<dyn FnOnce()>>,
    register_error: Option<Box<dyn FnOnce(GattErrorCode)>>,
    unregister_done: Option<Box<dyn FnOnce()>>,
    unregister_error: Option<Box<dyn FnOnce(GattErrorCode)>>,

    delegate: Option<Rc<dyn LocalGattDelegate<D>>>,
    included_services: Vec<LocalService<D>>,
    characteristics: Vec<LocalCharacteristic>,
    observers: BTreeMap<i32, Observer>,
}

impl<D> LocalService<D> {
    /// Creates a service. The caller adds it to the adapter, as C++ `Create`
    /// does when there is an adapter.
    pub fn new(
        uuid: Uuid,
        is_primary: bool,
        delegate: Option<Rc<dyn LocalGattDelegate<D>>>,
    ) -> Self {
        Self {
            is_included_service: false,
            is_primary,
            is_registered: false,
            uuid,
            client_instance_id: new_instance_id(),
            floss_instance_id: -1,
            register_done: None,
            register_error: None,
            unregister_done: None,
            unregister_error: None,
            delegate,
            included_services: Vec::new(),
            characteristics: Vec::new(),
            observers: BTreeMap::new(),
        }
    }

    pub fn uuid(&self) -> &Uuid {
        &self.uuid
    }

    pub fn is_primary(&self) -> bool {
        self.is_primary
    }

    pub fn client_instance_id(&self) -> u32 {
        self.client_instance_id
    }

    pub fn instance_id(&self) -> i32 {
        self.floss_instance_id
    }

    /// `IsRegistered()`.
    pub fn is_registered(&self) -> bool {
        self.is_registered
    }

    /// `SetRegistered()`.
    pub fn set_registered(&mut self, is_registered: bool) {
        self.is_registered = is_registered;
    }

    /// `GetIdentifier()`. `adapter_address` is the adapter's address.
    pub fn identifier(&self, adapter_address: &str) -> String {
        format!(
            "{}-{}/{:04x}",
            adapter_address,
            self.uuid.value(),
            self.client_instance_id
        )
    }

    pub fn characteristic(&self, index: usize) -> Option<&LocalCharacteristic> {
        self.characteristics.get(index)
    }

    pub fn characteristic_mut(&mut self, index: usize) -> Option<&mut LocalCharacteristic> {
        self.characteristics.get_mut(index)
    }

    /// `GetCharacteristic(identifier)`. Returns the index of the match.
    pub fn find_characteristic(&self, adapter_address: &str, identifier: &str) -> Option<usize> {
        self.characteristics
            .iter()
            .position(|c| c.identifier(adapter_address) == identifier)
    }

    /// `CreateCharacteristic`. `properties` and `permissions` are in device
    /// form. Returns the index of the new characteristic.
    ///
    /// A characteristic that can notify or indicate gets a CCCD. C++ gives
    /// that CCCD the permission value `PERMISSION_READ + PERMISSION_READ`,
    /// which is 2 and not a bit mask of read permission. The port does the
    /// same.
    pub fn create_characteristic<H: GattHost>(
        &mut self,
        host: &H,
        uuid: Uuid,
        properties: Properties,
        permissions: Permissions,
    ) -> usize {
        let (floss_properties, floss_permissions) =
            host.convert_props_and_perms_to_floss(properties as u8, permissions as u16);
        let mut characteristic =
            LocalCharacteristic::new(uuid, floss_properties, floss_permissions);

        if properties & device_props::PROPERTY_NOTIFY != 0
            || properties & device_props::PROPERTY_INDICATE != 0
        {
            let cccd_permissions = device_perms::PERMISSION_READ + device_perms::PERMISSION_READ;
            let (_, floss_cccd_permissions) =
                host.convert_props_and_perms_to_floss(0, cccd_permissions as u16);
            characteristic.add_descriptor(LocalDescriptor::new(
                Uuid::new(CCCD_UUID),
                floss_cccd_permissions,
            ));
        }

        let index = self.characteristics.len();
        characteristic.set_index(index);
        self.characteristics.push(characteristic);
        index
    }

    /// Creates a descriptor under the characteristic at `characteristic_index`.
    /// `permissions` are in device form. Returns the new descriptor's index,
    /// or `None` if there is no such characteristic.
    pub fn create_descriptor<H: GattHost>(
        &mut self,
        host: &H,
        characteristic_index: usize,
        uuid: Uuid,
        permissions: Permissions,
    ) -> Option<usize> {
        let (_, floss_permissions) = host.convert_props_and_perms_to_floss(0, permissions as u16);
        let characteristic = self.characteristics.get_mut(characteristic_index)?;
        Some(characteristic.add_descriptor(LocalDescriptor::new(uuid, floss_permissions)))
    }

    /// `Register`. Starts the registration. The outcome is reported through
    /// `gatt_server_service_added`.
    pub fn register<H: GattHost>(
        &mut self,
        host: &mut H,
        on_done: Box<dyn FnOnce()>,
        on_error: Box<dyn FnOnce(GattErrorCode)>,
    ) {
        if self.is_registered {
            // Registering a service that is already registered.
            on_error(GattErrorCode::Failed);
            return;
        }
        if !host.has_adapter() {
            on_error(GattErrorCode::Failed);
            return;
        }
        if self.register_done.is_some() || self.register_error.is_some() {
            on_error(GattErrorCode::InProgress);
            return;
        }
        self.register_done = Some(on_done);
        self.register_error = Some(on_error);

        let identifier = self.identifier(&host.adapter_address());
        host.register_gatt_service(&identifier);
    }

    /// `Unregister`. Starts the unregistration. The outcome is reported
    /// through `gatt_server_service_removed`.
    pub fn unregister<H: GattHost>(
        &mut self,
        host: &mut H,
        on_done: Box<dyn FnOnce()>,
        on_error: Box<dyn FnOnce(GattErrorCode)>,
    ) {
        if !self.is_registered {
            on_error(GattErrorCode::Failed);
            return;
        }
        if self.unregister_done.is_some() || self.unregister_error.is_some() {
            on_error(GattErrorCode::InProgress);
            return;
        }
        self.unregister_done = Some(on_done);
        self.unregister_error = Some(on_error);

        let identifier = self.identifier(&host.adapter_address());
        host.unregister_gatt_service(&identifier);
    }

    /// `Delete`. Removes the service from the adapter.
    pub fn delete<H: GattHost>(&mut self, host: &mut H) {
        let identifier = self.identifier(&host.adapter_address());
        host.remove_local_gatt_service(&identifier);
    }

    /// `ResolveInstanceId`. Takes the service's floss id from the GATT manager.
    pub fn resolve_instance_id(&mut self, service: &GattService) {
        self.floss_instance_id = service.instance_id;
    }

    /// `ToGattService()`.
    pub fn to_gatt_service(&self) -> GattService {
        GattService {
            uuid: self.uuid.clone(),
            instance_id: self.floss_instance_id,
            service_type: Some(if self.is_primary {
                ServiceType::Primary
            } else {
                ServiceType::Secondary
            }),
            included_services: self
                .included_services
                .iter()
                .map(LocalService::to_gatt_service)
                .collect(),
            characteristics: self
                .characteristics
                .iter()
                .map(LocalCharacteristic::to_gatt_characteristic)
                .collect(),
        }
    }

    /// `GattServerServiceAdded`. The GATT manager reports the registration
    /// result here.
    pub fn gatt_server_service_added<H: GattHost>(
        &mut self,
        host: &mut H,
        status: GattStatus,
        service: &GattService,
    ) {
        if service.uuid != self.uuid {
            return;
        }
        if !self.is_included_service
            && (self.register_done.is_none() || self.register_error.is_none())
        {
            // No registration is waiting for this service.
            return;
        }
        if status != GattStatus::Success {
            let error = host.status_to_service_error(status);
            if let Some(on_error) = self.register_error.take() {
                on_error(error);
            }
            return;
        }

        for (i, included) in self.included_services.iter_mut().enumerate() {
            if let Some(included_service) = service.included_services.get(i) {
                included.gatt_server_service_added(host, GattStatus::Success, included_service);
            }
        }

        for (i, characteristic) in self.characteristics.iter_mut().enumerate() {
            let characteristic_handle = characteristic.resolve_instance_id(service);
            if let Some(handle) = characteristic_handle {
                self.observers.insert(handle, Observer::Characteristic(i));
            }
            let Some(local_characteristic) = service.characteristics.get(i) else {
                continue;
            };
            for (j, descriptor) in characteristic.descriptors_mut().iter_mut().enumerate() {
                if let Some(handle) = descriptor.resolve_instance_id(local_characteristic) {
                    self.observers.insert(handle, Observer::Descriptor(i, j));
                }
            }
        }

        self.resolve_instance_id(service);
        if self.is_included_service {
            return;
        }
        self.set_registered(true);
        if let Some(on_done) = self.register_done.take() {
            on_done();
        }
    }

    /// `GattServerServiceRemoved`. The GATT manager reports the unregistration
    /// result here.
    pub fn gatt_server_service_removed<H: GattHost>(
        &mut self,
        host: &mut H,
        status: GattStatus,
        handle: i32,
    ) {
        if handle != self.floss_instance_id {
            return;
        }
        if self.unregister_done.is_none() || self.unregister_error.is_none() {
            return;
        }
        if status != GattStatus::Success {
            let error = host.status_to_service_error(status);
            if let Some(on_error) = self.unregister_error.take() {
                on_error(error);
            }
            return;
        }

        self.set_registered(false);
        if let Some(on_done) = self.unregister_done.take() {
            on_done();
        }
    }

    /// `GattServerConnectionState`. Tells every registered characteristic and
    /// descriptor. Only characteristics act on a disconnect.
    pub fn gatt_server_connection_state(&mut self, connected: bool, address: &str) {
        if connected {
            return;
        }
        for observer in self.observers.values() {
            if let Observer::Characteristic(i) = *observer {
                if let Some(characteristic) = self.characteristics.get_mut(i) {
                    characteristic.gatt_server_connection_state(connected, address);
                }
            }
        }
    }

    /// `GattServerCharacteristicReadRequest`, routed by handle.
    pub fn gatt_server_characteristic_read_request<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        address: &str,
        request_id: i32,
        offset: i32,
        is_long: bool,
        handle: i32,
    ) {
        let _ = is_long;
        let Some(Observer::Characteristic(i)) = self.observers.get(&handle).copied() else {
            return;
        };
        let delegate = self.delegate.clone();
        if let Some(characteristic) = self.characteristics.get_mut(i) {
            characteristic.gatt_server_characteristic_read_request(
                host,
                delegate.as_deref(),
                address,
                request_id,
                offset,
            );
        }
    }

    /// `GattServerDescriptorReadRequest`, routed by handle.
    pub fn gatt_server_descriptor_read_request<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        address: &str,
        request_id: i32,
        offset: i32,
        is_long: bool,
        handle: i32,
    ) {
        let _ = is_long;
        let Some(Observer::Descriptor(i, j)) = self.observers.get(&handle).copied() else {
            return;
        };
        let delegate = self.delegate.clone();
        if let Some(descriptor) = self
            .characteristics
            .get_mut(i)
            .and_then(|c| c.descriptors_mut().get_mut(j))
        {
            descriptor.gatt_server_descriptor_read_request(
                host,
                delegate.as_deref(),
                address,
                request_id,
                offset,
            );
        }
    }

    /// `GattServerCharacteristicWriteRequest`, routed by handle.
    #[allow(clippy::too_many_arguments)]
    pub fn gatt_server_characteristic_write_request<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        address: &str,
        request_id: i32,
        offset: i32,
        length: i32,
        is_prepared_write: bool,
        needs_response: bool,
        handle: i32,
        value: Vec<u8>,
    ) {
        let _ = length;
        let Some(Observer::Characteristic(i)) = self.observers.get(&handle).copied() else {
            return;
        };
        let delegate = self.delegate.clone();
        if let Some(characteristic) = self.characteristics.get_mut(i) {
            characteristic.gatt_server_characteristic_write_request(
                host,
                delegate.as_deref(),
                address,
                request_id,
                offset,
                is_prepared_write,
                needs_response,
                value,
            );
        }
    }

    /// `GattServerDescriptorWriteRequest`, routed by handle.
    #[allow(clippy::too_many_arguments)]
    pub fn gatt_server_descriptor_write_request<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        address: &str,
        request_id: i32,
        offset: i32,
        length: i32,
        is_prepared_write: bool,
        needs_response: bool,
        handle: i32,
        value: Vec<u8>,
    ) {
        let _ = length;
        let Some(Observer::Descriptor(i, j)) = self.observers.get(&handle).copied() else {
            return;
        };
        let delegate = self.delegate.clone();
        let Some(parent) = self.characteristics.get(i).map(|c| c.parent_view(&*host)) else {
            return;
        };
        if let Some(descriptor) = self
            .characteristics
            .get_mut(i)
            .and_then(|c| c.descriptor_mut(j))
        {
            descriptor.gatt_server_descriptor_write_request(
                host,
                delegate.as_deref(),
                parent,
                address,
                request_id,
                offset,
                is_prepared_write,
                needs_response,
                value,
            );
        }
    }

    /// `GattServerExecuteWrite`. Every characteristic is asked, in handle
    /// order, and only the one holding the device's prepared write answers.
    /// Descriptors do not handle execute writes.
    pub fn gatt_server_execute_write<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        address: &str,
        request_id: i32,
        execute_write: bool,
    ) {
        let indices: Vec<usize> = self
            .observers
            .values()
            .filter_map(|observer| match *observer {
                Observer::Characteristic(i) => Some(i),
                Observer::Descriptor(_, _) => None,
            })
            .collect();
        let delegate = self.delegate.clone();
        for i in indices {
            if let Some(characteristic) = self.characteristics.get_mut(i) {
                characteristic.gatt_server_execute_write(
                    host,
                    delegate.as_deref(),
                    address,
                    request_id,
                    execute_write,
                );
            }
        }
    }

    /// Passes the delegate's answer to a read request on a characteristic.
    /// Used when the answer came later than the request.
    pub fn complete_characteristic_read<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        handle: i32,
        request_id: i32,
        result: ReadResult,
    ) {
        if let Some(Observer::Characteristic(i)) = self.observers.get(&handle).copied() {
            if let Some(characteristic) = self.characteristics.get_mut(i) {
                characteristic.on_read_request_callback(host, request_id, result);
            }
        }
    }

    /// Passes the delegate's answer to a write request on a characteristic.
    /// Used when the answer came later than the request.
    pub fn complete_characteristic_write<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        handle: i32,
        request_id: i32,
        needs_response: bool,
        is_prepared_write: bool,
        success: bool,
    ) {
        if let Some(Observer::Characteristic(i)) = self.observers.get(&handle).copied() {
            if let Some(characteristic) = self.characteristics.get_mut(i) {
                characteristic.on_write_request_callback(
                    host,
                    request_id,
                    needs_response,
                    is_prepared_write,
                    success,
                );
            }
        }
    }

    /// Passes the delegate's answer to a read request on a descriptor.
    pub fn complete_descriptor_read<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        handle: i32,
        request_id: i32,
        result: ReadResult,
    ) {
        if let Some(Observer::Descriptor(i, j)) = self.observers.get(&handle).copied() {
            if let Some(descriptor) = self
                .characteristics
                .get_mut(i)
                .and_then(|c| c.descriptor_mut(j))
            {
                descriptor.on_read_request_callback(host, request_id, result);
            }
        }
    }

    /// Passes the delegate's answer to a write request on a descriptor.
    pub fn complete_descriptor_write<H: GattHost<Device = D>>(
        &mut self,
        host: &mut H,
        handle: i32,
        request_id: i32,
        needs_response: bool,
        success: bool,
    ) {
        if let Some(Observer::Descriptor(i, j)) = self.observers.get(&handle).copied() {
            if let Some(descriptor) = self
                .characteristics
                .get_mut(i)
                .and_then(|c| c.descriptor_mut(j))
            {
                descriptor.on_write_request_callback(host, request_id, needs_response, success);
            }
        }
    }

    /// Runs the response timer of the attribute with this client instance id,
    /// searching this service and its included services.
    pub fn response_timeout<H: GattHost<Device = D>>(&mut self, host: &mut H, key: u32) -> bool {
        for characteristic in self.characteristics.iter_mut() {
            if characteristic.client_instance_id() == key {
                characteristic.on_response_timeout(host);
                return true;
            }
            for descriptor in characteristic.descriptors_mut().iter_mut() {
                if descriptor.client_instance_id() == key {
                    descriptor.on_response_timeout(host);
                    return true;
                }
            }
        }
        for included in self.included_services.iter_mut() {
            if included.response_timeout(host, key) {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::Mutex;

    use super::*;
    use crate::host::test_support::{FakeDelegate, FakeHost};
    use crate::types::{peek_next_instance_id, GattCharacteristic, GattDescriptor};

    /// The instance id counter is process-wide, so tests that read it run one
    /// at a time.
    static COUNTER_LOCK: Mutex<()> = Mutex::new(());

    const SERVICE_UUID: &str = "00001801-0000-1000-8000-00805f9b34fb";
    const CHARACTERISTIC_UUID: &str = "00001801-0001-1000-8000-00805f9b34fb";
    const DESCRIPTOR_UUID: &str = "00001801-0002-1000-8000-00805f9b34fb";

    fn flag() -> Rc<Cell<bool>> {
        Rc::new(Cell::new(false))
    }

    #[test]
    fn instance_ids_resolved() {
        let _guard = COUNTER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut host = FakeHost::default();
        let expected_client = peek_next_instance_id();

        let service_uuid = Uuid::new(SERVICE_UUID);
        let characteristic_uuid = Uuid::new(CHARACTERISTIC_UUID);
        let descriptor_uuid = Uuid::new(DESCRIPTOR_UUID);

        let mut service: LocalService<String> = LocalService::new(service_uuid.clone(), true, None);
        let characteristic =
            service.create_characteristic(&host, characteristic_uuid.clone(), 0, 0);
        let descriptor = service
            .create_descriptor(&host, characteristic, descriptor_uuid.clone(), 0)
            .expect("characteristic exists");

        // Floss-side attributes, numbered as the test expects: descriptor 1,
        // characteristic 2, service 3.
        let dbus_descriptor = GattDescriptor {
            uuid: descriptor_uuid.clone(),
            instance_id: 1,
            permissions: 0,
        };
        let dbus_characteristic = GattCharacteristic {
            uuid: characteristic_uuid.clone(),
            instance_id: 2,
            descriptors: vec![dbus_descriptor],
            ..Default::default()
        };
        let dbus_service = GattService {
            uuid: service_uuid.clone(),
            instance_id: 3,
            characteristics: vec![dbus_characteristic],
            ..Default::default()
        };

        let done = flag();
        let done_in_callback = done.clone();
        service.register(
            &mut host,
            Box::new(move || done_in_callback.set(true)),
            Box::new(|_: GattErrorCode| panic!("registration must not fail")),
        );
        service.gatt_server_service_added(&mut host, GattStatus::Success, &dbus_service);
        assert!(done.get());
        assert!(service.is_registered());

        let c = service
            .characteristic(characteristic)
            .expect("characteristic");
        let d = c.descriptors().get(descriptor).expect("descriptor");
        assert_eq!(service.uuid(), &service_uuid);
        assert_eq!(c.uuid(), &characteristic_uuid);
        assert_eq!(d.uuid(), &descriptor_uuid);

        // Client ids come from the counter in creation order.
        assert_eq!(service.client_instance_id(), expected_client);
        assert_eq!(c.client_instance_id(), expected_client + 1);
        assert_eq!(d.client_instance_id(), expected_client + 2);

        // Floss ids come from the GATT manager.
        assert_eq!(service.instance_id(), 3);
        assert_eq!(c.instance_id(), 2);
        assert_eq!(d.instance_id(), 1);
    }

    #[test]
    fn register_twice_while_pending_reports_in_progress() {
        let mut host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        service.register(&mut host, Box::new(|| {}), Box::new(|_: GattErrorCode| {}));
        let error = Rc::new(RefCell::new(None));
        let error_in_callback = error.clone();
        service.register(
            &mut host,
            Box::new(|| {}),
            Box::new(move |e: GattErrorCode| *error_in_callback.borrow_mut() = Some(e)),
        );
        assert_eq!(*error.borrow(), Some(GattErrorCode::InProgress));
        assert_eq!(
            host.service_calls,
            vec![format!(
                "register 00:11:22:33:44:55-{}/{:04x}",
                SERVICE_UUID,
                service.client_instance_id()
            )]
        );
    }

    #[test]
    fn register_failure_is_reported_with_mapped_error() {
        let mut host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        let error = Rc::new(RefCell::new(None));
        let error_in_callback = error.clone();
        service.register(
            &mut host,
            Box::new(|| panic!("must not succeed")),
            Box::new(move |e: GattErrorCode| *error_in_callback.borrow_mut() = Some(e)),
        );
        let failed = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            ..Default::default()
        };
        service.gatt_server_service_added(&mut host, GattStatus::Busy, &failed);
        assert_eq!(*error.borrow(), Some(GattErrorCode::InProgress));
        assert!(!service.is_registered());
    }

    #[test]
    fn failed_registration_keeps_done_slot_so_next_register_is_in_progress() {
        // The failed registration leaves the done slot set, as the C++ pair does.
        let mut host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        service.register(&mut host, Box::new(|| {}), Box::new(|_: GattErrorCode| {}));
        let failed = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            ..Default::default()
        };
        service.gatt_server_service_added(&mut host, GattStatus::Error, &failed);

        let error = Rc::new(RefCell::new(None));
        let error_in_callback = error.clone();
        service.register(
            &mut host,
            Box::new(|| {}),
            Box::new(move |e: GattErrorCode| *error_in_callback.borrow_mut() = Some(e)),
        );
        assert_eq!(*error.borrow(), Some(GattErrorCode::InProgress));
    }

    #[test]
    fn register_then_unregister_then_register_again_is_in_progress() {
        // The successful registration leaves its error slot set, as the C++ pair does.
        let mut host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        let added = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            instance_id: 9,
            ..Default::default()
        };
        service.register(&mut host, Box::new(|| {}), Box::new(|_: GattErrorCode| {}));
        service.gatt_server_service_added(&mut host, GattStatus::Success, &added);
        assert!(service.is_registered());

        let removed = Rc::new(Cell::new(false));
        let removed_in_callback = removed.clone();
        service.unregister(
            &mut host,
            Box::new(move || removed_in_callback.set(true)),
            Box::new(|_: GattErrorCode| panic!("must not fail")),
        );
        service.gatt_server_service_removed(&mut host, GattStatus::Success, 9);
        assert!(removed.get());
        assert!(!service.is_registered());

        let error = Rc::new(RefCell::new(None));
        let error_in_callback = error.clone();
        service.register(
            &mut host,
            Box::new(|| {}),
            Box::new(move |e: GattErrorCode| *error_in_callback.borrow_mut() = Some(e)),
        );
        assert_eq!(*error.borrow(), Some(GattErrorCode::InProgress));
    }

    #[test]
    fn unregister_of_unregistered_service_fails() {
        let mut host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        let error = Rc::new(RefCell::new(None));
        let error_in_callback = error.clone();
        service.unregister(
            &mut host,
            Box::new(|| {}),
            Box::new(move |e: GattErrorCode| *error_in_callback.borrow_mut() = Some(e)),
        );
        assert_eq!(*error.borrow(), Some(GattErrorCode::Failed));
        assert!(host.service_calls.is_empty());
    }

    #[test]
    fn added_for_other_uuid_or_without_pending_register_is_ignored() {
        let mut host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        let other = GattService {
            uuid: Uuid::new(CHARACTERISTIC_UUID),
            instance_id: 4,
            ..Default::default()
        };
        service.gatt_server_service_added(&mut host, GattStatus::Success, &other);
        assert!(!service.is_registered());

        let same = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            instance_id: 4,
            ..Default::default()
        };
        service.gatt_server_service_added(&mut host, GattStatus::Success, &same);
        assert!(!service.is_registered());
        assert_eq!(service.instance_id(), -1);
    }

    #[test]
    fn cccd_is_created_for_notify_with_permission_value_two() {
        let host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        let index = service.create_characteristic(
            &host,
            Uuid::new(CHARACTERISTIC_UUID),
            device_props::PROPERTY_NOTIFY,
            0,
        );
        let c = service.characteristic(index).expect("characteristic");
        assert_eq!(c.descriptors().len(), 1);
        assert_eq!(c.descriptors()[0].uuid().value(), CCCD_UUID);
        assert_eq!(c.descriptors()[0].to_gatt_descriptor().permissions, 2);

        let plain = service.create_characteristic(&host, Uuid::new(DESCRIPTOR_UUID), 0, 0);
        assert!(service
            .characteristic(plain)
            .expect("plain")
            .descriptors()
            .is_empty());
    }

    #[test]
    fn characteristic_read_is_routed_by_handle_after_resolve() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = Rc::new(FakeDelegate {
            read_answer: Some(ReadResult {
                error: None,
                value: vec![0x42],
            }),
            ..Default::default()
        });
        let shared: Rc<dyn LocalGattDelegate<String>> = delegate.clone();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, Some(shared));
        let index = service.create_characteristic(&host, Uuid::new(CHARACTERISTIC_UUID), 0, 0);
        let gatt = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            instance_id: 5,
            characteristics: vec![GattCharacteristic {
                instance_id: 6,
                ..Default::default()
            }],
            ..Default::default()
        };
        service.register(&mut host, Box::new(|| {}), Box::new(|_: GattErrorCode| {}));
        service.gatt_server_service_added(&mut host, GattStatus::Success, &gatt);
        assert_eq!(service.characteristic(index).expect("c").instance_id(), 6);

        // Handle 6 is the characteristic. Handle 99 has no attribute.
        service.gatt_server_characteristic_read_request(&mut host, "AA", 1, 0, false, 99);
        assert!(host.sent.is_empty());
        service.gatt_server_characteristic_read_request(&mut host, "AA", 1, 0, false, 6);
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].value, vec![0x42]);
        assert_eq!(
            *delegate.events.borrow(),
            vec!["char_read AA 6 0".to_string()]
        );
    }

    #[test]
    fn response_timeout_is_routed_to_the_pending_attribute() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate: Rc<dyn LocalGattDelegate<String>> = Rc::new(FakeDelegate::default());
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, Some(delegate));
        let index = service.create_characteristic(&host, Uuid::new(CHARACTERISTIC_UUID), 0, 0);
        let gatt = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            instance_id: 5,
            characteristics: vec![GattCharacteristic {
                instance_id: 6,
                ..Default::default()
            }],
            ..Default::default()
        };
        service.register(&mut host, Box::new(|| {}), Box::new(|_: GattErrorCode| {}));
        service.gatt_server_service_added(&mut host, GattStatus::Success, &gatt);

        service.gatt_server_characteristic_read_request(&mut host, "AA", 7, 0, false, 6);
        let key = service
            .characteristic(index)
            .expect("c")
            .client_instance_id();
        assert_eq!(host.armed, vec![key]);
        assert!(service.response_timeout(&mut host, key));
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Error);
        assert_eq!(host.sent[0].request_id, 7);
        assert!(!service.response_timeout(&mut host, 1));
    }

    #[test]
    fn execute_write_answers_only_the_characteristic_holding_the_write() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = Rc::new(FakeDelegate {
            write_answer: Some(true),
            ..Default::default()
        });
        let shared: Rc<dyn LocalGattDelegate<String>> = delegate.clone();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, Some(shared));
        service.create_characteristic(&host, Uuid::new(CHARACTERISTIC_UUID), 0, 0);
        service.create_characteristic(&host, Uuid::new(DESCRIPTOR_UUID), 0, 0);
        let gatt = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            instance_id: 5,
            characteristics: vec![
                GattCharacteristic {
                    instance_id: 6,
                    ..Default::default()
                },
                GattCharacteristic {
                    instance_id: 7,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        service.register(&mut host, Box::new(|| {}), Box::new(|_: GattErrorCode| {}));
        service.gatt_server_service_added(&mut host, GattStatus::Success, &gatt);

        // A prepared write held by the first characteristic.
        service.gatt_server_characteristic_write_request(
            &mut host,
            "AA",
            1,
            0,
            0,
            true,
            false,
            7,
            vec![9],
        );
        service.gatt_server_execute_write(&mut host, "AA", 2, true);
        // Only the holder of the queued write asks the delegate.
        assert_eq!(
            delegate
                .events
                .borrow()
                .iter()
                .filter(|e| e.starts_with("char_prepare"))
                .count(),
            2
        );
        // The execute sends one response, from the holder.
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].request_id, 2);
        assert_eq!(host.sent[0].status, GattStatus::Success);
    }

    #[test]
    fn disconnect_clears_prepared_writes_through_the_service() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate: Rc<dyn LocalGattDelegate<String>> = Rc::new(FakeDelegate {
            write_answer: Some(true),
            ..Default::default()
        });
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, Some(delegate));
        let index = service.create_characteristic(&host, Uuid::new(CHARACTERISTIC_UUID), 0, 0);
        let gatt = GattService {
            uuid: Uuid::new(SERVICE_UUID),
            instance_id: 5,
            characteristics: vec![GattCharacteristic {
                instance_id: 6,
                ..Default::default()
            }],
            ..Default::default()
        };
        service.register(&mut host, Box::new(|| {}), Box::new(|_: GattErrorCode| {}));
        service.gatt_server_service_added(&mut host, GattStatus::Success, &gatt);
        service.gatt_server_characteristic_write_request(
            &mut host,
            "AA",
            1,
            0,
            0,
            true,
            false,
            6,
            vec![],
        );
        let c = service.characteristic(index).expect("c");
        assert!(c.devices_with_pending_prepared_writes().contains("AA"));

        service.gatt_server_connection_state(false, "AA");
        assert!(service
            .characteristic(index)
            .expect("c")
            .devices_with_pending_prepared_writes()
            .is_empty());
    }

    #[test]
    fn to_gatt_service_reports_handles_and_type() {
        let host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), false, None);
        service.create_characteristic(&host, Uuid::new(CHARACTERISTIC_UUID), 0, 0);
        let gatt = service.to_gatt_service();
        assert_eq!(gatt.service_type, Some(ServiceType::Secondary));
        assert_eq!(gatt.characteristics.len(), 1);
        assert_eq!(gatt.characteristics[0].uuid, Uuid::new(CHARACTERISTIC_UUID));
    }

    #[test]
    fn delete_removes_from_adapter_by_identifier() {
        let mut host = FakeHost::default();
        let mut service: LocalService<String> =
            LocalService::new(Uuid::new(SERVICE_UUID), true, None);
        service.delete(&mut host);
        assert_eq!(host.service_calls.len(), 1);
        assert!(host.service_calls[0].starts_with("remove 00:11:22:33:44:55-"));
    }
}

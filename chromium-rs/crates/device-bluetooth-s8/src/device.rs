// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/device.h` and `.cc`: the Mojo `bluetooth::Device`,
//! which gives a connected device's GATT services to a renderer.
//!
//! The C++ object is a self-owned receiver: it lives until its pipe is closed,
//! and `Close()` destroys it. Here the object holds a strong reference to
//! itself until the pipe is closed, and the pipe's target holds only a `Weak`
//! reference, so no reference cycle is left after the close.
//!
//! The device is an observer of the adapter. The adapter holds the observer
//! only weakly, and the observer removes itself when it is dropped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::device::bluetooth::public::mojom::device::{
    CharacteristicInfo, DescriptorInfo, Device as MojomDevice, DeviceInfo, GattResult, ServiceInfo,
};
use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
use device_bluetooth_s1::bluetooth_gatt_characteristic::BluetoothGattCharacteristic;
use device_bluetooth_s1::bluetooth_gatt_service::{BluetoothGattService, GattErrorCode};
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s5::bluetooth_remote_gatt_characteristic::{
    BluetoothRemoteGattCharacteristic as RemoteCharacteristic, DescriptorHandle,
};
use device_bluetooth_s5::bluetooth_remote_gatt_service::BluetoothRemoteGattService;

use crate::adapter_view::{AdapterObserver, AdapterView, RemoteGattDevice};
use crate::bluetooth_gatt_connection::BluetoothGattConnection;

/// `GetServicesCallback`, `GetInfoCallback` and the other reply types of the
/// Mojo interface, as boxed one-shot closures.
pub type GetInfoCallback = Box<dyn FnOnce(Option<DeviceInfo>)>;
pub type GetServicesCallback = Box<dyn FnOnce(Vec<ServiceInfo>)>;
pub type GetCharacteristicsCallback = Box<dyn FnOnce(Option<Vec<CharacteristicInfo>>)>;
pub type ReadValueCallback = Box<dyn FnOnce(GattResult, Option<Vec<u8>>)>;
pub type WriteValueCallback = Box<dyn FnOnce(GattResult)>;
pub type GetDescriptorsCallback = Box<dyn FnOnce(Option<Vec<DescriptorInfo>>)>;

/// `bluetooth::Device`. Use [`Device::create`] to make one.
pub struct Device {
    /// `adapter_`: the adapter that the device belongs to.
    adapter: Rc<dyn AdapterView>,
    /// `connection_`: the GATT connection that keeps the device connected. Its
    /// address is the address of the device.
    connection: BluetoothGattConnection,
    /// The receiver of the Mojo pipe. Dropping it closes the pipe.
    receiver: RefCell<Option<Receiver<dyn MojomDevice>>>,
    /// The strong reference that makes this object self-owned. It is released
    /// when the pipe is closed.
    self_owner: RefCell<Option<Rc<Device>>>,
    /// `pending_services_requests_`: callbacks that wait for the services of
    /// the device to be discovered.
    pending_services_requests: RefCell<Vec<Box<dyn FnOnce()>>>,
    /// The weak handle of this object, for the callbacks that it gives away.
    self_weak: Weak<Device>,
    /// This object as an observer of the adapter, for adding and removing it.
    self_observer: Weak<dyn AdapterObserver>,
}

impl Device {
    /// `Device::Create(adapter, connection, receiver)`: makes a device that
    /// serves `receiver` until the pipe closes.
    pub fn create(
        adapter: Rc<dyn AdapterView>,
        connection: BluetoothGattConnection,
        receiver: PendingReceiver<dyn MojomDevice>,
    ) {
        let device = Rc::new_cyclic(|self_weak| Device {
            adapter,
            connection,
            receiver: RefCell::new(None),
            self_owner: RefCell::new(None),
            pending_services_requests: RefCell::new(Vec::new()),
            self_weak: self_weak.clone(),
            self_observer: self_weak.clone(),
        });

        // C++ constructor: adapter_->AddObserver(this).
        device.adapter.add_observer(device.self_observer.clone());

        let service: Rc<dyn MojomDevice> = Rc::new(DeviceService {
            device: Rc::downgrade(&device),
        });
        let receiver = receiver.bind(service);
        let weak = Rc::downgrade(&device);
        receiver.set_disconnect_handler(move || {
            // MakeSelfOwnedReceiver: the pipe closing destroys the device.
            if let Some(device) = weak.upgrade() {
                device.close();
            }
        });
        *device.receiver.borrow_mut() = Some(receiver);
        *device.self_owner.borrow_mut() = Some(device.clone());
    }

    /// `ConstructDeviceInfoStruct(device)`: the basic information of a device.
    pub fn construct_device_info_struct(device: &dyn RemoteGattDevice) -> DeviceInfo {
        let service_uuids = device
            .get_uuids()
            .iter()
            .map(uuid_to_mojom)
            .collect::<Vec<_>>();

        DeviceInfo {
            name: device.get_name(),
            name_for_display: String::from_utf16_lossy(&device.get_name_for_display()),
            address: device.get_address(),
            is_gatt_connected: device.is_gatt_connected(),
            rssi: device.get_inquiry_rssi(),
            service_uuids,
            manufacturer_data_map: device.get_manufacturer_data().into_iter().collect(),
            service_data_map: device
                .get_service_data()
                .into_iter()
                .map(|(uuid, data)| (uuid_to_mojom(&uuid), data))
                .collect(),
        }
    }

    /// `ConstructServiceInfoStruct(service)`.
    fn construct_service_info_struct(service: &BluetoothRemoteGattService) -> ServiceInfo {
        ServiceInfo {
            id: service.get_identifier(),
            uuid: uuid_to_mojom(&service.get_uuid()),
            is_primary: service.is_primary(),
        }
    }

    /// `GetAddress()`: the address of the device, from the connection.
    fn get_address(&self) -> &str {
        self.connection.get_device_address()
    }

    /// The device of the adapter with this object's address. The C++ `DCHECK`
    /// that it exists is a `debug_assert!`. Each caller returns without its
    /// reply when it is missing, so the reply callback is dropped.
    fn device(&self) -> Option<Rc<dyn RemoteGattDevice>> {
        let device = self.adapter.get_device(self.get_address());
        debug_assert!(device.is_some());
        device
    }

    /// Closes the pipe and drops the self reference, as `Close()` of a
    /// self-owned receiver does.
    fn close(&self) {
        let receiver = self.receiver.borrow_mut().take();
        let owner = self.self_owner.borrow_mut().take();
        drop(receiver);
        drop(owner);
    }

    /// `Disconnect()`: closes the pipe.
    fn disconnect(&self) {
        self.close();
    }

    /// `GetInfo(callback)`.
    fn get_info(&self, callback: GetInfoCallback) {
        let Some(device) = self.device() else {
            return;
        };
        callback(Some(Self::construct_device_info_struct(device.as_ref())));
    }

    /// `GetServices(callback)`: waits for the discovery of the services, if it
    /// is not complete.
    fn get_services(&self, callback: GetServicesCallback) {
        let Some(device) = self.device() else {
            return;
        };
        if device.is_gatt_services_discovery_complete() {
            self.get_services_impl(callback);
            return;
        }

        // The request is owned by this object. The C++ uses Unretained, which
        // is safe there; the port takes a weak handle, which is the same when
        // the object is alive.
        let weak = self.self_weak.clone();
        self.pending_services_requests
            .borrow_mut()
            .push(Box::new(move || {
                if let Some(device) = weak.upgrade() {
                    device.get_services_impl(callback);
                }
            }));
    }

    /// `GetServicesImpl(callback)`.
    fn get_services_impl(&self, callback: GetServicesCallback) {
        let Some(device) = self.device() else {
            return;
        };

        let services = device
            .get_remote_gatt_services()
            .iter()
            .map(Self::construct_service_info_struct)
            .collect();
        callback(services);
    }

    /// `GetCharacteristics(service_id, callback)`.
    fn get_characteristics(&self, service_id: &str, callback: GetCharacteristicsCallback) {
        let Some(device) = self.device() else {
            return;
        };
        let Some(service) = device.get_remote_gatt_service(service_id) else {
            callback(None);
            return;
        };

        let characteristics = service
            .get_characteristics()
            .iter()
            .map(|characteristic| CharacteristicInfo {
                id: characteristic.get_identifier(),
                uuid: uuid_to_mojom(&characteristic.get_uuid()),
                properties: characteristic.get_properties(),
                permissions: characteristic.get_permissions(),
                last_known_value: Vec::new(),
            })
            .collect();
        callback(Some(characteristics));
    }

    /// `ReadValueForCharacteristic(service_id, characteristic_id, callback)`.
    fn read_value_for_characteristic(
        &self,
        service_id: &str,
        characteristic_id: &str,
        callback: ReadValueCallback,
    ) {
        let characteristic = match self.find_characteristic(service_id, characteristic_id) {
            Lookup::NoDevice => return,
            Lookup::Missing(result) => {
                callback(result, None);
                return;
            }
            Lookup::Found(characteristic) => characteristic,
        };

        let weak = self.self_weak.clone();
        characteristic.read_remote_characteristic(Box::new(
            move |error_code: Option<GattErrorCode>, value: &[u8]| {
                if weak.strong_count() > 0 {
                    on_read_remote_characteristic(callback, error_code, value);
                }
            },
        ));
    }

    /// `WriteValueForCharacteristic(service_id, characteristic_id, value,
    /// callback)`.
    fn write_value_for_characteristic(
        &self,
        service_id: &str,
        characteristic_id: &str,
        value: &[u8],
        callback: WriteValueCallback,
    ) {
        let characteristic = match self.find_characteristic(service_id, characteristic_id) {
            Lookup::NoDevice => return,
            Lookup::Missing(result) => {
                callback(result);
                return;
            }
            Lookup::Found(characteristic) => characteristic,
        };

        let (on_success, on_error) = self.split_write_callback(callback);
        characteristic.deprecated_write_remote_characteristic(value, on_success, on_error);
    }

    /// `GetDescriptors(service_id, characteristic_id, callback)`. Unlike the
    /// other methods, the C++ checks for a missing device and replies with
    /// `nullopt`.
    fn get_descriptors(
        &self,
        service_id: &str,
        characteristic_id: &str,
        callback: GetDescriptorsCallback,
    ) {
        let Some(device) = self.adapter.get_device(self.get_address()) else {
            callback(None);
            return;
        };
        let Some(service) = device.get_remote_gatt_service(service_id) else {
            callback(None);
            return;
        };
        let Some(characteristic) = service.get_characteristic(characteristic_id) else {
            callback(None);
            return;
        };

        let descriptors = characteristic
            .get_descriptors()
            .iter()
            .map(|handle| {
                let descriptor = handle.borrow();
                DescriptorInfo {
                    id: descriptor.get_identifier(),
                    uuid: uuid_to_mojom(&descriptor.get_uuid()),
                    last_known_value: descriptor.get_value().to_vec(),
                }
            })
            .collect();
        callback(Some(descriptors));
    }

    /// `ReadValueForDescriptor(service_id, characteristic_id, descriptor_id,
    /// callback)`.
    fn read_value_for_descriptor(
        &self,
        service_id: &str,
        characteristic_id: &str,
        descriptor_id: &str,
        callback: ReadValueCallback,
    ) {
        let descriptor = match self.find_descriptor(service_id, characteristic_id, descriptor_id) {
            Lookup::NoDevice => return,
            Lookup::Missing(result) => {
                callback(result, None);
                return;
            }
            Lookup::Found(descriptor) => descriptor,
        };

        let weak = self.self_weak.clone();
        // The descriptor is borrowed while its read runs, because the trait
        // takes `&mut self`. A callback that uses this descriptor again while
        // the read runs would panic.
        descriptor.borrow_mut().read_remote_descriptor(Box::new(
            move |error_code: Option<GattErrorCode>, value: &[u8]| {
                if weak.strong_count() > 0 {
                    on_read_remote_descriptor(callback, error_code, value);
                }
            },
        ));
    }

    /// `WriteValueForDescriptor(service_id, characteristic_id, descriptor_id,
    /// value, callback)`.
    fn write_value_for_descriptor(
        &self,
        service_id: &str,
        characteristic_id: &str,
        descriptor_id: &str,
        value: &[u8],
        callback: WriteValueCallback,
    ) {
        let descriptor = match self.find_descriptor(service_id, characteristic_id, descriptor_id) {
            Lookup::NoDevice => return,
            Lookup::Missing(result) => {
                callback(result);
                return;
            }
            Lookup::Found(descriptor) => descriptor,
        };

        let (on_success, on_error) = self.split_write_callback(callback);
        descriptor
            .borrow_mut()
            .write_remote_descriptor(value, on_success, on_error);
    }

    /// The characteristic with the two identifiers, or why it is not there.
    fn find_characteristic(
        &self,
        service_id: &str,
        characteristic_id: &str,
    ) -> Lookup<RemoteCharacteristic> {
        let Some(device) = self.device() else {
            return Lookup::NoDevice;
        };
        let Some(service) = device.get_remote_gatt_service(service_id) else {
            return Lookup::Missing(GattResult::SERVICE_NOT_FOUND);
        };
        match service.get_characteristic(characteristic_id) {
            Some(characteristic) => Lookup::Found(characteristic),
            None => Lookup::Missing(GattResult::CHARACTERISTIC_NOT_FOUND),
        }
    }

    /// The descriptor with the three identifiers, or why it is not there.
    fn find_descriptor(
        &self,
        service_id: &str,
        characteristic_id: &str,
        descriptor_id: &str,
    ) -> Lookup<DescriptorHandle> {
        let characteristic = match self.find_characteristic(service_id, characteristic_id) {
            Lookup::NoDevice => return Lookup::NoDevice,
            Lookup::Missing(result) => return Lookup::Missing(result),
            Lookup::Found(characteristic) => characteristic,
        };
        match characteristic.get_descriptor(descriptor_id) {
            Some(descriptor) => Lookup::Found(descriptor),
            None => Lookup::Missing(GattResult::DESCRIPTOR_NOT_FOUND),
        }
    }

    /// `base::SplitOnceCallback`: two callbacks, of which the first one that is
    /// run takes the reply. Each one checks that this object is alive, as the
    /// C++ `WeakPtr`s do.
    fn split_write_callback(&self, callback: WriteValueCallback) -> SplitWriteCallbacks {
        let slot: Rc<RefCell<Option<WriteValueCallback>>> = Rc::new(RefCell::new(Some(callback)));

        let success_slot = slot.clone();
        let success_weak = self.self_weak.clone();
        let on_success: Box<dyn FnOnce()> = Box::new(move || {
            if success_weak.strong_count() == 0 {
                return;
            }
            let callback = success_slot.borrow_mut().take();
            if let Some(callback) = callback {
                callback(GattResult::SUCCESS);
            }
        });

        let error_slot = slot;
        let error_weak = self.self_weak.clone();
        let on_error: Box<dyn FnOnce(GattErrorCode)> = Box::new(move |error_code| {
            if error_weak.strong_count() == 0 {
                return;
            }
            let callback = error_slot.borrow_mut().take();
            if let Some(callback) = callback {
                callback(convert_gatt_error_code(error_code));
            }
        });

        (on_success, on_error)
    }
}

/// The success and the error callbacks of a write, from
/// [`Device::split_write_callback`].
type SplitWriteCallbacks = (Box<dyn FnOnce()>, Box<dyn FnOnce(GattErrorCode)>);

/// The result of looking up a characteristic or a descriptor.
enum Lookup<T> {
    /// The adapter has no device with this object's address. The C++ `DCHECK`
    /// fails here, and the port returns without a reply.
    NoDevice,
    /// The service, characteristic or descriptor is missing, and this is the
    /// reply.
    Missing(GattResult),
    Found(T),
}

/// `OnReadRemoteCharacteristic(callback, error_code, value)`.
fn on_read_remote_characteristic(
    callback: ReadValueCallback,
    error_code: Option<GattErrorCode>,
    value: &[u8],
) {
    match error_code {
        Some(error_code) => callback(convert_gatt_error_code(error_code), None),
        None => callback(GattResult::SUCCESS, Some(value.to_vec())),
    }
}

/// `OnReadRemoteDescriptor(callback, error_code, value)`.
fn on_read_remote_descriptor(
    callback: ReadValueCallback,
    error_code: Option<GattErrorCode>,
    value: &[u8],
) {
    match error_code {
        Some(error_code) => callback(convert_gatt_error_code(error_code), None),
        None => callback(GattResult::SUCCESS, Some(value.to_vec())),
    }
}

/// `mojo::TypeConverter<GattResult, GattErrorCode>`, from
/// `device/bluetooth/public/mojom/gatt_result_type_converter.h`.
pub fn convert_gatt_error_code(error_code: GattErrorCode) -> GattResult {
    match error_code {
        GattErrorCode::Unknown => GattResult::UNKNOWN,
        GattErrorCode::Failed => GattResult::FAILED,
        GattErrorCode::InProgress => GattResult::IN_PROGRESS,
        GattErrorCode::InvalidLength => GattResult::INVALID_LENGTH,
        GattErrorCode::NotPermitted => GattResult::NOT_PERMITTED,
        GattErrorCode::NotAuthorized => GattResult::NOT_AUTHORIZED,
        GattErrorCode::NotPaired => GattResult::NOT_PAIRED,
        GattErrorCode::NotSupported => GattResult::NOT_SUPPORTED,
    }
}

/// `device::BluetoothUUID` to the Mojo `UUID`: the C++ typemap writes the
/// canonical value.
fn uuid_to_mojom(uuid: &BluetoothUuid) -> UUID {
    UUID {
        uuid: uuid.canonical_value().to_string(),
    }
}

impl AdapterObserver for Device {
    /// `DeviceChanged(adapter, device)`: closes the pipe when the device is no
    /// longer connected over GATT.
    fn device_changed(&self, device: &dyn RemoteGattDevice) {
        if device.get_address() != self.get_address() {
            return;
        }

        if !device.is_gatt_connected() {
            self.close();
        }
    }

    /// `GattServicesDiscovered(adapter, device)`: runs the waiting requests.
    fn gatt_services_discovered(&self, device: &dyn RemoteGattDevice) {
        if device.get_address() != self.get_address() {
            return;
        }

        let requests = std::mem::take(&mut *self.pending_services_requests.borrow_mut());
        for request in requests {
            request();
        }
    }
}

impl Drop for Device {
    /// `~Device()`: removes this object from the adapter's observers.
    fn drop(&mut self) {
        self.adapter.remove_observer(&self.self_observer);
    }
}

/// The Mojo target of the pipe. It holds only a weak reference to the device,
/// so the pipe does not keep the device alive.
struct DeviceService {
    device: Weak<Device>,
}

impl MojomDevice for DeviceService {
    fn disconnect(&self) {
        if let Some(device) = self.device.upgrade() {
            device.disconnect();
        }
    }

    fn get_info(&self, callback: Box<dyn FnOnce(Option<DeviceInfo>)>) {
        if let Some(device) = self.device.upgrade() {
            device.get_info(callback);
        }
    }

    fn get_services(&self, callback: Box<dyn FnOnce(Vec<ServiceInfo>)>) {
        if let Some(device) = self.device.upgrade() {
            device.get_services(callback);
        }
    }

    fn get_characteristics(
        &self,
        service_id: String,
        callback: Box<dyn FnOnce(Option<Vec<CharacteristicInfo>>)>,
    ) {
        if let Some(device) = self.device.upgrade() {
            device.get_characteristics(&service_id, callback);
        }
    }

    fn read_value_for_characteristic(
        &self,
        service_id: String,
        characteristic_id: String,
        callback: Box<dyn FnOnce(GattResult, Option<Vec<u8>>)>,
    ) {
        if let Some(device) = self.device.upgrade() {
            device.read_value_for_characteristic(&service_id, &characteristic_id, callback);
        }
    }

    fn write_value_for_characteristic(
        &self,
        service_id: String,
        characteristic_id: String,
        value: Vec<u8>,
        callback: Box<dyn FnOnce(GattResult)>,
    ) {
        if let Some(device) = self.device.upgrade() {
            device.write_value_for_characteristic(
                &service_id,
                &characteristic_id,
                &value,
                callback,
            );
        }
    }

    fn get_descriptors(
        &self,
        service_id: String,
        characteristic_id: String,
        callback: Box<dyn FnOnce(Option<Vec<DescriptorInfo>>)>,
    ) {
        if let Some(device) = self.device.upgrade() {
            device.get_descriptors(&service_id, &characteristic_id, callback);
        }
    }

    fn read_value_for_descriptor(
        &self,
        service_id: String,
        characteristic_id: String,
        descriptor_id: String,
        callback: Box<dyn FnOnce(GattResult, Option<Vec<u8>>)>,
    ) {
        if let Some(device) = self.device.upgrade() {
            device.read_value_for_descriptor(
                &service_id,
                &characteristic_id,
                &descriptor_id,
                callback,
            );
        }
    }

    fn write_value_for_descriptor(
        &self,
        service_id: String,
        characteristic_id: String,
        descriptor_id: String,
        value: Vec<u8>,
        callback: Box<dyn FnOnce(GattResult)>,
    ) {
        if let Some(device) = self.device.upgrade() {
            device.write_value_for_descriptor(
                &service_id,
                &characteristic_id,
                &descriptor_id,
                &value,
                callback,
            );
        }
    }
}

#[cfg(test)]
#[path = "device/tests.rs"]
mod tests;

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_gatt_service_client.h` and `.cc`.
//!
//! The constants of `bluetooth_gatt_service::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names.
//!
//! The C++ `object_manager_` is null until `Init` runs, and the C++ code
//! dereferences it in `GetServices` and `GetProperties`. Here those give an
//! empty list and None.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{Property, PropertyChangedCallback, PropertySet, PropertySetHolder};
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;

use crate::dbus::BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH;

/// `bluetooth_gatt_service::kBluetoothGattServiceInterface`.
pub const BLUETOOTH_GATT_SERVICE_INTERFACE: &str = "org.bluez.GattService1";
/// `bluetooth_gatt_service::kUUIDProperty`.
pub const UUID_PROPERTY: &str = "UUID";
/// `bluetooth_gatt_service::kIncludesProperty`.
pub const INCLUDES_PROPERTY: &str = "Includes";
/// `bluetooth_gatt_service::kDeviceProperty`.
pub const DEVICE_PROPERTY: &str = "Device";
/// `bluetooth_gatt_service::kPrimaryProperty`.
pub const PRIMARY_PROPERTY: &str = "Primary";

/// `BluetoothGattServiceClient::Properties`: the properties of
/// `org.bluez.GattService1`.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `uuid`: the 128-bit service UUID, read-only.
    pub uuid: Rc<Property<String, T>>,
    /// `device`: the object path of the device that the service belongs to.
    pub device: Rc<Property<ObjectPath, T>>,
    /// `primary`: whether this is a primary service.
    pub primary: Rc<Property<bool, T>>,
    /// `includes`: the object paths of the included services, read-only.
    pub includes: Rc<Property<Vec<ObjectPath>, T>>,
}

impl<T: Transport> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`. The properties are
    /// registered in the order of the C++ code: uuid, includes, device, primary.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let uuid = Property::<String, T>::new();
        property_set.register_property(UUID_PROPERTY, uuid.clone());
        let includes = Property::<Vec<ObjectPath>, T>::new();
        property_set.register_property(INCLUDES_PROPERTY, includes.clone());
        let device = Property::<ObjectPath, T>::new();
        property_set.register_property(DEVICE_PROPERTY, device.clone());
        let primary = Property::<bool, T>::new();
        property_set.register_property(PRIMARY_PROPERTY, primary.clone());
        Self {
            property_set,
            uuid,
            device,
            primary,
            includes,
        }
    }
}

impl<T: Transport + 'static> PropertySetHolder<T> for Properties<T> {
    fn property_set(&self) -> &Rc<PropertySet<T>> {
        &self.property_set
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `BluetoothGattServiceClient::Observer`. All methods have empty defaults.
pub trait BluetoothGattServiceClientObserver {
    /// `GattServiceAdded(object_path)`: the GATT service is added to the system.
    fn gatt_service_added(&self, _object_path: &ObjectPath) {}

    /// `GattServiceRemoved(object_path)`: the GATT service is removed from the
    /// system.
    fn gatt_service_removed(&self, _object_path: &ObjectPath) {}

    /// `GattServicePropertyChanged(object_path, property_name)`.
    fn gatt_service_property_changed(&self, _object_path: &ObjectPath, _property_name: &str) {}
}

/// `BluetoothGattServiceClient`.
pub trait BluetoothGattServiceClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothGattServiceClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothGattServiceClientObserver>);

    /// `GetServices()`: the object paths of the GATT services known to the system.
    fn get_services(&self) -> Vec<ObjectPath>;

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;
}

/// `BluetoothGattServiceClientImpl`.
pub struct BluetoothGattServiceClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothGattServiceClientObserver>,
}

impl<T: Transport + 'static> BluetoothGattServiceClientImpl<T> {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// `OnPropertyChanged(object_path, property_name)`.
    fn on_property_changed(&self, object_path: &ObjectPath, property_name: &str) {
        self.observers.notify(|observer| {
            observer.gatt_service_property_changed(object_path, property_name);
        });
    }
}

impl<T: Transport> Drop for BluetoothGattServiceClientImpl<T> {
    /// `~BluetoothGattServiceClientImpl`: unregisters the GATT service
    /// interface.
    fn drop(&mut self) {
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(BLUETOOTH_GATT_SERVICE_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothGattServiceClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(BLUETOOTH_GATT_SERVICE_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothGattServiceClient<T> for BluetoothGattServiceClientImpl<T> {
    fn add_observer(&self, observer: &Rc<dyn BluetoothGattServiceClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothGattServiceClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_services(&self) -> Vec<ObjectPath> {
        self.object_manager
            .borrow()
            .as_ref()
            .map(|object_manager| {
                object_manager.get_objects_with_interface(BLUETOOTH_GATT_SERVICE_INTERFACE)
            })
            .unwrap_or_default()
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, BLUETOOTH_GATT_SERVICE_INTERFACE)
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothGattServiceClientImpl<T> {
    /// `CreateProperties(object_proxy, object_path, interface_name)`.
    fn create_properties(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        object_path: &ObjectPath,
        interface_name: &str,
    ) -> Rc<dyn PropertySetHolder<T>> {
        let weak = self.self_weak.clone();
        let object_path = object_path.clone();
        let callback: PropertyChangedCallback = Rc::new(move |property_name: &str| {
            if let Some(client) = weak.upgrade() {
                client.on_property_changed(&object_path, property_name);
            }
        });
        Rc::new(Properties::new(object_proxy, interface_name, callback))
    }

    /// `ObjectAdded(object_path, interface_name)`.
    fn object_added(&self, object_path: &ObjectPath, _interface_name: &str) {
        // The C++ code logs a message here, which is left out.
        self.observers
            .notify(|observer| observer.gatt_service_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        // The C++ code logs a message here, which is left out.
        self.observers
            .notify(|observer| observer.gatt_service_removed(object_path));
    }
}

/// `BluetoothGattServiceClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothGattServiceClient<T>> {
    BluetoothGattServiceClientImpl::<T>::new()
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/dbus/bluetooth_gatt_descriptor_client.h` and
//! `.cc`: the client of the remote GATT characteristic descriptors that BlueZ
//! exposes.
//!
//! The constants from `third_party/cros_system_api` are not in the source tree.
//! Their values are the names that BlueZ uses, and they were not compared with
//! the headers. See the crate documentation.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use dbus_s1::message::{MessageWriter, MethodCall};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{Property, PropertyChangedCallback, PropertySet, PropertySetHolder};
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;
use net_base_s6::values_util::append_value_data;

use super::{
    method_reply, value_reply, ErrorCallback, OnceClosure, ValueCallback,
    BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH,
};

/// `bluetooth_gatt_descriptor::kBluetoothGattDescriptorInterface`.
pub const GATT_DESCRIPTOR_INTERFACE: &str = "org.bluez.GattDescriptor1";
/// `bluetooth_gatt_descriptor::kUUIDProperty`.
pub const UUID_PROPERTY: &str = "UUID";
/// `bluetooth_gatt_descriptor::kCharacteristicProperty`.
pub const CHARACTERISTIC_PROPERTY: &str = "Characteristic";
/// `kValueProperty`, local to the `.cc` file.
pub const VALUE_PROPERTY: &str = "Value";
/// `bluetooth_gatt_descriptor::kReadValue`.
pub const READ_VALUE: &str = "ReadValue";
/// `bluetooth_gatt_descriptor::kWriteValue`.
pub const WRITE_VALUE: &str = "WriteValue";

/// `BluetoothGattDescriptorClient::kUnknownDescriptorError`.
pub const UNKNOWN_DESCRIPTOR_ERROR: &str = "org.chromium.Error.UnknownDescriptor";

/// `BluetoothGattDescriptorClient::Properties`: the properties of one
/// descriptor.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `uuid`: the 128-bit descriptor UUID. Read-only.
    pub uuid: Rc<Property<String, T>>,
    /// `characteristic`: the object path of the characteristic. Read-only.
    pub characteristic: Rc<Property<ObjectPath, T>>,
    /// `value`: the cached value. Read-only.
    pub value: Rc<Property<Vec<u8>, T>>,
}

impl<T: Transport> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`. The properties are
    /// registered in the same order as in C++.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let uuid = Property::<String, T>::new();
        let characteristic = Property::<ObjectPath, T>::new();
        let value = Property::<Vec<u8>, T>::new();
        property_set.register_property(UUID_PROPERTY, uuid.clone());
        property_set.register_property(CHARACTERISTIC_PROPERTY, characteristic.clone());
        property_set.register_property(VALUE_PROPERTY, value.clone());
        Self {
            property_set,
            uuid,
            characteristic,
            value,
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

/// `BluetoothGattDescriptorClient::Observer`. All methods have empty defaults.
pub trait BluetoothGattDescriptorClientObserver {
    /// `GattDescriptorAdded(object_path)`.
    fn gatt_descriptor_added(&self, _object_path: &ObjectPath) {}

    /// `GattDescriptorRemoved(object_path)`.
    fn gatt_descriptor_removed(&self, _object_path: &ObjectPath) {}

    /// `GattDescriptorPropertyChanged(object_path, property_name)`.
    fn gatt_descriptor_property_changed(&self, _object_path: &ObjectPath, _property_name: &str) {}
}

/// `BluetoothGattDescriptorClient`.
pub trait BluetoothGattDescriptorClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothGattDescriptorClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothGattDescriptorClientObserver>);

    /// `GetDescriptors()`: the object paths of the known descriptors.
    fn get_descriptors(&self) -> Vec<ObjectPath>;

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;

    /// `ReadValue(object_path, callback, error_callback)`.
    fn read_value(
        &self,
        object_path: &ObjectPath,
        callback: ValueCallback,
        error_callback: ErrorCallback,
    );

    /// `WriteValue(object_path, value, callback, error_callback)`.
    fn write_value(
        &self,
        object_path: &ObjectPath,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// `BluetoothGattDescriptorClientImpl`: the client used in production.
pub struct BluetoothGattDescriptorClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`. None before that.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothGattDescriptorClientObserver>,
}

impl<T: Transport + 'static> BluetoothGattDescriptorClientImpl<T> {
    /// `BluetoothGattDescriptorClientImpl()`.
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// The object proxy of `object_path`, or None if there is none. Without an
    /// object manager there is none too.
    fn object_proxy(&self, object_path: &ObjectPath) -> Option<Rc<ObjectProxy<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_object_proxy(object_path)
    }

    /// `OnPropertyChanged(object_path, property_name)`: informs the observers.
    fn on_property_changed(&self, object_path: &ObjectPath, property_name: &str) {
        self.observers.notify(|observer| {
            observer.gatt_descriptor_property_changed(object_path, property_name);
        });
    }
}

impl<T: Transport + 'static> Drop for BluetoothGattDescriptorClientImpl<T> {
    /// `~BluetoothGattDescriptorClientImpl`: unregisters the interface.
    fn drop(&mut self) {
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(GATT_DESCRIPTOR_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothGattDescriptorClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`: gets the object manager of the
    /// service and registers this client for the descriptor interface.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(GATT_DESCRIPTOR_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothGattDescriptorClient<T>
    for BluetoothGattDescriptorClientImpl<T>
{
    fn add_observer(&self, observer: &Rc<dyn BluetoothGattDescriptorClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothGattDescriptorClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_descriptors(&self) -> Vec<ObjectPath> {
        match self.object_manager.borrow().as_ref() {
            Some(object_manager) => {
                object_manager.get_objects_with_interface(GATT_DESCRIPTOR_INTERFACE)
            }
            // Without an object manager there are no objects.
            None => Vec::new(),
        }
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, GATT_DESCRIPTOR_INTERFACE)
    }

    fn read_value(
        &self,
        object_path: &ObjectPath,
        callback: ValueCallback,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_DESCRIPTOR_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call = MethodCall::<T>::new(GATT_DESCRIPTOR_INTERFACE, READ_VALUE);
        {
            // An empty option dictionary.
            let mut writer = MessageWriter::new(Some(&mut method_call));
            append_value_data(&mut writer, &Value::Dict(Dict::new()));
        }
        let reply = value_reply(&self.self_weak, callback, error_callback);
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn write_value(
        &self,
        object_path: &ObjectPath,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_DESCRIPTOR_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call = MethodCall::<T>::new(GATT_DESCRIPTOR_INTERFACE, WRITE_VALUE);
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_array_of_bytes(value);
            // An empty option dictionary.
            append_value_data(&mut writer, &Value::Dict(Dict::new()));
        }
        let reply = method_reply(&self.self_weak, callback, error_callback);
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothGattDescriptorClientImpl<T> {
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
        self.observers
            .notify(|observer| observer.gatt_descriptor_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.gatt_descriptor_removed(object_path));
    }
}

/// `BluetoothGattDescriptorClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothGattDescriptorClient<T>> {
    BluetoothGattDescriptorClientImpl::<T>::new()
}

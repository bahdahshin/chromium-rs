// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/dbus/bluetooth_gatt_characteristic_client.h` and
//! `.cc`: the client of the remote GATT characteristics that BlueZ exposes.
//!
//! The C++ code has a `#if BUILDFLAG(IS_CHROMEOS)` in two places: the
//! `StartNotify` overloads, and the notification type that the ChromeOS one
//! sends. Both sides are ported. The ChromeOS overload is
//! [`BluetoothGattCharacteristicClient::start_notify_with_type`], and the other
//! one is [`BluetoothGattCharacteristicClient::start_notify`].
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
use device_bluetooth_s1::bluetooth_gatt_characteristic::NotificationType;
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;
use net_base_s6::values_util::append_value_data;

use super::{
    method_reply, value_reply, ErrorCallback, OnceClosure, ValueCallback,
    BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH,
};

/// `bluetooth_gatt_characteristic::kBluetoothGattCharacteristicInterface`.
pub const GATT_CHARACTERISTIC_INTERFACE: &str = "org.bluez.GattCharacteristic1";
/// `bluetooth_gatt_characteristic::kUUIDProperty`.
pub const UUID_PROPERTY: &str = "UUID";
/// `bluetooth_gatt_characteristic::kServiceProperty`.
pub const SERVICE_PROPERTY: &str = "Service";
/// `bluetooth_gatt_characteristic::kValueProperty`.
pub const VALUE_PROPERTY: &str = "Value";
/// `bluetooth_gatt_characteristic::kNotifyingProperty`.
pub const NOTIFYING_PROPERTY: &str = "Notifying";
/// `bluetooth_gatt_characteristic::kFlagsProperty`.
pub const FLAGS_PROPERTY: &str = "Flags";
/// `kMTUProperty`, local to the `.cc` file.
pub const MTU_PROPERTY: &str = "MTU";
/// `bluetooth_gatt_characteristic::kReadValue`.
pub const READ_VALUE: &str = "ReadValue";
/// `bluetooth_gatt_characteristic::kWriteValue`.
pub const WRITE_VALUE: &str = "WriteValue";
/// `bluetooth_gatt_characteristic::kPrepareWriteValue`.
pub const PREPARE_WRITE_VALUE: &str = "PrepareWriteValue";
/// `bluetooth_gatt_characteristic::kStartNotify`.
pub const START_NOTIFY: &str = "StartNotify";
/// `bluetooth_gatt_characteristic::kStopNotify`.
pub const STOP_NOTIFY: &str = "StopNotify";
/// `bluetooth_gatt_characteristic::kOptionType`: the key of the write type in
/// the option dictionary. BlueZ calls it "type".
pub const OPTION_TYPE: &str = "type";

/// `BluetoothGattCharacteristicClient::kUnknownCharacteristicError`.
pub const UNKNOWN_CHARACTERISTIC_ERROR: &str = "org.chromium.Error.UnknownCharacteristic";

/// `BluetoothGattCharacteristicClient::Properties`: the properties of one
/// characteristic.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `uuid`: the 128-bit characteristic UUID. Read-only.
    pub uuid: Rc<Property<String, T>>,
    /// `service`: the object path of the service. Read-only.
    pub service: Rc<Property<ObjectPath, T>>,
    /// `value`: the cached value. Read-only.
    pub value: Rc<Property<Vec<u8>, T>>,
    /// `notifying`: whether the characteristic sends value updates. Read-only.
    pub notifying: Rc<Property<bool, T>>,
    /// `flags`: the characteristic flags. Read-only, optional.
    pub flags: Rc<Property<Vec<String>, T>>,
    /// `mtu`: the characteristic MTU. Read-only, optional.
    pub mtu: Rc<Property<u16, T>>,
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
        let service = Property::<ObjectPath, T>::new();
        let value = Property::<Vec<u8>, T>::new();
        let notifying = Property::<bool, T>::new();
        let flags = Property::<Vec<String>, T>::new();
        let mtu = Property::<u16, T>::new();
        property_set.register_property(UUID_PROPERTY, uuid.clone());
        property_set.register_property(SERVICE_PROPERTY, service.clone());
        property_set.register_property(VALUE_PROPERTY, value.clone());
        property_set.register_property(NOTIFYING_PROPERTY, notifying.clone());
        property_set.register_property(FLAGS_PROPERTY, flags.clone());
        property_set.register_property(MTU_PROPERTY, mtu.clone());
        Self {
            property_set,
            uuid,
            service,
            value,
            notifying,
            flags,
            mtu,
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

/// `BluetoothGattCharacteristicClient::Observer`. All methods have empty
/// defaults.
pub trait BluetoothGattCharacteristicClientObserver {
    /// `GattCharacteristicAdded(object_path)`.
    fn gatt_characteristic_added(&self, _object_path: &ObjectPath) {}

    /// `GattCharacteristicRemoved(object_path)`.
    fn gatt_characteristic_removed(&self, _object_path: &ObjectPath) {}

    /// `GattCharacteristicPropertyChanged(object_path, property_name)`.
    fn gatt_characteristic_property_changed(
        &self,
        _object_path: &ObjectPath,
        _property_name: &str,
    ) {
    }
}

/// `BluetoothGattCharacteristicClient`.
pub trait BluetoothGattCharacteristicClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothGattCharacteristicClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothGattCharacteristicClientObserver>);

    /// `GetCharacteristics()`: the object paths of the known characteristics.
    fn get_characteristics(&self) -> Vec<ObjectPath>;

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

    /// `WriteValue(object_path, value, type_option, callback, error_callback)`.
    /// An empty `type_option` leaves the option out.
    fn write_value(
        &self,
        object_path: &ObjectPath,
        value: &[u8],
        type_option: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `PrepareWriteValue(object_path, value, callback, error_callback)`.
    fn prepare_write_value(
        &self,
        object_path: &ObjectPath,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `StartNotify(object_path, callback, error_callback)`: the form without a
    /// notification type, used outside ChromeOS.
    fn start_notify(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `StartNotify(object_path, notification_type, callback, error_callback)`:
    /// the ChromeOS form, which sends the notification type as one byte.
    fn start_notify_with_type(
        &self,
        object_path: &ObjectPath,
        notification_type: NotificationType,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `StopNotify(object_path, callback, error_callback)`.
    fn stop_notify(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// `BluetoothGattCharacteristicClientImpl`: the client used in production.
pub struct BluetoothGattCharacteristicClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`. None before that.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothGattCharacteristicClientObserver>,
}

impl<T: Transport + 'static> BluetoothGattCharacteristicClientImpl<T> {
    /// `BluetoothGattCharacteristicClientImpl()`.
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
            observer.gatt_characteristic_property_changed(object_path, property_name);
        });
    }
}

impl<T: Transport + 'static> Drop for BluetoothGattCharacteristicClientImpl<T> {
    /// `~BluetoothGattCharacteristicClientImpl`: unregisters the interface.
    fn drop(&mut self) {
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(GATT_CHARACTERISTIC_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothGattCharacteristicClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`: gets the object manager of the
    /// service and registers this client for the characteristic interface.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(GATT_CHARACTERISTIC_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothGattCharacteristicClient<T>
    for BluetoothGattCharacteristicClientImpl<T>
{
    fn add_observer(&self, observer: &Rc<dyn BluetoothGattCharacteristicClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothGattCharacteristicClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_characteristics(&self) -> Vec<ObjectPath> {
        match self.object_manager.borrow().as_ref() {
            Some(object_manager) => {
                object_manager.get_objects_with_interface(GATT_CHARACTERISTIC_INTERFACE)
            }
            // Without an object manager there are no objects.
            None => Vec::new(),
        }
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, GATT_CHARACTERISTIC_INTERFACE)
    }

    fn read_value(
        &self,
        object_path: &ObjectPath,
        callback: ValueCallback,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_CHARACTERISTIC_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call = MethodCall::<T>::new(GATT_CHARACTERISTIC_INTERFACE, READ_VALUE);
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
        type_option: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_CHARACTERISTIC_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call = MethodCall::<T>::new(GATT_CHARACTERISTIC_INTERFACE, WRITE_VALUE);
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_array_of_bytes(value);
            // The "type" option was added in BlueZ 5.51. Older versions of BlueZ
            // ignore this option.
            let mut dict = Dict::new();
            if !type_option.is_empty() {
                dict.insert(
                    OPTION_TYPE.to_string(),
                    Value::String(type_option.to_string()),
                );
            }
            append_value_data(&mut writer, &Value::Dict(dict));
        }
        let reply = method_reply(&self.self_weak, callback, error_callback);
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn prepare_write_value(
        &self,
        object_path: &ObjectPath,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_CHARACTERISTIC_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call =
            MethodCall::<T>::new(GATT_CHARACTERISTIC_INTERFACE, PREPARE_WRITE_VALUE);
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_array_of_bytes(value);
            append_value_data(&mut writer, &Value::Dict(Dict::new()));
        }
        let reply = method_reply(&self.self_weak, callback, error_callback);
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn start_notify(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_CHARACTERISTIC_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call = MethodCall::<T>::new(GATT_CHARACTERISTIC_INTERFACE, START_NOTIFY);
        let reply = method_reply(&self.self_weak, callback, error_callback);
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn start_notify_with_type(
        &self,
        object_path: &ObjectPath,
        notification_type: NotificationType,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_CHARACTERISTIC_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call = MethodCall::<T>::new(GATT_CHARACTERISTIC_INTERFACE, START_NOTIFY);
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_byte(notification_type as u8);
        }
        let reply = method_reply(&self.self_weak, callback, error_callback);
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn stop_notify(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_CHARACTERISTIC_ERROR.to_string(), String::new());
            return;
        };
        let mut method_call = MethodCall::<T>::new(GATT_CHARACTERISTIC_INTERFACE, STOP_NOTIFY);
        let reply = method_reply(&self.self_weak, callback, error_callback);
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T>
    for BluetoothGattCharacteristicClientImpl<T>
{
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
            .notify(|observer| observer.gatt_characteristic_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.gatt_characteristic_removed(object_path));
    }
}

/// `BluetoothGattCharacteristicClient::Create()`.
pub fn create<T: Transport + 'static>() -> Rc<dyn BluetoothGattCharacteristicClient<T>> {
    BluetoothGattCharacteristicClientImpl::<T>::new()
}
